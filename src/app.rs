//! Shell egui YukiSurf: tab strip, toolbar, halaman tab baru,
//! pengaturan, dan log. Halaman web dirender WebView2 sebagai jendela
//! anak di bawah toolbar; panel egui menyembunyikan controller aktif
//! supaya tidak ada masalah airspace (panel tertutup halaman web).

use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::adblock::{
    blocked_log_key, build_picker_selector, filter_update_due, host_matches, host_of, now_unix,
    popup_navigation_blocked, strip_tracking_params, validate_custom_rule, AdblockShared,
    BlockedLog, FilterEvent, ListDef, ListState, ListStatus, PrepareOptions, LISTS,
    SCRIPTLET_SOURCES,
};
use crate::address::{fallback_title, resolve_input, SearchEngine, NEW_TAB_URL};
use crate::daily::{
    address_suggestions, bookmark_add, bookmark_find, bookmark_remove, bookmark_rename,
    bookmark_search, category_index_for, default_download_categories, download_percent,
    download_progress_text, download_speed_bps, downloads_to_persist, find_count_label,
    format_bytes, history_record, history_search, history_update_title, inherit_private,
    log_tab_label, parse_extensions, private_session_ended, sanitize_file_name,
    should_persist_permission, should_persist_session_tab, should_persist_zoom,
    should_record_history, unique_file_name, validate_categories, validate_file_name, zoom_in,
    zoom_out, Bookmark, BookmarkAdd, DownloadCategory, DownloadDecision, DownloadRecord,
    DownloadStatus, HistoryEntry, Suggestion, DOWNLOAD_DIALOG_TIMEOUT_SECS, SUGGESTION_LIMIT,
};
use crate::default_browser::{self, DefaultStatus};
use crate::freeze::{
    compute_state, decide_tab, foreground_info, normalize_trigger, parse_media_control_result,
    parse_media_info, running_triggers, trigger_matches, AudioDebounce, AudioTransition,
    FreezeReason, FreezeState, ManualOverride, MediaAction, MediaInfo, MediaKeyEvent,
    MediaKeyGuard, TabDecision, TabFreezeInput,
};
use crate::instance::{self, InstanceEvent};
use crate::shorts::{auto_scroll_script, is_shorts_url};
use crate::store::{
    user_downloads_dir, Config, CustomRule, Session, SessionTab, SitePermission, Store,
};
use crate::theme;
use crate::toolbar::{
    classify_zone, cursor_client_points, ToolbarAutoHide, ToolbarInput, SHORTCUT_GRACE_MS,
};
use crate::updater::{self, Release, UpdateEvent};
use crate::web::{Engine, EventTx, Shortcut, TabView, WebEvent};

/// Napas layout Pengaturan (milestone 3.1.4): pemilik menilai
/// 3.1.3 "bagus tapi bagian kiri terlalu mepet", jadi padding
/// halaman 16->24, sidebar 196->224, celah antar kolom 12->16,
/// padding dalam kartu 16->20. Semua kategori memakai angka
/// yang sama supaya konsisten.
const SETTINGS_PAGE_PADDING: f32 = 24.0;
const SETTINGS_GAP: f32 = 16.0;
const SETTINGS_SIDEBAR_WIDTH: f32 = 224.0;
const SETTINGS_CARD_PADDING: f32 = 20.0;

/// Kartu Pengaturan dengan padding dalam lebih lega dari kartu
/// biasa; lebar/tinggi dalam = ukuran kartu - 2*padding ini.
fn settings_card() -> egui::Frame {
    theme::glass_card().inner_margin(egui::Margin::same(SETTINGS_CARD_PADDING as i8))
}

/// Layout Pengaturan pilihan B (milestone 3.1.2, dipilih pemilik
/// dari tiga pilihan): sidebar kategori tetap di kiri + isi kanan
/// memakai sisa lebar penuh. Jendela sempit (<900): kategori jadi
/// baris tombol di atas, isi satu kolom selebar jendela.
/// Mengembalikan (lebar sidebar, lebar isi, ringkas?) termasuk
/// padding halaman dan celah sidebar-isi.
fn settings_layout(available_width: f32) -> (f32, f32, bool) {
    let content = (available_width - SETTINGS_PAGE_PADDING * 2.0).max(280.0);
    if available_width >= 900.0 {
        let sidebar = SETTINGS_SIDEBAR_WIDTH;
        (sidebar, content - SETTINGS_GAP - sidebar, false)
    } else {
        (0.0, content, true)
    }
}

/// Tinggi area isi Pengaturan (sidebar + isi) supaya mengisi
/// SELURUH tinggi tersedia di bawah toolbar: padding atas 14,
/// judul 40, padding bawah 14; ringkas menambah baris kategori
/// 44. Keluhan pemilik 3.1.2: panel menggantung di atas dan
/// separuh bawah jendela kosong — jangan biarkan tinggi isi
/// ditentukan isi kartu saja.
fn settings_body_height(available_height: f32, compact: bool) -> f32 {
    let chrome = 14.0 + 40.0 + 14.0 + if compact { 44.0 } else { 0.0 };
    (available_height - chrome).max(200.0)
}

/// Drawer panel harian (Bookmark/Riwayat/Unduhan) 5.1:
/// menempel tepi kanan, lebar tetap 520 di jendela lebar,
/// maks 92% lebar tersedia di jendela sempit, tinggi penuh
/// dikurangi napas atas/bawah 14. Mengembalikan
/// (lebar panel, tinggi panel, jarak dari tepi kiri area).
/// Screenshot pemilik milestone 5: kartu 820 di tengah
/// menyisakan kiri kosong ±550 dan isi menggantung tengah
/// karena dibangun dalam layout horizontal — drawer kanan
/// + isi vertikal dari atas memperbaikinya.
fn daily_panel_layout(available: egui::Vec2) -> (f32, f32, f32) {
    let width = (available.x * 0.92)
        .clamp(280.0, 520.0)
        .min(available.x - 16.0)
        .max(240.0);
    let height = (available.y - 28.0).clamp(200.0, available.y.max(200.0));
    let left = (available.x - width - 16.0).max(8.0);
    (width, height, left)
}

/// Celah antar tab di strip (item_spacing tema).
const TAB_GAP: f32 = 6.0;
/// Lebar tab maksimum/minimum seragam (5.1.2). Lantai
/// diturunkan 110 -> 92 supaya lebih banyak tab muat
/// sebelum strip harus scroll; judul tetap terbaca
/// sebagian dan judul penuh ada di tooltip hover.
const TAB_WIDTH_MAX: f32 = 220.0;
const TAB_WIDTH_MIN: f32 = 92.0;

/// Lebar tab seragam (5.1.1): semua tab sama persis apa pun
/// judul/favicon/label Privat/indikatornya. Area tab dibagi
/// rata setelah celah antar tab, dibatasi 92..=220; di
/// bawah 92 strip scroll horizontal, tidak ada tab lebih
/// lebar dari yang lain.
fn uniform_tab_width(tab_area: f32, count: usize) -> f32 {
    let count = count.max(1) as f32;
    let gaps = TAB_GAP * (count - 1.0).max(0.0);
    ((tab_area - gaps) / count).clamp(TAB_WIDTH_MIN, TAB_WIDTH_MAX)
}

/// Lebar isi strip untuk `count` tab selebar `tab_width`.
fn tab_strip_content_width(tab_width: f32, count: usize) -> f32 {
    let count = count.max(1) as f32;
    tab_width * count + TAB_GAP * (count - 1.0).max(0.0)
}

/// Rencana strip tab (5.1.2): dari lebar tersedia dan ruang
/// kanan terukur (mini player + tombol label), hitung area
/// tab, lebar tab seragam, dan apakah strip overflow.
/// Tombol + (24) selalu dianggarkan di luar area scroll dan
/// tombol daftar tab (24) juga bila overflow, jadi keduanya
/// tidak pernah terpotong keluar jendela; yang menyusut
/// hanya area scroll tab. Mengembalikan
/// (area_tab, lebar_tab, overflow).
fn tab_strip_plan(available: f32, reserved_right: f32, count: usize) -> (f32, f32, bool) {
    // Snowflake kiri 18 + celah, tombol + 24 + celah.
    let fixed = 18.0 + TAB_GAP + 24.0 + TAB_GAP;
    let area = (available - reserved_right - fixed).max(64.0);
    let width = uniform_tab_width(area, count);
    if tab_strip_content_width(width, count) <= area + 0.5 {
        return (area, width, false);
    }
    // Overflow: anggarkan tombol daftar tab 24 + celah dari
    // area tab, bukan dari tombol kanan.
    let area = (area - 24.0 - TAB_GAP).max(64.0);
    (area, uniform_tab_width(area, count), true)
}

/// Offset scroll strip terkecil yang membuat tab aktif
/// terlihat penuh (5.1.2): tidak bergerak bila sudah
/// terlihat, selain itu geser secukupnya, dibatasi
/// 0..=isi-area.
fn tab_scroll_offset(active: usize, tab_width: f32, area: f32, current: f32, count: usize) -> f32 {
    let left = active as f32 * (tab_width + TAB_GAP);
    let right = left + tab_width;
    let max_offset = (tab_strip_content_width(tab_width, count) - area).max(0.0);
    let target = if left < current {
        left
    } else if right > current + area {
        right - area
    } else {
        current
    };
    target.clamp(0.0, max_offset)
}

/// Label selebar tetap yang BENAR-BENAR rata kiri (5.1.2).
/// `ui.add_sized` memakai layout centered_and_justified,
/// jadi label pendek tetap rata tengah walau
/// `.halign(Align::Min)` — halign hanya mengatur galley di
/// dalam rect selebar teksnya sendiri (screenshot pemilik:
/// "Tab baru" menggantung tengah, judul Riwayat pendek
/// juga). Alokasikan kotak selebar tetap dengan layout
/// kiri-ke-kanan supaya teks mulai dari tepi kiri kotak.
fn left_label(ui: &mut egui::Ui, size: [f32; 2], label: egui::Label) -> egui::Response {
    ui.allocate_ui_with_layout(
        egui::vec2(size[0], size[1]),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_max_width(size[0]);
            ui.add(label)
        },
    )
    .inner
}

/// Geometri kartu dialog unduhan (5.2.1): kartu kompak maks
/// 620 di tengah area konten horizontal + vertikal, margin
/// tepi 16; kolom isian mengisi lebar dalam kartu persis
/// (620-32 margin kartu = 588), tidak ada kanan kosong.
/// Screenshot 5.2: kartu melebar ±975 di kiri atas karena
/// Frame di dalam vertical_centered tidak dikunci rect-nya,
/// sedang isian hanya 560. Tinggi 372 = perkiraan isi;
/// pesan error membuat kartu tumbuh ke bawah dari titik itu.
fn download_dialog_rect(area: egui::Rect) -> egui::Rect {
    let width = (area.width() - 32.0).clamp(280.0, 620.0).min(area.width());
    let height = 372.0_f32.min(area.height());
    egui::Rect::from_center_size(area.center(), egui::vec2(width, height))
}

/// Geometri notifikasi unduhan (5.2.1): kartu kompak maks
/// 400 di pojok kanan bawah, strip yang dipesan hanya
/// setinggi kartu + margin kecil. WebView2 adalah HWND
/// persegi panjang (airspace): halaman tidak bisa berbentuk
/// L, jadi strip bawah tetap selebar jendela — yang
/// diperkecil adalah tingginya (106 -> 92 untuk 1 kartu di
/// 5.2.1) dan lebar kartunya (460 -> 400), bukan
/// menyembunyikan kartunya di balik halaman.
fn download_notification_geometry(available_width: f32, shown: usize) -> (f32, f32) {
    let card_width = (available_width - 24.0).clamp(260.0, 400.0);
    let strip_height = 86.0 * shown.max(1) as f32 + 6.0;
    (card_width, strip_height)
}

/// Lebar teks label toolbar untuk menganggarkan ruang kanan
/// strip tab dari ukuran nyata, bukan tebakan tetap yang
/// membuang ruang judul tab (5.1.2).
fn toolbar_label_width(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    ui.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(text.to_string(), font, egui::Color32::WHITE)
            .size()
            .x
    }) + 16.0 // padding tombol 8+8
}

/// Lebar judul di dalam tab: sisa persis setelah margin
/// kartu 14, favicon 15, tombol tutup 16, indikator
/// tambahan (`extras`: beku/audio/pin/privat) dan celah
/// antar elemen 6. Judul diberi lebar ini dan terpotong
/// rapi — label berlebar bebas mendorong frame tab
/// melebar mengikuti judul panjang (screenshot pemilik).
fn tab_title_width(tab_width: f32, extras: f32, elements: usize) -> f32 {
    let gaps = 6.0 * elements.saturating_sub(1) as f32;
    (tab_width - 14.0 - 15.0 - 16.0 - extras - gaps).max(12.0)
}

/// Bagi lebar isi jadi dua kolom (celah SETTINGS_GAP) bila tiap
/// kolom minimal `min_each`; None = satu kolom bertumpuk.
fn split_columns(content_width: f32, left_ratio: f32, min_each: f32) -> Option<(f32, f32)> {
    if content_width < min_each * 2.0 + SETTINGS_GAP {
        return None;
    }
    let left = ((content_width - SETTINGS_GAP) * left_ratio).max(min_each);
    Some((left, content_width - SETTINGS_GAP - left))
}

/// Lebar kolom tabel daftar filter (toggle | nama | status |
/// jumlah | tanggal) terkunci sejajar; nama mengambil sisa lebar
/// supaya nama panjang AdGuard tidak kepotong. None = kartu
/// terlalu sempit untuk tabel, pakai entri bertumpuk.
fn filter_table_columns(card_inner_width: f32) -> Option<(f32, f32, f32, f32)> {
    if card_inner_width < 620.0 {
        return None;
    }
    let status = 170.0;
    let count = 150.0;
    let date = 92.0;
    let toggle = 28.0;
    let gaps = 4.0 * 10.0;
    let name = card_inner_width - toggle - status - count - date - gaps;
    Some((name, status, count, date))
}

/// Kategori halaman Pengaturan (sidebar pilihan B).
#[derive(Clone, Copy, PartialEq)]
enum SettingsCategory {
    General,
    Adblock,
    Freeze,
    Downloads,
    Permissions,
    Update,
    Data,
}

impl SettingsCategory {
    const ALL: [SettingsCategory; 7] = [
        SettingsCategory::General,
        SettingsCategory::Adblock,
        SettingsCategory::Freeze,
        SettingsCategory::Downloads,
        SettingsCategory::Permissions,
        SettingsCategory::Update,
        SettingsCategory::Data,
    ];

    fn label(self) -> &'static str {
        match self {
            SettingsCategory::General => "Umum",
            SettingsCategory::Adblock => "Adblock",
            SettingsCategory::Freeze => "Mode Beku",
            SettingsCategory::Downloads => "Unduhan",
            SettingsCategory::Permissions => "Izin situs",
            SettingsCategory::Update => "Pembaruan",
            SettingsCategory::Data => "Data",
        }
    }
}

/// Teks status/jumlah/tanggal satu daftar untuk tabel & entri.
fn filter_status_texts(status: Option<&ListStatus>) -> (String, String, String) {
    let state_text = match status.map(|s| &s.state) {
        Some(ListState::Active) => "aktif".to_string(),
        Some(ListState::Downloading) => "mengunduh…".to_string(),
        Some(ListState::Unknown) => "belum diunduh".to_string(),
        Some(ListState::Disabled) => "mati (pilihanmu)".to_string(),
        Some(ListState::Failed(reason)) => format!("gagal: {reason}"),
        Some(ListState::Stale(reason)) => format!("salinan lama (unduh gagal: {reason})"),
        None => "belum diunduh".to_string(),
    };
    let rules = status.map(|s| s.rule_count).unwrap_or(0);
    let note = status.map(|s| s.note.clone()).unwrap_or_default();
    let count_text = if !note.is_empty() {
        note
    } else if rules > 0 {
        format!("{rules} aturan")
    } else {
        "—".to_string()
    };
    let updated = status
        .and_then(|s| s.updated_at.clone())
        .map(|t| t.split(' ').next().unwrap_or("").to_string())
        .unwrap_or_else(|| "—".to_string());
    (state_text, count_text, updated)
}

const RUNTIME_DOWNLOAD_URL: &str = "https://developer.microsoft.com/en-us/microsoft-edge/webview2/";

struct Tab {
    id: u64,
    url: String,
    title: String,
    /// Tab privat (milestone 5): profil InPrivate WebView2,
    /// tidak dicatat history/sesi/zoom persisten/izin persisten,
    /// judul/URL disamarkan di log.
    private: bool,
    /// Zoom halaman saat ini dalam persen (100 = normal).
    zoom_percent: u32,
    loading: bool,
    can_back: bool,
    can_forward: bool,
    view: Option<TabView>,
    favicon: Option<egui::TextureHandle>,
    last_bounds: Option<(i32, i32, i32, i32)>,
    last_visible: bool,
    /// Request diblokir adblock pada dokumen utama saat ini
    /// (reset tiap navigasi dokumen utama).
    blocked_count: u64,
    /// Nilai blocked_count terakhir yang diringkas ke log utama.
    blocked_logged: u64,
    /// Scriptlet yang disuntik untuk dokumen saat ini (diagnostik
    /// panel perisai; reset tiap navigasi dokumen utama).
    scriptlet_names: Vec<String>,
    /// Kunci log scriptlet terakhir (host + nama) anti-spam:
    /// event Scriptlets kini datang dari prepare + jaminan
    /// sesudah navigasi/SPA; log hanya bila berubah.
    /// Direset tiap NavStarting.
    scriptlet_log_key: String,
    // Mode Beku + tab tidur + mini player (milestone 4).
    frozen: bool,
    freeze_reason: Option<FreezeReason>,
    suspend_pending: bool,
    last_suspend_attempt: Option<Instant>,
    pinned_no_freeze: bool,
    /// Keadaan audio STABIL (hasil debounce), satu-satunya
    /// yang dipakai keputusan pembekuan/ikon/mini player/log.
    playing_audio: bool,
    /// Debounce nilai mentah IsDocumentPlayingAudio dari
    /// event + polling (4.1.1: kedip singkat diredam, lihat
    /// freeze::AudioDebounce).
    audio_debounce: AudioDebounce,
    /// Titik nol jam monoton debounce tab ini.
    audio_epoch: Instant,
    audio_error_logged: bool,
    last_audio_end: Option<Instant>,
    last_active_at: Instant,
    media: Option<MediaInfo>,
    media_error_logged: bool,
    /// Tab lahir dari popup yang lolos kebijakan 6.1:
    /// penjaga navigasi domain ketiga berlaku 60 detik
    /// pertama sampai pengguna mengklik di dalam tab ini.
    popup_origin: Option<PopupOrigin>,
    /// Kegagalan injeksi auto-scroll Shorts sudah dicatat
    /// untuk tab ini (anti spam; reset saat injeksi berhasil).
    shorts_error_logged: bool,
}

/// Asal-usul tab popup (6.1) untuk penjaga popunder.
struct PopupOrigin {
    opener_host: String,
    initial_host: String,
    created: Instant,
    /// Pengguna sudah mengklik/navigasi sendiri di tab ini:
    /// penjaga mati, tab jadi tab biasa.
    interacted: bool,
}

impl Tab {
    fn new(id: u64, url: String, title: String) -> Tab {
        Tab {
            id,
            title: if title.trim().is_empty() {
                fallback_title(&url)
            } else {
                title
            },
            url,
            private: false,
            zoom_percent: 100,
            loading: false,
            can_back: false,
            can_forward: false,
            view: None,
            favicon: None,
            last_bounds: None,
            last_visible: false,
            blocked_count: 0,
            blocked_logged: 0,
            scriptlet_names: Vec::new(),
            scriptlet_log_key: String::new(),
            frozen: false,
            freeze_reason: None,
            suspend_pending: false,
            last_suspend_attempt: None,
            pinned_no_freeze: false,
            playing_audio: false,
            audio_debounce: AudioDebounce::new(),
            audio_epoch: Instant::now(),
            audio_error_logged: false,
            last_audio_end: None,
            last_active_at: Instant::now(),
            media: None,
            media_error_logged: false,
            popup_origin: None,
            shorts_error_logged: false,
        }
    }

    fn is_new_tab(&self) -> bool {
        self.url.is_empty() || self.url == NEW_TAB_URL
    }
}

#[derive(PartialEq)]
enum Panel {
    None,
    Settings,
    Adblock,
    Bookmarks,
    History,
    Downloads,
}

enum RuntimeState {
    Unknown,
    Ready,
    Missing(String),
    Failed(String),
}

pub struct YukiSurfApp {
    store: Store,
    config: Config,
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
    address_text: String,
    address_id: egui::Id,
    new_tab_address_id: egui::Id,
    focus_address: bool,
    panel: Panel,
    settings_category: SettingsCategory,
    log: Vec<String>,
    engine: Option<Engine>,
    runtime: RuntimeState,
    hwnd: Option<isize>,
    tx: EventTx,
    rx: Receiver<WebEvent>,
    session_dirty_since: Option<Instant>,
    window_title: String,
    // Updater (milestone 1.1): dua klik, log live, worker thread.
    update_rx: Option<Receiver<UpdateEvent>>,
    checking_update: bool,
    installing_update: bool,
    update_available: Option<Release>,
    update_status: Option<String>,
    update_log: Vec<String>,
    update_progress: Option<(u64, Option<u64>)>,
    notes_expanded: bool,
    last_update_check: Option<Instant>,
    // Adblock (milestone 2).
    adblock: Arc<AdblockShared>,
    filter_rx: Option<Receiver<FilterEvent>>,
    filter_statuses: Vec<ListStatus>,
    filter_busy: bool,
    filter_force_pending: bool,
    filter_error: Option<String>,
    blocked_log: BlockedLog,
    blocked_total_session: u64,
    attribution_expanded: bool,
    // Milestone 3.1.
    custom_rule_input: String,
    custom_rule_error: Option<String>,
    rules_expanded: bool,
    picker_pending: Option<(u64, String, String)>,
    permission_queue: Vec<PendingPermission>,
    last_filter_schedule_check: Instant,
    // Mode Beku + tab tidur + mini player (milestone 4).
    freeze_state: FreezeState,
    freeze_manual: ManualOverride,
    freeze_trigger_active: Option<String>,
    freeze_log: Vec<String>,
    last_freeze_tick: Instant,
    media_tab_id: Option<u64>,
    last_media_poll: Instant,
    media_keys: Option<MediaKeyGuard>,
    media_key_rx: Option<Receiver<MediaKeyEvent>>,
    trigger_input: String,
    trigger_error: Option<String>,
    priority_applied: bool,
    auto_update_pending: bool,
    // Toolbar sembunyi otomatis (milestone 4.1).
    toolbar: ToolbarAutoHide,
    toolbar_height: f32,
    toolbar_epoch: Instant,
    // Fitur harian + profil privat (milestone 5).
    bookmarks: Vec<Bookmark>,
    history: Vec<HistoryEntry>,
    downloads: Vec<DownloadRecord>,
    /// Kecepatan unduhan berjalan: download_id -> (byte terakhir,
    /// waktu, kecepatan bps terakhir).
    download_speeds: std::collections::HashMap<u64, (u64, Instant, Option<f64>)>,
    bookmark_search: String,
    history_search: String,
    /// Edit bookmark terbuka: (url, nama baru).
    bookmark_edit: Option<(String, String)>,
    /// Konfirmasi hapus semua history menunggu jawaban.
    history_clear_confirm: bool,
    /// Saran alamat terpilih dengan keyboard (None = belum).
    suggestion_index: Option<usize>,
    /// Saran alamat disembunyikan Esc sampai teks berubah.
    suggestions_dismissed_for: Option<String>,
    find_open: bool,
    find_text: String,
    find_active: Option<i32>,
    find_count: i32,
    find_error: Option<String>,
    focus_find: bool,
    /// Zoom sesi tab privat per host (tidak persisten).
    private_zoom_by_host: std::collections::HashMap<String, u32>,
    /// Context egui terakhir, untuk event find dari shortcut.
    ctx: egui::Context,
    // Strip tab banyak tab (5.1.2): offset scroll terakhir,
    // permintaan geser tab aktif masuk tampilan, dan state
    // overflow untuk tombol daftar tab.
    // Unduhan gaya IDM (5.2): antrean dialog, notifikasi,
    // buffer teks ekstensi kategori Pengaturan.
    download_queue: Vec<PendingDownloadDialog>,
    download_dialog_shown: Option<(u64, Instant)>,
    download_notifications: Vec<DownloadNotification>,
    next_notification_id: u64,
    download_ext_texts: Vec<String>,
    tab_scroll_offset: f32,
    tab_scroll_to_active: bool,
    tab_strip_overflow: bool,
    // Installer + browser default (milestone 6): target dari
    // peluncuran kedua lewat pipe, status default terakhir
    // dibaca (disegarkan saat tombol ditekan, bukan tiap frame).
    instance_rx: Receiver<InstanceEvent>,
    /// Konfirmasi dua langkah "Hapus data situs ini"
    /// (v0.1.3): host yang sudah diarm klik pertama.
    clear_site_armed: Option<String>,
    default_browser_status: DefaultStatus,
}

/// Dialog unduhan gaya IDM yang menunggu jawaban (5.2).
/// Deferral WebView2 ditahan di web.rs; antre FIFO, satu
/// tampil, timeout dihitung sejak tampil.
struct PendingDownloadDialog {
    req_id: u64,
    download_id: u64,
    file_name: String,
    source_url: String,
    total_bytes: Option<u64>,
    private: bool,
    category_index: usize,
    folder_text: String,
    folder_custom: bool,
    error: Option<String>,
}

/// Satu kartu per unduhan (5.2.1): notifikasi selesai/
/// gagal MENGGANTIKAN kartu mulai unduhan yang sama,
/// bukan bertumpuk dua kartu (screenshot pemilik 13:59).
/// Antre dibatasi 4, tampil maks 2 supaya area cadangan
/// bawah tidak membesar.
fn upsert_download_notification(list: &mut Vec<DownloadNotification>, note: DownloadNotification) {
    list.retain(|n| n.download_id != note.download_id);
    list.push(note);
    while list.len() > 4 {
        list.remove(0);
    }
}

/// Kartu notifikasi unduhan pojok bawah (5.2), hilang
/// otomatis; satu per unduhan, maks tampil 2 (5.2.1).
struct DownloadNotification {
    id: u64,
    download_id: u64,
    title: String,
    body: String,
    target_path: String,
    finished: bool,
    expires: Instant,
}

/// Permintaan izin situs yang menunggu jawaban pengguna.
struct PendingPermission {
    tab_id: u64,
    req_id: u64,
    kind_code: i32,
    kind: String,
    host: String,
    uri: String,
    since: Instant,
}

impl YukiSurfApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_targets: Vec<String>) -> YukiSurfApp {
        theme::apply(&cc.egui_ctx);
        let (store, notes) = Store::open();
        let (config, config_notes) = store.load_config();
        let (session, session_notes) = store.load_session();
        let (bookmarks, bookmark_notes) = store.load_bookmarks();
        let (history, history_notes) = store.load_history();
        let (mut downloads, download_notes) = store.load_downloads();
        // Unduhan yang tercatat "berjalan/dijeda" dari sesi lalu
        // tidak benar-benar berjalan lagi setelah restart:
        // tampilkan jujur sebagai terputus.
        for download in downloads.iter_mut() {
            if download.status.is_active() {
                download.status = DownloadStatus::Interrupted;
                if download.interrupt_reason.is_empty() {
                    download.interrupt_reason =
                        "aplikasi ditutup saat unduhan berjalan".to_string();
                }
            }
        }
        let (tx, rx) = mpsc::channel();
        let (instance_tx, instance_rx) = mpsc::channel();
        instance::spawn_listener(instance_tx, cc.egui_ctx.clone());
        let adblock = Arc::new(AdblockShared::new(
            config.adblock_enabled,
            config.adblock_whitelist.clone(),
        ));
        adblock.set_privacy(
            config.strip_tracking_params,
            config.block_third_party_cookies,
        );
        adblock.set_popup_block_enabled(config.block_ad_popups);
        adblock.set_site_permissions(
            config
                .site_permissions
                .iter()
                .map(|p| (p.host.clone(), p.kind, p.allow))
                .collect(),
        );

        let download_ext_texts = config
            .download_categories
            .iter()
            .map(|c| c.extensions.join(" "))
            .collect();
        let mut app = YukiSurfApp {
            store,
            config,
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
            address_text: String::new(),
            address_id: egui::Id::unique("yukisurf-address"),
            new_tab_address_id: egui::Id::unique("yukisurf-new-tab-address"),
            focus_address: false,
            panel: Panel::None,
            settings_category: SettingsCategory::General,
            log: Vec::new(),
            engine: None,
            runtime: RuntimeState::Unknown,
            hwnd: None,
            tx,
            rx,
            session_dirty_since: None,
            window_title: String::new(),
            update_rx: None,
            checking_update: false,
            installing_update: false,
            update_available: None,
            update_status: None,
            update_log: Vec::new(),
            update_progress: None,
            notes_expanded: false,
            last_update_check: None,
            adblock,
            filter_rx: None,
            filter_statuses: LISTS
                .iter()
                .chain(SCRIPTLET_SOURCES.iter())
                .map(ListStatus::unknown)
                .collect(),
            filter_busy: false,
            filter_force_pending: false,
            filter_error: None,
            blocked_log: BlockedLog::default(),
            blocked_total_session: 0,
            attribution_expanded: false,
            custom_rule_input: String::new(),
            custom_rule_error: None,
            rules_expanded: false,
            picker_pending: None,
            clear_site_armed: None,
            permission_queue: Vec::new(),
            last_filter_schedule_check: Instant::now(),
            freeze_state: FreezeState::Normal,
            freeze_manual: ManualOverride::Auto,
            freeze_trigger_active: None,
            freeze_log: Vec::new(),
            last_freeze_tick: Instant::now() - Duration::from_secs(2),
            media_tab_id: None,
            last_media_poll: Instant::now() - Duration::from_secs(3),
            media_keys: None,
            media_key_rx: None,
            trigger_input: String::new(),
            trigger_error: None,
            priority_applied: false,
            auto_update_pending: false,
            toolbar: ToolbarAutoHide::default(),
            toolbar_height: 78.0,
            toolbar_epoch: Instant::now(),
            bookmarks,
            history,
            downloads,
            download_speeds: std::collections::HashMap::new(),
            bookmark_search: String::new(),
            history_search: String::new(),
            bookmark_edit: None,
            history_clear_confirm: false,
            suggestion_index: None,
            suggestions_dismissed_for: None,
            find_open: false,
            find_text: String::new(),
            find_active: None,
            find_count: 0,
            find_error: None,
            focus_find: false,
            private_zoom_by_host: std::collections::HashMap::new(),
            download_queue: Vec::new(),
            download_dialog_shown: None,
            download_notifications: Vec::new(),
            next_notification_id: 1,
            download_ext_texts,
            tab_scroll_offset: 0.0,
            tab_scroll_to_active: true,
            tab_strip_overflow: false,
            instance_rx,
            default_browser_status: default_browser::status(),
            ctx: cc.egui_ctx.clone(),
        };
        for note in notes
            .into_iter()
            .chain(config_notes)
            .chain(session_notes)
            .chain(bookmark_notes)
            .chain(history_notes)
            .chain(download_notes)
        {
            app.log_line(note);
        }
        app.log_line(format!(
            "YukiSurf dibuka. Folder data: {}",
            app.store.dir.display()
        ));
        if updater::cleanup_old_exe() {
            app.update_log_line("Exe versi lama sisa pembaruan dibersihkan.".to_string());
        }

        if app.config.restore_session && !session.tabs.is_empty() {
            for tab in session.tabs {
                let id = app.alloc_id();
                // Controller dibuat malas saat tab pertama diaktifkan:
                // hemat RAM dan siap untuk tab tidur / Mode Beku.
                let mut restored = Tab::new(id, tab.url, tab.title);
                restored.pinned_no_freeze = tab.no_freeze;
                app.tabs.push(restored);
            }
            app.active = session.active.min(app.tabs.len() - 1);
            app.log_line(format!("Sesi dipulihkan: {} tab.", app.tabs.len()));
        } else {
            let id = app.alloc_id();
            app.tabs.push(Tab::new(id, String::new(), String::new()));
            app.focus_address = true;
        }
        // Registrasi browser default: segarkan path exe bila
        // sudah terdaftar (mis. setelah update di folder
        // terpasang); salinan portabel tidak merebutnya.
        if let Some(message) = default_browser::refresh_if_registered() {
            app.log_line(message);
            app.default_browser_status = default_browser::status();
        }
        // Target dari baris perintah (link aplikasi lain /
        // berkas .html): tab baru di atas sesi yang dipulihkan.
        // Bila hanya ada halaman tab baru kosong, target pertama
        // memakai tab itu supaya tidak ada tab kosong sisa.
        if !initial_targets.is_empty() {
            let mut targets = initial_targets.into_iter();
            if app.tabs.len() == 1 && app.tabs[0].is_new_tab() {
                if let Some(first) = targets.next() {
                    app.log_line(format!("Membuka dari peluncuran: {first}"));
                    // Mesin web belum tentu siap saat start:
                    // simpan URL di tab (controller malas),
                    // activate memuatnya begitu mesin siap.
                    app.tabs[0].title = fallback_title(&first);
                    app.tabs[0].url = first;
                    app.focus_address = false;
                    app.activate(0, true);
                }
            }
            for target in targets {
                app.log_line(format!("Membuka dari peluncuran: {target}"));
                app.new_tab(Some(target));
            }
        }
        app.sync_address_text();
        if app.config.auto_update_check {
            // Ditunda sampai tick Mode Beku pertama: bila YukiSurf
            // dibuka saat pemicu di depan (Beku Penuh), cek update
            // otomatis tidak jalan sampai bangun.
            app.auto_update_pending = true;
        }
        // Daftar filter: unduh saat pertama jalan, sesudahnya dari
        // salinan lokal + cache mesin. Di worker thread.
        app.start_filter_prepare(&cc.egui_ctx, false);
        app
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn log_line(&mut self, message: String) {
        let line = format!("[{}] {}", crate::store::timestamp(), message);
        self.store.append_log(&line);
        push_capped(&mut self.log, line, 600);
    }

    /// Baris log pembaruan: tampil di bagian Pembaruan sekaligus
    /// masuk log diagnostik utama dan berkas log.
    fn update_log_line(&mut self, message: String) {
        let line = format!("[{}] {}", crate::store::timestamp(), message);
        self.store.append_log(&line);
        push_capped(&mut self.log, line.clone(), 600);
        push_capped(&mut self.update_log, line, 300);
    }

    /// Baris log Mode Beku: tampil di kategori Mode Beku
    /// sekaligus masuk log diagnostik utama dan berkas log.
    fn freeze_log_line(&mut self, message: String) {
        let line = format!("[{}] {}", crate::store::timestamp(), message);
        self.store.append_log(&line);
        push_capped(&mut self.log, line.clone(), 600);
        push_capped(&mut self.freeze_log, line, 300);
    }

    /// Tombol "Salin log": jalur utama clipboard native Windows
    /// (bisa melaporkan gagal), cadangan `copy_text` egui. Hasilnya
    /// selalu tercatat, tidak diam-diam.
    fn copy_log(&mut self, ctx: &egui::Context, label: &str, text: String, also_update: bool) {
        let lines = if text.is_empty() {
            0
        } else {
            text.matches('\n').count() + 1
        };
        let message = if crate::clipboard::copy_text(&text) {
            format!("{label} disalin ke clipboard ({lines} baris).")
        } else if cfg!(windows) {
            ctx.copy_text(text);
            format!(
                "Gagal menyalin {label} lewat clipboard Windows; \
                 dicoba jalur cadangan aplikasi ({lines} baris)."
            )
        } else {
            ctx.copy_text(text);
            format!("{label} disalin ke clipboard ({lines} baris).")
        };
        if also_update {
            self.update_log_line(message);
        } else {
            self.log_line(message);
        }
    }

    /// Klik pertama: periksa pembaruan di worker thread. Hasil cek
    /// yang masih segar (<1 menit) dipakai ulang dari cache supaya
    /// klik beruntun tidak membakar kuota API GitHub.
    fn start_update_check(&mut self, ctx: &egui::Context, automatic: bool) {
        if self.checking_update || self.installing_update {
            return;
        }
        if !automatic {
            if let Some(last) = self.last_update_check {
                if last.elapsed() < Duration::from_secs(60) {
                    self.update_log_line(
                        "Hasil pemeriksaan terakhir masih segar (kurang dari 1 menit), \
                         memakai hasil tersimpan."
                            .to_string(),
                    );
                    return;
                }
            }
        }
        self.checking_update = true;
        if automatic {
            self.update_log_line("Memeriksa pembaruan otomatis saat aplikasi dibuka…".into());
        }
        let (tx, rx) = mpsc::channel::<UpdateEvent>();
        self.update_rx = Some(rx);
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("yukisurf-update-check".into())
            .spawn(move || {
                let result = updater::check_for_update(&tx);
                let _ = tx.send(UpdateEvent::CheckDone(result));
                ctx.request_repaint();
            });
        if let Err(e) = spawned {
            self.checking_update = false;
            self.update_status = Some(format!("Gagal memulai pemeriksaan: {e}"));
            self.update_log_line(format!("Gagal memulai pemeriksaan pembaruan: {e}"));
        }
    }

    /// Klik kedua: unduh dan pasang di worker thread. Tidak ada
    /// unduhan sebelum klik ini.
    fn start_update_install(&mut self, ctx: &egui::Context) {
        let Some(release) = self.update_available.clone() else {
            return;
        };
        if self.installing_update || self.checking_update {
            return;
        }
        self.installing_update = true;
        self.update_progress = None;
        self.update_log_line(format!(
            "Pengguna menekan \"Unduh dan pasang\" untuk versi {}.",
            release.version()
        ));
        let (tx, rx) = mpsc::channel::<UpdateEvent>();
        self.update_rx = Some(rx);
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("yukisurf-update-install".into())
            .spawn(move || {
                let result = updater::download_and_install(&release, &tx);
                let _ = tx.send(UpdateEvent::InstallDone(result));
                ctx.request_repaint();
            });
        if let Err(e) = spawned {
            self.installing_update = false;
            self.update_status = Some(format!("Gagal memulai pemasangan: {e}"));
            self.update_log_line(format!("Gagal memulai pemasangan pembaruan: {e}"));
        }
    }

    /// Target dari peluncuran kedua (klik link di aplikasi
    /// lain, buka .html, klik shortcut lagi): buka tab baru
    /// dan bawa jendela ke depan. Tanpa target = fokus saja.
    fn drain_instance_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.instance_rx.try_recv() {
            match event {
                InstanceEvent::Open(targets) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    if let Some(hwnd) = self.hwnd {
                        instance::focus_window(hwnd);
                    }
                    if targets.is_empty() {
                        self.log_line(
                            "YukiSurf dibuka lagi; menampilkan jendela yang sudah berjalan."
                                .to_string(),
                        );
                    }
                    for target in targets {
                        self.log_line(format!(
                            "Link dari aplikasi lain dibuka di tab baru: {target}"
                        ));
                        self.new_tab(Some(target));
                    }
                }
                InstanceEvent::ListenerError(message) => self.log_line(message),
            }
        }
    }

    fn drain_update_events(&mut self) {
        let Some(rx) = self.update_rx.take() else {
            return;
        };
        let mut keep_rx = true;
        while let Ok(event) = rx.try_recv() {
            match event {
                UpdateEvent::Log(message) => self.update_log_line(message),
                UpdateEvent::Progress { downloaded, total } => {
                    self.update_progress = Some((downloaded, total));
                }
                UpdateEvent::CheckDone(result) => {
                    self.checking_update = false;
                    keep_rx = false;
                    match result {
                        Ok(Some(release)) => {
                            self.last_update_check = Some(Instant::now());
                            self.update_status =
                                Some(format!("Pembaruan tersedia: {}", release.name));
                            self.update_available = Some(release);
                            self.notes_expanded = false;
                        }
                        Ok(None) => {
                            self.last_update_check = Some(Instant::now());
                            self.update_status = Some(format!(
                                "Sudah versi terbaru ({})",
                                updater::CURRENT_VERSION
                            ));
                            self.update_available = None;
                        }
                        Err(e) => {
                            self.update_status = Some(format!("Gagal memeriksa pembaruan: {e}"));
                            self.update_log_line(format!("Pemeriksaan pembaruan gagal: {e}"));
                        }
                    }
                }
                UpdateEvent::InstallDone(result) => {
                    self.installing_update = false;
                    self.update_progress = None;
                    keep_rx = false;
                    match result {
                        Ok(()) => {
                            // Instance baru sudah dibuka updater;
                            // simpan sesi/pengaturan lalu keluar.
                            self.save_session();
                            self.save_config();
                            self.update_log_line(
                                "Menutup versi lama; YukiSurf versi baru sudah berjalan."
                                    .to_string(),
                            );
                            std::process::exit(0);
                        }
                        Err(e) => {
                            self.update_status = Some(format!("Pembaruan gagal: {e}"));
                        }
                    }
                }
            }
        }
        if keep_rx {
            self.update_rx = Some(rx);
        }
    }

    /// Siapkan daftar filter + mesin adblock di worker thread.
    /// `force_update` mengunduh ulang semua daftar dari sumbernya.
    fn start_filter_prepare(&mut self, ctx: &egui::Context, force_update: bool) {
        if self.filter_busy {
            return;
        }
        self.filter_busy = true;
        self.filter_force_pending = force_update;
        self.filter_error = None;
        if force_update {
            self.log_line("Memperbarui daftar filter dari sumbernya…".to_string());
        }
        let (tx, rx) = mpsc::channel::<FilterEvent>();
        self.filter_rx = Some(rx);
        let dir = self.store.dir.clone();
        let ctx = ctx.clone();
        let options = PrepareOptions {
            force_update,
            disabled_lists: self.config.disabled_lists.clone(),
            user_rules: self
                .config
                .custom_rules
                .iter()
                .filter(|r| r.enabled)
                .map(|r| r.rule.clone())
                .chain(self.config.picker_rules.iter().cloned())
                .collect(),
        };
        let spawned = std::thread::Builder::new()
            .name("yukisurf-filters".into())
            .spawn(move || {
                crate::adblock::prepare(&dir, &options, &tx);
                ctx.request_repaint();
            });
        if let Err(e) = spawned {
            self.filter_busy = false;
            self.filter_error = Some(format!("Gagal memulai penyiapan adblock: {e}"));
            self.log_line(format!("Gagal memulai penyiapan adblock: {e}"));
        }
    }

    /// Auto-update daftar filter (milestone 3.1): bila toggle
    /// menyala dan pembaruan terakhir >24 jam, perbarui di latar
    /// belakang. Mesin lama tetap jalan selama unduhan, jadi
    /// pemutaran tidak terganggu.
    fn maybe_auto_update_filters(&mut self, ctx: &egui::Context) {
        if self.freeze_state == FreezeState::Full {
            // Pekerjaan latar ditunda selama Beku Penuh (dicatat
            // saat transisi masuk Beku Penuh).
            return;
        }
        if !self.config.filter_auto_update || self.filter_busy {
            return;
        }
        if self.last_filter_schedule_check.elapsed() < Duration::from_secs(60) {
            return;
        }
        self.last_filter_schedule_check = Instant::now();
        if filter_update_due(self.config.filter_last_update_unix, now_unix()) {
            self.log_line(
                "Pembaruan otomatis daftar filter + scriptlet dimulai (>24 jam).".to_string(),
            );
            self.start_filter_prepare(ctx, true);
        }
    }

    fn drain_filter_events(&mut self) {
        let Some(rx) = self.filter_rx.take() else {
            return;
        };
        let mut keep_rx = true;
        while let Ok(event) = rx.try_recv() {
            match event {
                FilterEvent::Log(message) => self.log_line(message),
                FilterEvent::Status(statuses) => self.filter_statuses = statuses,
                FilterEvent::Done(result) => {
                    self.filter_busy = false;
                    keep_rx = false;
                    match *result {
                        Ok((engine, statuses, fn_names, scriptlet_count)) => {
                            self.filter_statuses = statuses;
                            self.filter_error = None;
                            if self.filter_force_pending {
                                self.config.filter_last_update_unix = now_unix();
                                self.config.filter_last_update_label = crate::store::timestamp();
                                self.save_config();
                            }
                            self.filter_force_pending = false;
                            // Cek jadwal auto-update segera sesudah
                            // mesin pertama siap.
                            self.last_filter_schedule_check =
                                Instant::now() - Duration::from_secs(61);
                            // Sumber yang gagal/basi/mati disebut
                            // namanya supaya bisa didiagnosis,
                            // bukan diam-diam dianggap segar.
                            let problems: Vec<String> = self
                                .filter_statuses
                                .iter()
                                .filter(|st| {
                                    matches!(st.state, ListState::Failed(_) | ListState::Stale(_))
                                })
                                .map(|st| {
                                    LISTS
                                        .iter()
                                        .chain(SCRIPTLET_SOURCES.iter())
                                        .find(|d| d.id == st.id)
                                        .map(|d| d.name.to_string())
                                        .unwrap_or_else(|| st.id.clone())
                                })
                                .collect();
                            if !problems.is_empty() {
                                self.log_line(format!(
                                    "Sebagian sumber adblock gagal diperbarui / memakai salinan lama: {}. Periksa Pengaturan > Adblock lalu tekan Perbarui daftar filter lagi.",
                                    problems.join(", ")
                                ));
                            }
                            self.adblock.set_engine(engine, fn_names, scriptlet_count);
                            // Tab yang sudah navigasi sebelum mesin
                            // siap (sesi dipulihkan) / sebelum
                            // pembaruan: terapkan kosmetik +
                            // scriptlet sekarang, jangan tunggu
                            // muat ulang manual.
                            for tab in &self.tabs {
                                if !tab.frozen {
                                    if let Some(view) = tab.view.as_ref() {
                                        view.reapply_cosmetic(&self.tx, &self.ctx);
                                    }
                                }
                            }
                            self.log_line(
                                "Mesin adblock terpasang dan diterapkan ke tab terbuka; muat ulang halaman bila perlindungan penuh belum terasa (scriptlet lama di halaman tidak diganti di tempat)."
                                    .to_string(),
                            );
                        }
                        Err((message, statuses)) => {
                            self.filter_statuses = statuses;
                            self.filter_error = Some(message);
                            self.filter_force_pending = false;
                        }
                    }
                }
            }
        }
        if keep_rx {
            self.filter_rx = Some(rx);
        }
    }

    // --- Mode Beku + tab tidur + mini player (milestone 4) ---

    /// Umpan satu nilai mentah IsDocumentPlayingAudio (event
    /// WebView2 atau polling shell — keduanya lewat sini) ke
    /// debounce tab. Hanya transisi STABIL yang mengubah
    /// state dan dicatat log: mulai diakui segera, berhenti
    /// setelah "tidak audio" stabil 3 detik (4.1.1; log
    /// pemilik 2026-12-27 menunjukkan nilai mentah berosilasi
    /// belasan kali di tab YouTube biasa dan tiap osilasi
    /// dulu jadi dua baris log + reset masa tenggang).
    fn set_tab_audio(&mut self, index: usize, playing: bool) {
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        let now_ms = tab.audio_epoch.elapsed().as_millis() as u64;
        let Some(transition) = tab.audio_debounce.observe(playing, now_ms) else {
            return;
        };
        tab.playing_audio = tab.audio_debounce.stable_playing();
        let title = log_tab_label(tab.private, &tab.title);
        let id = tab.id;
        match transition {
            AudioTransition::Started => {
                tab.last_audio_end = None;
                self.media_tab_id = Some(id);
                self.freeze_log_line(format!(
                    "Tab audio terdeteksi: \"{title}\" — dikecualikan dari pembekuan, mini player aktif."
                ));
            }
            AudioTransition::Stopped {
                stopped_at_ms,
                flickers_suppressed,
            } => {
                // Masa tenggang dihitung dari awal senyap yang
                // tidak terputus, bukan dari konfirmasi debounce.
                let silent_for = Duration::from_millis(now_ms.saturating_sub(stopped_at_ms));
                tab.last_audio_end = Instant::now().checked_sub(silent_for);
                let flicker_note = if flickers_suppressed > 0 {
                    format!(" ({flickers_suppressed} kedip deteksi singkat diredam)")
                } else {
                    String::new()
                };
                self.freeze_log_line(format!(
                    "Audio berhenti di \"{title}\"; masa tenggang {} detik sebelum boleh dibekukan.{flicker_note}",
                    self.config.freeze_grace_secs
                ));
            }
        }
    }

    /// Bekukan satu tab: sembunyikan controller dulu (syarat
    /// TrySuspend), target memori rendah, lalu TrySuspend.
    /// Hasil akhir datang sebagai SuspendResult dan dicatat.
    fn freeze_tab(&mut self, index: usize, reason: FreezeReason, ctx: &egui::Context) {
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        if tab.frozen || tab.suspend_pending || tab.view.is_none() {
            return;
        }
        // Percobaan gagal tidak diulang tiap detik.
        if let Some(attempt) = tab.last_suspend_attempt {
            if attempt.elapsed() < Duration::from_secs(30) {
                return;
            }
        }
        let title = log_tab_label(tab.private, &tab.title);
        tab.frozen = true;
        tab.freeze_reason = Some(reason);
        tab.suspend_pending = true;
        tab.last_suspend_attempt = Some(Instant::now());
        tab.last_visible = false;
        let view = tab.view.as_ref().unwrap();
        // Tab beku tidak boleh auto-scroll Shorts.
        if is_shorts_url(&tab.url) {
            view.set_shorts_auto_scroll(&auto_scroll_script(false), &self.tx, ctx);
        }
        view.set_visible(false);
        let memory_result = view.set_memory_low(true);
        view.try_suspend(&self.tx, ctx);
        if let Err(e) = memory_result {
            self.freeze_log_line(format!(
                "Target memori rendah gagal untuk tab \"{title}\": {e}"
            ));
        }
        self.freeze_log_line(format!("Membekukan tab \"{title}\" ({}).", reason.label()));
    }

    /// Bangunkan satu tab beku dan catat alasannya.
    fn resume_tab(&mut self, index: usize, why: &str) {
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        if !tab.frozen && !tab.suspend_pending {
            return;
        }
        let title = log_tab_label(tab.private, &tab.title);
        tab.frozen = false;
        tab.freeze_reason = None;
        tab.suspend_pending = false;
        tab.last_suspend_attempt = None;
        tab.last_active_at = Instant::now();
        let mut errors = Vec::new();
        if let Some(view) = tab.view.as_ref() {
            if let Err(e) = view.resume() {
                errors.push(format!("Tab \"{title}\" gagal dibangunkan: {e}"));
            }
            if let Err(e) = view.set_memory_low(false) {
                errors.push(format!(
                    "Target memori normal gagal untuk tab \"{title}\": {e}"
                ));
            }
        }
        for error in errors {
            self.freeze_log_line(error);
        }
        self.freeze_log_line(format!("Tab \"{title}\" dibangunkan ({why})."));
        self.apply_shorts_auto_scroll(index);
    }

    /// Terapkan keputusan bekukan/bangun ke semua tab sesuai
    /// keadaan saat ini. Tab bangun satu-satu lewat keputusan
    /// ini (klik/alt-tab/audio), bukan serentak tanpa alasan.
    fn apply_freeze_decisions(&mut self, ctx: &egui::Context) {
        let sleep_after = if self.config.tab_sleep_minutes == 0 {
            None
        } else {
            Some(self.config.tab_sleep_minutes.saturating_mul(60))
        };
        let mut to_freeze: Vec<(usize, FreezeReason)> = Vec::new();
        let mut to_resume: Vec<(usize, FreezeReason)> = Vec::new();
        for (index, tab) in self.tabs.iter().enumerate() {
            let input = TabFreezeInput {
                is_active: index == self.active,
                has_page: tab.view.is_some() && !tab.is_new_tab(),
                playing_audio: tab.playing_audio,
                audio_stopped_secs_ago: tab.last_audio_end.map(|end| end.elapsed().as_secs()),
                grace_secs: self.config.freeze_grace_secs,
                pinned_no_freeze: tab.pinned_no_freeze,
                idle_secs: tab.last_active_at.elapsed().as_secs(),
                sleep_after_secs: sleep_after,
            };
            match decide_tab(self.freeze_state, self.freeze_manual, &input) {
                TabDecision::Freeze(reason) => {
                    if !tab.frozen {
                        to_freeze.push((index, reason));
                    }
                }
                TabDecision::Awake(reason) => {
                    if tab.frozen {
                        to_resume.push((index, reason));
                    }
                }
            }
        }
        for (index, reason) in to_resume {
            self.resume_tab(index, reason.label());
        }
        for (index, reason) in to_freeze {
            self.freeze_tab(index, reason, ctx);
        }
    }

    fn start_media_keys(&mut self, ctx: &egui::Context) {
        if self.media_keys.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel::<MediaKeyEvent>();
        match MediaKeyGuard::start(tx, ctx.clone()) {
            Ok(guard) => {
                self.media_keys = Some(guard);
                self.media_key_rx = Some(rx);
            }
            Err(e) => {
                self.freeze_log_line(format!(
                    "Tombol media keyboard tidak bisa diaktifkan selama Mode Beku: {e}"
                ));
            }
        }
    }

    fn stop_media_keys(&mut self) {
        if self.media_keys.take().is_some() {
            // Drop penjaga melepas RegisterHotKey dan menunggu
            // thread-nya selesai: tombol kembali ke aplikasi lain.
            self.media_key_rx = None;
            self.freeze_log_line(
                "Tombol media keyboard dilepas (Mode Beku tidak aktif).".to_string(),
            );
        }
    }

    /// Transisi keadaan Mode Beku: log, prioritas, tombol media,
    /// penundaan pekerjaan latar.
    fn transition_freeze_state(
        &mut self,
        new_state: FreezeState,
        trigger: Option<String>,
        ctx: &egui::Context,
    ) {
        let old_state = self.freeze_state;
        self.freeze_trigger_active = trigger.clone();
        if old_state == new_state {
            return;
        }
        self.freeze_state = new_state;
        let trigger_text = trigger
            .as_deref()
            .map(|t| format!(" Pemicu: {t}."))
            .unwrap_or_default();
        self.freeze_log_line(format!(
            "Mode Beku: {} -> {}.{}",
            old_state.label(),
            new_state.label(),
            trigger_text
        ));
        if new_state == FreezeState::Full {
            for line in crate::freeze::apply_full_priority() {
                self.freeze_log_line(line);
            }
            self.priority_applied = true;
            self.freeze_log_line(
                "Pekerjaan latar ditunda selama Beku Penuh: pembaruan otomatis daftar filter dan cek pembaruan aplikasi tidak jalan sampai bangun. Unduhan yang sudah berjalan dibiarkan selesai."
                    .to_string(),
            );
        } else if old_state == FreezeState::Full && self.priority_applied {
            for line in crate::freeze::restore_priority() {
                self.freeze_log_line(line);
            }
            self.priority_applied = false;
        }
        if new_state.is_frozen_mode() {
            self.start_media_keys(ctx);
        } else {
            self.stop_media_keys();
        }
    }

    /// Aksi mini player / tombol media ke tab musik.
    fn media_action(&mut self, action: MediaAction, ctx: &egui::Context, source: &str) {
        let Some(media_id) = self.media_tab_id else {
            self.freeze_log_line(format!(
                "Aksi media {} dari {source} diabaikan: belum ada tab musik.",
                action.label()
            ));
            return;
        };
        let Some(index) = self.tabs.iter().position(|t| t.id == media_id) else {
            self.media_tab_id = None;
            self.freeze_log_line(format!(
                "Aksi media {} dari {source} diabaikan: tab musik sudah ditutup.",
                action.label()
            ));
            return;
        };
        let title = self.tab_log_label(index);
        if self.tabs[index].frozen {
            self.resume_tab(index, "aksi media");
        }
        match self.tabs[index].view.as_ref() {
            Some(view) => {
                view.media_control(action, &self.tx, ctx);
                self.freeze_log_line(format!(
                    "Aksi media {} dari {source} dikirim ke tab musik \"{title}\".",
                    action.label()
                ));
                self.last_media_poll = Instant::now() - Duration::from_secs(3);
            }
            None => {
                self.freeze_log_line(format!(
                    "Aksi media {} dari {source} gagal: tab musik \"{title}\" belum punya halaman web.",
                    action.label()
                ));
            }
        }
    }

    fn drain_media_key_events(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.media_key_rx.take() else {
            return;
        };
        let mut actions = Vec::new();
        let mut logs = Vec::new();
        while let Ok(event) = rx.try_recv() {
            match event {
                MediaKeyEvent::Action(action) => actions.push(action),
                MediaKeyEvent::Log(message) => logs.push(message),
            }
        }
        self.media_key_rx = Some(rx);
        for message in logs {
            self.freeze_log_line(message);
        }
        for action in actions {
            self.media_action(action, ctx, "tombol media keyboard");
        }
    }

    /// Tick Mode Beku (1 detik): deteksi jendela depan + pemicu
    /// berjalan (read-only), polling audio, keputusan tab, dan
    /// polling mini player. Hemat: snapshot proses sekali per
    /// detik, tanpa menyentuh proses pemicu sama sekali.
    fn freeze_tick(&mut self, ctx: &egui::Context, force: bool) {
        if !force && self.last_freeze_tick.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last_freeze_tick = Instant::now();

        // Tab aktif selalu segar untuk hitungan tab tidur.
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.last_active_at = Instant::now();
        }

        let (foreground_trigger, running) =
            if self.config.freeze_enabled && self.freeze_manual == ManualOverride::Auto {
                let foreground = foreground_info();
                // Jendela depan YukiSurf sendiri tidak pernah
                // pemicu: keadaan Ringan bila pemicu berjalan.
                let foreground_trigger = if foreground.is_self {
                    None
                } else {
                    foreground
                        .exe_name
                        .as_deref()
                        .filter(|exe| trigger_matches(&self.config.freeze_triggers, exe))
                        .map(|exe| exe.to_string())
                };
                let running = running_triggers(&self.config.freeze_triggers);
                (foreground_trigger, running)
            } else {
                (None, Vec::new())
            };
        let new_state = compute_state(
            self.config.freeze_enabled,
            self.freeze_manual,
            foreground_trigger.is_some(),
            !running.is_empty(),
        );
        let trigger_label = foreground_trigger
            .clone()
            .or_else(|| running.first().cloned());
        self.transition_freeze_state(new_state, trigger_label, ctx);

        // Cek pembaruan otomatis yang tertunda sejak dibuka:
        // jalan begitu tidak Beku Penuh.
        if self.auto_update_pending && self.freeze_state != FreezeState::Full {
            self.auto_update_pending = false;
            self.start_update_check(ctx, true);
        }

        // Polling audio semua tab berhalaman (cadangan event
        // IsDocumentPlayingAudioChanged). Kegagalan dicatat
        // sekali per tab; tab yang audionya tidak terbaca tidak
        // dibekukan atas dasar tebakan bila pernah audio.
        let mut audio_changes: Vec<(usize, bool)> = Vec::new();
        let mut audio_errors: Vec<String> = Vec::new();
        for (index, tab) in self.tabs.iter_mut().enumerate() {
            if tab.frozen || tab.view.is_none() || tab.is_new_tab() {
                continue;
            }
            match tab.view.as_ref().unwrap().is_playing_audio() {
                Ok(playing) => {
                    // Semua hasil polling diumpan ke debounce,
                    // bukan hanya yang beda dari state stabil:
                    // umpan berulang inilah yang mengonfirmasi
                    // berhenti stabil / membatalkan calon berhenti.
                    audio_changes.push((index, playing));
                }
                Err(e) => {
                    if !tab.audio_error_logged {
                        tab.audio_error_logged = true;
                        audio_errors.push(format!(
                            "Deteksi audio gagal untuk tab \"{}\": {e}.",
                            tab.title
                        ));
                    }
                }
            }
        }
        for message in audio_errors {
            self.freeze_log_line(message);
        }
        for (index, playing) in audio_changes {
            self.set_tab_audio(index, playing);
        }

        self.apply_freeze_decisions(ctx);

        // Polling mini player tiap 2 detik untuk tab musik.
        if self.last_media_poll.elapsed() >= Duration::from_secs(2) {
            if let Some(media_id) = self.media_tab_id {
                if let Some(tab) = self.tabs.iter().find(|t| t.id == media_id) {
                    if !tab.frozen {
                        if let Some(view) = tab.view.as_ref() {
                            view.poll_media(&self.tx, ctx);
                            self.last_media_poll = Instant::now();
                        }
                    }
                }
            }
        }
    }

    fn blocked_log_line(&mut self, source_host: &str, url: &str, kind: &str) {
        let short_url: String = if url.chars().count() > 160 {
            format!("{}…", url.chars().take(160).collect::<String>())
        } else {
            url.to_string()
        };
        let line = format!(
            "[{}] {} ← {} ({})",
            crate::store::timestamp(),
            if source_host.is_empty() {
                "?"
            } else {
                source_host
            },
            short_url,
            kind
        );
        // Log diblokir dibatasi 300 baris terakhir dan baris
        // berulang digabung dengan hitungan ×N (milestone 3.1);
        // log utama hanya menerima ringkasan per halaman.
        let key = blocked_log_key(source_host, url, kind);
        self.blocked_log.push(&key, line, 300);
    }

    fn save_config(&mut self) {
        if let Err(e) = self.store.save_config(&self.config) {
            self.log_line(format!("Gagal menyimpan pengaturan: {e}"));
        }
    }

    /// Terapkan flag auto-scroll Shorts ke satu tab (v0.1.1).
    /// Hanya tab aktif yang tidak beku yang boleh menyala;
    /// tab latar/beku selalu menerima flag mati. Script JS
    /// sendiri menjaga host+path, jadi SPA keluar /shorts/
    /// berhenti sendiri. Toggle langsung berlaku tanpa reload.
    fn apply_shorts_auto_scroll(&self, index: usize) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        if !is_shorts_url(&tab.url) {
            return;
        }
        let Some(view) = tab.view.as_ref() else {
            return;
        };
        let enabled = self.config.auto_scroll_shorts && index == self.active && !tab.frozen;
        view.set_shorts_auto_scroll(&auto_scroll_script(enabled), &self.tx, &self.ctx);
    }

    fn apply_shorts_auto_scroll_all(&self) {
        for index in 0..self.tabs.len() {
            self.apply_shorts_auto_scroll(index);
        }
    }

    /// Toggle auto-scroll Shorts dari Pengaturan/toolbar:
    /// persisten, tercatat, langsung berlaku di halaman
    /// Shorts yang sedang terbuka.
    fn set_auto_scroll_shorts(&mut self, enabled: bool) {
        self.config.auto_scroll_shorts = enabled;
        self.save_config();
        self.log_line(if enabled {
            "Auto-scroll YouTube Shorts dinyalakan: Short yang selesai otomatis pindah ke berikutnya (tab aktif saja, tidak saat dijeda).".to_string()
        } else {
            "Auto-scroll YouTube Shorts dimatikan.".to_string()
        });
        self.apply_shorts_auto_scroll_all();
    }

    fn save_bookmarks(&mut self) {
        if let Err(e) = self.store.save_bookmarks(&self.bookmarks) {
            self.log_line(format!("Gagal menyimpan bookmark: {e}"));
        }
    }

    fn save_history(&mut self) {
        if let Err(e) = self.store.save_history(&self.history) {
            self.log_line(format!("Gagal menyimpan history: {e}"));
        }
    }

    fn save_downloads(&mut self) {
        // Unduhan privat tidak pernah masuk berkas riwayat.
        let persisted = downloads_to_persist(&self.downloads);
        if let Err(e) = self.store.save_downloads(&persisted) {
            self.log_line(format!("Gagal menyimpan riwayat unduhan: {e}"));
        }
    }

    /// Kategori unduhan efektif: config pengguna bila sah,
    /// bawaan IDM bila config sedang tidak sah (mis. tengah
    /// diedit) — unduhan tidak boleh gagal karena edit setengah.
    fn effective_download_categories(&self) -> Vec<DownloadCategory> {
        if validate_categories(&self.config.download_categories).is_empty() {
            self.config.download_categories.clone()
        } else {
            default_download_categories()
        }
    }

    /// Folder tujuan kategori: Downloads + subfolder bila
    /// pisah folder menyala, selain itu Downloads langsung.
    fn category_folder(&self, category: &DownloadCategory) -> std::path::PathBuf {
        let base = user_downloads_dir();
        if self.config.download_split_folders && !category.subfolder.trim().is_empty() {
            base.join(category.subfolder.trim())
        } else {
            base
        }
    }

    /// Tentukan tujuan akhir unduhan: buat folder (gagal =
    /// fallback Downloads + catatan jujur), nama unik tidak
    /// menimpa. Mengembalikan (target, nama akhir, catatan).
    fn download_target(
        &self,
        file_name: &str,
        folder: &std::path::Path,
    ) -> (String, String, Option<String>) {
        let mut note = None;
        let mut dir = folder.to_path_buf();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            let fallback = user_downloads_dir();
            note = Some(format!(
                "Folder tujuan {} gagal dibuat ({e}); unduhan dialihkan ke {}.",
                dir.display(),
                fallback.display()
            ));
            dir = fallback;
            let _ = std::fs::create_dir_all(&dir);
        }
        let dir_for_exists = dir.clone();
        let final_name = unique_file_name(file_name, |candidate| {
            dir_for_exists.join(candidate).exists()
        });
        (
            dir.join(&final_name).display().to_string(),
            final_name,
            note,
        )
    }

    fn push_download_notification(
        &mut self,
        download_id: u64,
        title: String,
        body: String,
        target_path: String,
        finished: bool,
        secs: u64,
    ) {
        let id = self.next_notification_id;
        self.next_notification_id += 1;
        upsert_download_notification(
            &mut self.download_notifications,
            DownloadNotification {
                id,
                download_id,
                title,
                body,
                target_path,
                finished,
                expires: Instant::now() + Duration::from_secs(secs),
            },
        );
    }

    /// Jawab dialog unduhan terdepan: Start/Nanti/Batal.
    /// Batal dicatat log + masuk panel sebagai dibatalkan;
    /// nama/alamat privat tidak masuk log/riwayat persisten.
    fn answer_download_dialog(&mut self, action: &str) {
        if self.download_queue.is_empty() {
            return;
        }
        let pending = self.download_queue.remove(0);
        self.download_dialog_shown = None;
        if action == "cancel" {
            if let Some(engine) = self.engine.as_ref() {
                engine.resolve_download(pending.req_id, None);
            }
            let categories = self.effective_download_categories();
            let category = categories
                .get(pending.category_index)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| "General".to_string());
            self.downloads.insert(
                0,
                DownloadRecord {
                    id: pending.download_id,
                    file_name: pending.file_name.clone(),
                    source_url: if pending.private {
                        String::new()
                    } else {
                        pending.source_url.clone()
                    },
                    target_path: String::new(),
                    total_bytes: pending.total_bytes,
                    received_bytes: 0,
                    status: DownloadStatus::Canceled,
                    started_unix: now_unix(),
                    private: pending.private,
                    interrupt_reason: "dibatalkan di dialog unduhan".to_string(),
                    category,
                },
            );
            self.save_downloads();
            if pending.private {
                self.log_line(
                    "Unduhan privat dibatalkan di dialog (nama/alamat tidak dicatat).".to_string(),
                );
            } else {
                self.log_line(format!(
                    "Unduhan dibatalkan di dialog: {} ({})",
                    pending.file_name, pending.source_url
                ));
            }
            return;
        }
        let categories = self.effective_download_categories();
        let category = categories
            .get(pending.category_index)
            .cloned()
            .unwrap_or_else(|| default_download_categories().pop().unwrap());
        let folder = if pending.folder_custom {
            std::path::PathBuf::from(pending.folder_text.trim())
        } else {
            self.category_folder(&category)
        };
        let clean_name = sanitize_file_name(pending.file_name.trim());
        let (target_path, final_name, note) = self.download_target(&clean_name, &folder);
        if let Some(note) = note.clone() {
            if pending.private {
                self.log_line(
                    "Folder kategori unduhan privat gagal dibuat; dialihkan ke folder Downloads."
                        .to_string(),
                );
            } else {
                self.log_line(note.clone());
            }
            self.push_download_notification(
                pending.download_id,
                "Folder tujuan dialihkan".to_string(),
                note,
                target_path.clone(),
                true,
                12,
            );
        }
        let decision = DownloadDecision {
            target_path,
            file_name: final_name,
            category: category.name.clone(),
            queued: action == "later",
        };
        let answered = self
            .engine
            .as_ref()
            .map(|engine| engine.resolve_download(pending.req_id, Some(decision)))
            .unwrap_or(false);
        if !answered {
            if pending.private {
                self.log_line(
                    "Dialog unduhan privat dijawab tetapi unduhan sudah tidak menunggu."
                        .to_string(),
                );
            } else {
                self.log_line(format!(
                    "Dialog unduhan dijawab tetapi unduhan {} sudah tidak menunggu (mungkin timeout).",
                    pending.file_name
                ));
            }
        }
    }

    /// Dialog unduhan terdepan yang diabaikan melewati timeout
    /// dibatalkan + log, supaya deferral tidak menggantung.
    /// Tab lain tetap bisa dipakai selama dialog menunggu
    /// (dialog hanya menggantikan area konten, bukan modal OS).
    fn expire_download_dialogs(&mut self) {
        let Some(front) = self.download_queue.first() else {
            self.download_dialog_shown = None;
            return;
        };
        let req_id = front.req_id;
        match self.download_dialog_shown {
            Some((shown_id, since)) if shown_id == req_id => {
                if since.elapsed() >= Duration::from_secs(DOWNLOAD_DIALOG_TIMEOUT_SECS) {
                    let private = front.private;
                    let file_name = front.file_name.clone();
                    self.answer_download_dialog("cancel");
                    if private {
                        self.log_line(
                            "Dialog unduhan privat tidak dijawab 5 menit; unduhan dibatalkan."
                                .to_string(),
                        );
                    } else {
                        self.log_line(format!(
                            "Dialog unduhan {file_name} tidak dijawab 5 menit; unduhan dibatalkan."
                        ));
                    }
                }
            }
            _ => {
                self.download_dialog_shown = Some((req_id, Instant::now()));
            }
        }
    }

    /// Simpan config kategori unduhan hanya bila sah; edit
    /// tidak sah tampil sebagai error di Pengaturan dan
    /// config tersimpan terakhir tetap yang sah.
    fn save_download_categories_if_valid(&mut self) -> Vec<String> {
        let errors = validate_categories(&self.config.download_categories);
        if errors.is_empty() {
            self.save_config();
        }
        errors
    }

    fn resync_download_ext_texts(&mut self) {
        self.download_ext_texts = self
            .config
            .download_categories
            .iter()
            .map(|c| c.extensions.join(" "))
            .collect();
    }

    fn private_tab_count(&self) -> usize {
        self.tabs.iter().filter(|t| t.private).count()
    }

    /// Label tab aman untuk log (judul privat disamarkan).
    fn tab_log_label(&self, index: usize) -> String {
        self.tabs
            .get(index)
            .map(|t| log_tab_label(t.private, &t.title))
            .unwrap_or_else(|| "tab".to_string())
    }

    fn mark_session_dirty(&mut self) {
        if self.session_dirty_since.is_none() {
            self.session_dirty_since = Some(Instant::now());
        }
    }

    fn save_session(&mut self) {
        // Tab privat tidak dipulihkan setelah restart/update:
        // tidak ditulis ke session.json sama sekali, dan indeks
        // aktif dipetakan ke daftar tab biasa yang tersisa.
        let mut active = 0usize;
        let mut tabs: Vec<SessionTab> = Vec::new();
        for (index, tab) in self.tabs.iter().enumerate() {
            if !should_persist_session_tab(tab.private) {
                continue;
            }
            if index <= self.active {
                active = tabs.len();
            }
            tabs.push(SessionTab {
                url: if tab.is_new_tab() {
                    String::new()
                } else {
                    tab.url.clone()
                },
                title: tab.title.clone(),
                no_freeze: tab.pinned_no_freeze,
            });
        }
        if tabs.is_empty() {
            tabs.push(SessionTab {
                url: String::new(),
                title: "Tab baru".to_string(),
                no_freeze: false,
            });
            active = 0;
        }
        let session = Session { tabs, active };
        if let Err(e) = self.store.save_session(&session) {
            self.log_line(format!("Gagal menyimpan sesi: {e}"));
        }
        self.session_dirty_since = None;
    }

    fn sync_address_text(&mut self) {
        if let Some(tab) = self.tabs.get(self.active) {
            self.address_text = if tab.is_new_tab() {
                String::new()
            } else {
                tab.url.clone()
            };
        }
    }

    fn active_tab(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    /// Buat controller tab bila belum ada (lazy). Mengembalikan true
    /// bila tab siap dinavigasi.
    fn ensure_view(&mut self, index: usize) -> bool {
        if self.tabs[index].view.is_some() {
            return true;
        }
        let Some(engine) = self.engine.as_ref() else {
            return false;
        };
        let id = self.tabs[index].id;
        let private = self.tabs[index].private;
        // Controller dibuat kosong; navigasi dilakukan pemanggil supaya
        // urutan handler terpasang dulu sebelum halaman dimuat.
        // Tab privat memakai profil InPrivate WebView2; kegagalan
        // runtime dicatat jelas dan tab tidak jadi tab biasa.
        match engine.create_tab(id, "", private) {
            Ok(view) => {
                self.tabs[index].view = Some(view);
                self.tabs[index].last_visible = false;
                self.tabs[index].last_bounds = None;
                true
            }
            Err(e) => {
                self.log_line(if private {
                    format!("Gagal membuat tab privat: {e}")
                } else {
                    format!("Gagal membuat tab web: {e}")
                });
                false
            }
        }
    }

    fn activate(&mut self, index: usize, focus_web: bool) {
        if index >= self.tabs.len() {
            return;
        }
        // Tab yang ditinggalkan mulai menghitung tab tidur dari
        // sekarang; tab tujuan dibangunkan bila beku (klik =
        // bangun satu tab ini saja).
        let previous_index = self.active;
        if self.active != index {
            if let Some(previous) = self.tabs.get_mut(self.active) {
                previous.last_active_at = Instant::now();
            }
            // Bar find milik tab lama; tutup saat pindah tab.
            self.close_find();
        }
        self.active = index;
        // Tab aktif wajib terlihat di strip (Ctrl+Tab,
        // Ctrl+1..9, tab baru, klik daftar tab): strip
        // menggeser secukupnya frame berikutnya (5.1.2).
        self.tab_scroll_to_active = true;
        if self.tabs[index].frozen {
            self.resume_tab(index, "diklik/dipilih");
        }
        self.tabs[index].last_active_at = Instant::now();
        self.panel = Panel::None;
        self.suggestion_index = None;
        self.sync_address_text();
        self.mark_session_dirty();
        let needs_load = !self.tabs[index].is_new_tab() && self.tabs[index].view.is_none();
        if needs_load && self.ensure_view(index) {
            let url = self.tabs[index].url.clone();
            self.navigate_tab(index, &url);
        }
        if focus_web {
            if let Some(view) = self.tabs[index].view.as_ref() {
                if !self.tabs[index].is_new_tab() {
                    view.focus();
                }
            }
        }
        // Auto-scroll Shorts hanya tab aktif: matikan di tab
        // yang ditinggalkan, nyalakan di tab tujuan bila toggle on.
        if previous_index != index {
            self.apply_shorts_auto_scroll(previous_index);
        }
        self.apply_shorts_auto_scroll(index);
    }

    fn new_tab(&mut self, url: Option<String>) {
        self.new_tab_inner(url, false);
    }

    /// Tab privat baru (Ctrl+Shift+N / tombol Privat): profil
    /// InPrivate terpisah, tidak dicatat history/sesi.
    fn new_private_tab(&mut self) {
        self.reveal_toolbar();
        self.new_tab_inner(None, true);
        self.log_line(
            "Tab privat dibuka. Kunjungan privat tidak dicatat ke history/sesi; \
             profil privat dibersihkan saat tab privat terakhir ditutup."
                .to_string(),
        );
    }

    fn new_tab_inner(&mut self, url: Option<String>, private: bool) {
        // Tab website baru (mis. jendela baru dari halaman):
        // toolbar muncul sebentar supaya konteks tab terlihat.
        if url.as_deref().map(|u| !u.is_empty()).unwrap_or(false) {
            self.reveal_toolbar();
        }
        let id = self.alloc_id();
        let url = url.unwrap_or_default();
        let is_empty = url.is_empty();
        let mut tab = Tab::new(id, url, String::new());
        tab.private = private;
        if private && is_empty {
            tab.title = "Tab privat".to_string();
        }
        self.tabs.push(tab);
        let index = self.tabs.len() - 1;
        self.activate(index, !is_empty);
        if is_empty {
            self.focus_address = true;
        }
        self.mark_session_dirty();
    }

    fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if self.media_tab_id == Some(self.tabs[index].id) {
            self.media_tab_id = None;
        }
        let private_before = self.private_tab_count();
        // Drop TabView menutup controller WebView2-nya. Controller
        // privat terakhir yang ditutup membuat WebView2 membersihkan
        // profil InPrivate-nya.
        self.tabs.remove(index);
        let private_after = self.private_tab_count();
        if private_session_ended(private_before, private_after) {
            self.adblock.clear_private_permissions();
            self.private_zoom_by_host.clear();
            self.log_line(
                "Tab privat terakhir ditutup; profil privat dan keputusan izin sesi privat dibersihkan."
                    .to_string(),
            );
        }
        if self.tabs.is_empty() {
            let id = self.alloc_id();
            self.tabs.push(Tab::new(id, String::new(), String::new()));
            self.active = 0;
            self.focus_address = true;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        } else if index < self.active {
            self.active -= 1;
        }
        let active = self.active;
        self.activate(active, true);
        self.mark_session_dirty();
    }

    fn navigate_tab(&mut self, index: usize, url: &str) {
        // Lapisan privasi: parameter pelacak dibuang dari navigasi
        // utama juga (kecuali situs di-whitelist adblock).
        let cleaned;
        let url = if self.config.strip_tracking_params && self.adblock.site_enabled(&host_of(url)) {
            match strip_tracking_params(url) {
                Some(clean) => {
                    cleaned = clean;
                    &cleaned
                }
                None => url,
            }
        } else {
            url
        };
        if self.tabs[index].frozen {
            self.resume_tab(index, "navigasi baru");
        }
        if !self.ensure_view(index) {
            if self.tabs[index].private {
                self.log_line("Navigasi tab privat ditunda, mesin web belum siap.".to_string());
            } else {
                self.log_line(format!("Navigasi ditunda, mesin web belum siap: {url}"));
            }
            return;
        }
        let private = self.tabs[index].private;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        let tab = &mut self.tabs[index];
        // Navigasi yang diminta pengguna sendiri (address bar,
        // bookmark, history) mematikan penjaga popup: Shopee
        // yang dibuka sendiri tidak pernah diblokir.
        tab.popup_origin = None;
        tab.url = url.to_string();
        tab.loading = true;
        let navigate_error = tab
            .view
            .as_ref()
            .and_then(|view| view.navigate(url, &tx, &ctx).err());
        if let Some(e) = navigate_error {
            self.log_line(if private {
                format!("Gagal navigasi tab privat: {e}")
            } else {
                format!("Gagal navigasi: {e}")
            });
        }
        // Zoom tersimpan per host diterapkan ke halaman tujuan.
        self.apply_zoom_for_tab(index);
        if index == self.active {
            self.address_text = url.to_string();
        }
        self.mark_session_dirty();
    }

    fn submit_address(&mut self) {
        let input = self.address_text.clone();
        let Some(url) = resolve_input(&input, self.config.search_engine) else {
            return;
        };
        if url == NEW_TAB_URL {
            let index = self.active;
            let tab = &mut self.tabs[index];
            tab.url = String::new();
            tab.title = if tab.private {
                "Tab privat".to_string()
            } else {
                "Tab baru".to_string()
            };
            tab.loading = false;
            self.address_text = String::new();
            self.focus_address = true;
            self.mark_session_dirty();
            return;
        }
        let index = self.active;
        self.navigate_tab(index, &url);
        if let Some(view) = self.tabs[index].view.as_ref() {
            view.focus();
        }
    }

    // --- Fitur harian milestone 5 ---

    /// Zoom tersimpan untuk host tab ini (privat: sesi saja).
    fn stored_zoom(&self, index: usize) -> u32 {
        let Some(tab) = self.tabs.get(index) else {
            return 100;
        };
        if tab.is_new_tab() {
            return 100;
        }
        let host = host_of(&tab.url);
        if host.is_empty() {
            return 100;
        }
        if tab.private {
            self.private_zoom_by_host.get(&host).copied().unwrap_or(100)
        } else {
            self.config
                .zoom_by_host
                .iter()
                .find(|entry| entry.host == host)
                .map(|entry| entry.percent)
                .unwrap_or(100)
        }
    }

    fn apply_zoom_for_tab(&mut self, index: usize) {
        let percent = self.stored_zoom(index);
        self.set_tab_zoom(index, percent, false);
    }

    /// Atur zoom tab; `remember` menyimpan per host (biasa:
    /// config persisten; privat: memori sesi saja).
    fn set_tab_zoom(&mut self, index: usize, percent: u32, remember: bool) {
        let percent = percent.clamp(25, 500);
        let (private, host, changed) = match self.tabs.get(index) {
            Some(tab) => (tab.private, host_of(&tab.url), tab.zoom_percent != percent),
            None => return,
        };
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.zoom_percent = percent;
            if let Some(view) = tab.view.as_ref() {
                if let Err(e) = view.set_zoom(percent) {
                    self.log_line(format!("Zoom gagal diterapkan: {e}"));
                }
            }
        }
        if remember && !host.is_empty() {
            if should_persist_zoom(private) {
                self.config.zoom_by_host.retain(|entry| entry.host != host);
                if percent != 100 {
                    self.config.zoom_by_host.push(crate::store::ZoomEntry {
                        host: host.clone(),
                        percent,
                    });
                }
                self.save_config();
            } else {
                if percent == 100 {
                    self.private_zoom_by_host.remove(&host);
                } else {
                    self.private_zoom_by_host.insert(host, percent);
                }
            }
        }
        if changed && remember {
            self.log_line(format!("Zoom halaman: {percent}%."));
        }
    }

    fn zoom_active(&mut self, action: Shortcut) {
        let index = self.active;
        if self.tabs.get(index).map(|t| t.is_new_tab()).unwrap_or(true) {
            return;
        }
        self.reveal_toolbar();
        let current = self.tabs[index].zoom_percent;
        let percent = match action {
            Shortcut::ZoomIn => zoom_in(current),
            Shortcut::ZoomOut => zoom_out(current),
            _ => 100,
        };
        self.set_tab_zoom(index, percent, true);
    }

    /// Ctrl+D / bintang: tambah bookmark, atau buka edit bila
    /// halaman sudah dibookmark. Dari tab privat hanya tindakan
    /// eksplisit ini yang menyimpan (dicatat di log tanpa URL).
    fn toggle_bookmark_active(&mut self) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        if tab.is_new_tab() || tab.url.trim().is_empty() {
            return;
        }
        let (url, title, private) = (tab.url.clone(), tab.title.clone(), tab.private);
        self.reveal_toolbar();
        if let Some(existing) = bookmark_find(&self.bookmarks, &url) {
            self.bookmark_edit = Some((url, existing.title.clone()));
            self.panel = Panel::Bookmarks;
            return;
        }
        match bookmark_add(&mut self.bookmarks, &url, &title, now_unix()) {
            BookmarkAdd::Added => {
                self.save_bookmarks();
                self.log_line(if private {
                    "Bookmark ditambah dari tab privat atas permintaan eksplisit pengguna."
                        .to_string()
                } else {
                    format!("Bookmark ditambah: {title} ({url})")
                });
            }
            BookmarkAdd::AlreadyExists => {}
        }
    }

    fn open_find(&mut self) {
        if self
            .tabs
            .get(self.active)
            .map(|t| t.is_new_tab())
            .unwrap_or(true)
        {
            return;
        }
        self.reveal_toolbar();
        self.find_open = true;
        self.focus_find = true;
        if !self.find_text.trim().is_empty() {
            self.run_find_start();
        }
    }

    fn close_find(&mut self) {
        if !self.find_open {
            return;
        }
        self.find_open = false;
        self.find_active = None;
        self.find_count = 0;
        self.find_error = None;
        if let Some(tab) = self.tabs.get(self.active) {
            if let Some(view) = tab.view.as_ref() {
                view.find_stop();
            }
        }
    }

    fn run_find_start(&mut self) {
        let term = self.find_text.clone();
        self.find_error = None;
        if let Some(tab) = self.tabs.get(self.active) {
            if let Some(view) = tab.view.as_ref() {
                let ctx = self.ctx.clone();
                view.find_start(&term, &self.tx, &ctx);
            }
        }
    }

    fn find_step(&mut self, backwards: bool) {
        if let Some(tab) = self.tabs.get(self.active) {
            if let Some(view) = tab.view.as_ref() {
                let ctx = self.ctx.clone();
                if backwards {
                    view.find_previous(&self.tx, &ctx);
                } else {
                    view.find_next(&self.tx, &ctx);
                }
            }
        }
    }

    /// Catat kunjungan ke history bila diizinkan (bukan privat,
    /// toggle mati, URL http/https). Dipakai NavigationCompleted
    /// dan perubahan rute SPA.
    fn record_history(&mut self, index: usize) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        if !should_record_history(tab.private, self.config.no_history, &tab.url) {
            return;
        }
        let (url, title) = (tab.url.clone(), tab.title.clone());
        if history_record(&mut self.history, &url, &title, now_unix()) {
            self.save_history();
        }
    }

    /// Waktu monoton milidetik untuk logika toolbar otomatis.
    fn toolbar_now_ms(&self) -> u64 {
        self.toolbar_epoch.elapsed().as_millis() as u64
    }

    /// Munculkan toolbar dengan tenggang shortcut (tidak dicatat
    /// ke log: hover/shortcut rutin bukan kejadian diagnostik).
    fn reveal_toolbar(&mut self) {
        let now = self.toolbar_now_ms();
        self.toolbar.reveal(now, SHORTCUT_GRACE_MS);
    }

    /// Ctrl+Shift+H / checkbox Pengaturan: kunci tampil <->
    /// otomatis. Dicatat di log supaya keadaan mudah didiagnosis.
    fn toggle_toolbar_lock(&mut self) {
        let now = self.toolbar_now_ms();
        let locked = self.toolbar.toggle_lock(now);
        self.log_line(if locked {
            "Toolbar dikunci tampil (Ctrl+Shift+H untuk kembali otomatis).".to_string()
        } else {
            "Toolbar kembali sembunyi otomatis (hover tepi atas untuk memunculkan).".to_string()
        });
    }

    fn handle_shortcut(&mut self, shortcut: Shortcut) {
        match shortcut {
            Shortcut::NewTab => {
                self.reveal_toolbar();
                self.new_tab(None);
            }
            Shortcut::CloseTab => {
                self.reveal_toolbar();
                let index = self.active;
                self.close_tab(index);
            }
            Shortcut::FocusAddress => {
                self.reveal_toolbar();
                self.panel = Panel::None;
                self.focus_address = true;
            }
            Shortcut::ToggleToolbarLock => self.toggle_toolbar_lock(),
            Shortcut::Reload => {
                if let Some(tab) = self.active_tab() {
                    if let Some(view) = tab.view.as_ref() {
                        view.reload();
                    }
                }
            }
            Shortcut::NextTab => {
                if !self.tabs.is_empty() {
                    self.reveal_toolbar();
                    let next = (self.active + 1) % self.tabs.len();
                    self.activate(next, true);
                }
            }
            Shortcut::PrevTab => {
                if !self.tabs.is_empty() {
                    self.reveal_toolbar();
                    let prev = (self.active + self.tabs.len() - 1) % self.tabs.len();
                    self.activate(prev, true);
                }
            }
            Shortcut::TabIndex(i) => {
                if i < self.tabs.len() {
                    self.reveal_toolbar();
                    self.activate(i, true);
                }
            }
            Shortcut::Bookmark => self.toggle_bookmark_active(),
            Shortcut::History => {
                self.reveal_toolbar();
                self.panel = if self.panel == Panel::History {
                    Panel::None
                } else {
                    Panel::History
                };
            }
            Shortcut::Downloads => {
                self.reveal_toolbar();
                self.panel = if self.panel == Panel::Downloads {
                    Panel::None
                } else {
                    Panel::Downloads
                };
            }
            Shortcut::Find => self.open_find(),
            Shortcut::ZoomIn | Shortcut::ZoomOut | Shortcut::ZoomReset => {
                self.zoom_active(shortcut)
            }
            Shortcut::PrivateTab => self.new_private_tab(),
        }
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                WebEvent::Title { id, title } => {
                    let mut history_url = None;
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        if !title.trim().is_empty() {
                            tab.title = title.clone();
                            if !tab.private {
                                history_url = Some(tab.url.clone());
                            }
                            self.mark_session_dirty();
                        }
                    }
                    // Judul susulan memperbarui entri history yang
                    // sudah tercatat; tidak membuat entri baru.
                    if let Some(url) = history_url {
                        if history_update_title(&mut self.history, &url, &title) {
                            self.save_history();
                        }
                    }
                }
                WebEvent::Source { id, url } => {
                    let is_active = self.tabs.get(self.active).map(|t| t.id) == Some(id);
                    let mut changed_index = None;
                    if let Some(index) = self.tabs.iter().position(|t| t.id == id) {
                        let tab = &mut self.tabs[index];
                        if !url.is_empty() && url != "about:blank" && tab.url != url {
                            tab.url = url.clone();
                            if tab.title.is_empty() {
                                tab.title = fallback_title(&url);
                            }
                            changed_index = Some(index);
                        }
                    }
                    if let Some(index) = changed_index {
                        // Rute SPA baru: zoom host + history
                        // (dedupe menjaga event dobel).
                        self.apply_zoom_for_tab(index);
                        self.record_history(index);
                        // SPA masuk/antar Shorts: flag
                        // auto-scroll diterapkan ke rute baru.
                        self.apply_shorts_auto_scroll(index);
                    }
                    if is_active && !ctx.memory(|m| m.has_focus(self.address_id)) {
                        self.sync_address_text();
                    }
                    self.mark_session_dirty();
                }
                WebEvent::NavStarting {
                    id,
                    url,
                    user_initiated,
                } => {
                    // Penjaga tab asal-popup (6.1): berpindah
                    // sendiri ke domain ketiga (rantai popunder
                    // ke Shopee dsb.) = tab ditutup, dihitung
                    // perisai tab pembuka, tercatat ter-dedupe.
                    // Klik pengguna di dalam tab popup mematikan
                    // penjaga; balik ke host pembuka (OAuth)
                    // selalu boleh.
                    let mut popup_block: Option<(usize, bool, String)> = None;
                    if let Some(index) = self.tabs.iter().position(|t| t.id == id) {
                        let tab = &mut self.tabs[index];
                        if let Some(origin) = tab.popup_origin.as_mut() {
                            if user_initiated {
                                origin.interacted = true;
                            } else if self.config.block_ad_popups
                                && !self.adblock.is_whitelisted(&origin.opener_host)
                                && popup_navigation_blocked(
                                    &origin.opener_host,
                                    &origin.initial_host,
                                    &url,
                                    user_initiated,
                                    origin.interacted,
                                    origin.created.elapsed().as_secs(),
                                )
                            {
                                popup_block =
                                    Some((index, tab.private, origin.opener_host.clone()));
                            }
                        }
                    }
                    if let Some((index, private, opener_host)) = popup_block {
                        self.blocked_total_session += 1;
                        if !private {
                            self.blocked_log_line(
                                &opener_host,
                                &url,
                                "popup: pindah sendiri ke domain lain",
                            );
                            self.log_line(format!(
                                "Tab popup dari {opener_host} ditutup: berpindah sendiri ke {} tanpa klik.",
                                host_of(&url)
                            ));
                        } else {
                            self.log_line(
                                "Tab popup privat ditutup: berpindah sendiri ke domain lain tanpa klik."
                                    .to_string(),
                            );
                        }
                        self.close_tab(index);
                        continue;
                    }
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        tab.loading = true;
                        tab.blocked_count = 0;
                        tab.blocked_logged = 0;
                        tab.scriptlet_names.clear();
                        tab.scriptlet_log_key.clear();
                        // Dokumen baru: keadaan media lama tidak
                        // berlaku lagi untuk mini player.
                        tab.media = None;
                        tab.media_error_logged = false;
                        if tab.audio_debounce.reset_for_navigation() {
                            tab.playing_audio = false;
                            tab.last_audio_end = Some(Instant::now());
                        }
                        if !url.is_empty() {
                            tab.url = url;
                        }
                    }
                }
                WebEvent::NavCompleted { id, success, error } => {
                    let mut url = String::new();
                    let mut blocked_summary = 0u64;
                    let mut private = false;
                    let mut index_found = None;
                    if let Some(index) = self.tabs.iter().position(|t| t.id == id) {
                        let tab = &mut self.tabs[index];
                        tab.loading = false;
                        url = tab.url.clone();
                        private = tab.private;
                        index_found = Some(index);
                        if tab.blocked_count > tab.blocked_logged {
                            blocked_summary = tab.blocked_count;
                            tab.blocked_logged = tab.blocked_count;
                        }
                    }
                    if blocked_summary > 0 && !private {
                        self.log_line(format!(
                            "Adblock: {blocked_summary} request diblokir di {}.",
                            host_of(&url)
                        ));
                    }
                    if success {
                        if let Some(index) = index_found {
                            self.record_history(index);
                            // Dokumen baru: suntik auto-scroll
                            // Shorts bila halaman Shorts.
                            self.apply_shorts_auto_scroll(index);
                        }
                    } else if private {
                        self.log_line(format!(
                            "Navigasi tab privat gagal ({})",
                            error.unwrap_or_else(|| "penyebab tidak diketahui".to_string())
                        ));
                    } else {
                        self.log_line(format!(
                            "Navigasi gagal: {url} ({})",
                            error.unwrap_or_else(|| "penyebab tidak diketahui".to_string())
                        ));
                    }
                }
                WebEvent::History {
                    id,
                    can_back,
                    can_forward,
                } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        tab.can_back = can_back;
                        tab.can_forward = can_forward;
                    }
                }
                WebEvent::NewWindow { id, url } => {
                    // Tab baru mewarisi sifat privat tab sumber.
                    // Popup yang sampai sini sudah lolos kebijakan
                    // 6.1 di lapisan web; tab ditandai asal-popup
                    // agar penjaga navigasi domain ketiga berlaku.
                    let (private, opener_host) = self
                        .tabs
                        .iter()
                        .find(|t| t.id == id)
                        .map(|t| (inherit_private(t.private), host_of(&t.url)))
                        .unwrap_or((false, String::new()));
                    if private {
                        self.log_line(
                            "Jendela baru dari tab privat dibuka sebagai tab privat.".to_string(),
                        );
                        self.new_tab_inner(Some(url.clone()), true);
                    } else {
                        self.log_line(format!("Jendela baru dibuka sebagai tab: {url}"));
                        self.new_tab(Some(url.clone()));
                    }
                    if let Some(tab) = self.tabs.last_mut() {
                        tab.popup_origin = Some(PopupOrigin {
                            opener_host,
                            initial_host: host_of(&url),
                            created: Instant::now(),
                            interacted: false,
                        });
                    }
                }
                WebEvent::PermissionDenied { id, kind, uri } => {
                    let private = self
                        .tabs
                        .iter()
                        .find(|t| t.id == id)
                        .map(|t| t.private)
                        .unwrap_or(false);
                    if private {
                        self.log_line(format!("Izin ditolak di tab privat: {kind}"));
                    } else {
                        self.log_line(format!("Izin ditolak: {kind} diminta {uri}"));
                    }
                }
                WebEvent::PermissionRequest {
                    id,
                    req_id,
                    kind_code,
                    kind,
                    host,
                    uri,
                } => {
                    let private = self
                        .tabs
                        .iter()
                        .find(|t| t.id == id)
                        .map(|t| t.private)
                        .unwrap_or(false);
                    if private {
                        self.log_line(format!(
                            "Situs di tab privat meminta izin {kind}; menunggu jawaban pengguna."
                        ));
                    } else {
                        self.log_line(format!(
                            "Situs {host} meminta izin {kind}; menunggu jawaban pengguna."
                        ));
                    }
                    self.permission_queue.push(PendingPermission {
                        tab_id: id,
                        req_id,
                        kind_code,
                        kind,
                        host,
                        uri,
                        since: Instant::now(),
                    });
                }
                WebEvent::PickerPicked {
                    id,
                    host,
                    node,
                    ancestors,
                } => {
                    let selector = build_picker_selector(&node, &ancestors);
                    let private = self
                        .tabs
                        .iter()
                        .find(|t| t.id == id)
                        .map(|t| t.private)
                        .unwrap_or(false);
                    if private {
                        // Aturan picker menyimpan host; dari tab
                        // privat tidak disimpan sama sekali.
                        self.log_line(
                            "Element picker di tab privat tidak disimpan (aturan akan mencatat host privat)."
                                .to_string(),
                        );
                        if let Some(tab) = self.tabs.iter().find(|t| t.id == id) {
                            if let Some(view) = tab.view.as_ref() {
                                view.picker_cleanup(true);
                            }
                        }
                    } else {
                        self.log_line(format!(
                            "Element picker memilih {host}##{selector} (pratinjau tersembunyi)."
                        ));
                        self.picker_pending = Some((id, host, selector));
                    }
                }
                WebEvent::PickerCancelled { .. } => {
                    self.log_line("Element picker dibatalkan (Esc).".to_string());
                    self.picker_pending = None;
                }
                WebEvent::DownloadPrompt {
                    req_id,
                    download_id,
                    file_name,
                    source_url,
                    total_bytes,
                    private,
                    ..
                } => {
                    let categories = self.effective_download_categories();
                    let category_index = category_index_for(&categories, &file_name).unwrap_or(0);
                    let folder_text = categories
                        .get(category_index)
                        .map(|c| self.category_folder(c).display().to_string())
                        .unwrap_or_default();
                    self.download_queue.push(PendingDownloadDialog {
                        req_id,
                        download_id,
                        file_name,
                        source_url,
                        total_bytes,
                        private,
                        category_index,
                        folder_text,
                        folder_custom: false,
                        error: None,
                    });
                    if !self.config.download_ask_before && self.download_queue.len() == 1 {
                        // Toggle tanya mati: langsung unduh ke
                        // folder kategori + notifikasi mulai.
                        // Dialog antrean tetap dipakai sebagai
                        // jalur keputusan tunggal. Bila dialog
                        // lama masih menunggu, antrean FIFO
                        // dihormati, tidak dilompati.
                        self.answer_download_dialog("start");
                    } else if private {
                        self.log_line(
                            "Dialog unduhan privat menunggu jawaban pengguna.".to_string(),
                        );
                    }
                }
                WebEvent::DownloadStarted {
                    download_id,
                    file_name,
                    source_url,
                    target_path,
                    total_bytes,
                    private,
                    category,
                    queued,
                    ..
                } => {
                    self.downloads.insert(
                        0,
                        DownloadRecord {
                            id: download_id,
                            file_name: file_name.clone(),
                            source_url: if private {
                                String::new()
                            } else {
                                source_url.clone()
                            },
                            target_path: target_path.clone(),
                            total_bytes,
                            received_bytes: 0,
                            status: if queued {
                                DownloadStatus::Queued
                            } else {
                                DownloadStatus::Running
                            },
                            started_unix: now_unix(),
                            private,
                            interrupt_reason: String::new(),
                            category: category.clone(),
                        },
                    );
                    self.download_speeds
                        .insert(download_id, (0, Instant::now(), None));
                    self.save_downloads();
                    let folder = std::path::Path::new(&target_path)
                        .parent()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    self.push_download_notification(
                        download_id,
                        if queued {
                            "Unduhan antre (dijeda)".to_string()
                        } else {
                            "Unduhan dimulai".to_string()
                        },
                        format!("{file_name} — {category} — {folder}"),
                        target_path.clone(),
                        false,
                        6,
                    );
                    if private {
                        self.log_line(
                            "Unduhan privat dimulai (nama/alamat tidak dicatat; berkas tersimpan di folder kategorinya)."
                                .to_string(),
                        );
                    } else if queued {
                        self.log_line(format!(
                            "Unduhan antre (dijeda, menunggu Mulai): {file_name} -> {target_path}"
                        ));
                    } else {
                        self.log_line(format!("Unduhan dimulai: {source_url} -> {target_path}"));
                    }
                }
                WebEvent::DownloadProgress {
                    download_id,
                    received_bytes,
                    total_bytes,
                    status,
                    interrupt_reason,
                } => {
                    // Kecepatan dari selisih byte antar progres.
                    if let Some((last_bytes, last_at, speed)) =
                        self.download_speeds.get_mut(&download_id)
                    {
                        let elapsed = last_at.elapsed().as_secs_f64();
                        if let Some(bps) = download_speed_bps(*last_bytes, received_bytes, elapsed)
                        {
                            *speed = Some(bps);
                            *last_bytes = received_bytes;
                            *last_at = Instant::now();
                        }
                    }
                    let mut finished: Option<(String, String, String, bool)> = None;
                    if let Some(record) = self.downloads.iter_mut().find(|d| d.id == download_id) {
                        let was_active = record.status.is_active();
                        record.received_bytes = received_bytes;
                        if total_bytes.is_some() {
                            record.total_bytes = total_bytes;
                        }
                        record.status = status;
                        if !interrupt_reason.is_empty() {
                            record.interrupt_reason = interrupt_reason.clone();
                        }
                        if was_active && !status.is_active() {
                            finished = Some((
                                record.file_name.clone(),
                                record.target_path.clone(),
                                record.category.clone(),
                                record.private,
                            ));
                        }
                    }
                    if let Some((file_name, target_path, category, private)) = finished {
                        self.download_speeds.remove(&download_id);
                        self.save_downloads();
                        // Notifikasi sesi boleh menyebut nama
                        // (termasuk privat); log tetap tersamar.
                        let (title, secs) = match status {
                            DownloadStatus::Completed => ("Unduhan selesai", 10),
                            DownloadStatus::Canceled => ("Unduhan dibatalkan", 6),
                            _ => ("Unduhan terputus", 12),
                        };
                        let mut body = format!("{file_name} — {category}");
                        if status != DownloadStatus::Completed && !interrupt_reason.is_empty() {
                            body.push_str(&format!(" — {interrupt_reason}"));
                        }
                        self.push_download_notification(
                            download_id,
                            title.to_string(),
                            body,
                            target_path.clone(),
                            true,
                            secs,
                        );
                        if private {
                            self.log_line(format!(
                                "Unduhan privat {} (nama/alamat tidak dicatat).",
                                status.label()
                            ));
                        } else if status == DownloadStatus::Interrupted
                            && !interrupt_reason.is_empty()
                        {
                            self.log_line(format!(
                                "Unduhan terputus: {target_path} ({interrupt_reason})"
                            ));
                        } else {
                            self.log_line(format!("Unduhan {}: {target_path}", status.label()));
                        }
                    }
                }
                WebEvent::DownloadError {
                    message, private, ..
                } => {
                    self.push_download_notification(
                        0,
                        "Unduhan gagal".to_string(),
                        if private {
                            "Unduhan privat gagal dimulai.".to_string()
                        } else {
                            message.clone()
                        },
                        String::new(),
                        true,
                        12,
                    );
                    if private {
                        self.log_line(format!("Unduhan privat gagal: {message}"));
                    } else {
                        self.log_line(message);
                    }
                }
                WebEvent::FindResult {
                    id,
                    active,
                    count,
                    error,
                } => {
                    let is_active_tab = self.tabs.get(self.active).map(|t| t.id) == Some(id);
                    if is_active_tab && self.find_open {
                        self.find_active = active;
                        self.find_count = count;
                        if let Some(error) = error {
                            self.find_error = Some(error.clone());
                            self.log_line(format!("Find di halaman: {error}"));
                        } else {
                            self.find_error = None;
                        }
                    }
                }
                WebEvent::ZoomChanged { id, percent } => {
                    if let Some(index) = self.tabs.iter().position(|t| t.id == id) {
                        if self.tabs[index].zoom_percent != percent
                            && !self.tabs[index].is_new_tab()
                        {
                            // Ctrl+roda di halaman: simpan per host
                            // sama seperti shortcut zoom.
                            self.set_tab_zoom(index, percent, true);
                        }
                    }
                }
                WebEvent::Favicon { id, png } => {
                    if let Ok(img) = image::load_from_memory(&png) {
                        let img = img
                            .resize(32, 32, image::imageops::FilterType::Triangle)
                            .to_rgba8();
                        let size = [img.width() as usize, img.height() as usize];
                        let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
                        let texture = ctx.load_texture(
                            format!("favicon-{id}"),
                            color,
                            egui::TextureOptions::LINEAR,
                        );
                        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                            tab.favicon = Some(texture);
                        }
                    }
                }
                WebEvent::ProcessFailed { id, kind } => {
                    let (url, private) = self
                        .tabs
                        .iter()
                        .find(|t| t.id == id)
                        .map(|t| (t.url.clone(), t.private))
                        .unwrap_or_default();
                    if private {
                        self.log_line(format!("Proses halaman tab privat gagal ({kind})."));
                    } else {
                        self.log_line(format!("Proses halaman gagal ({kind}): {url}"));
                    }
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        tab.loading = false;
                    }
                }
                WebEvent::Shortcut(shortcut) => self.handle_shortcut(shortcut),
                WebEvent::Blocked {
                    id,
                    source_host,
                    url,
                    kind,
                } => {
                    let mut private = false;
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        tab.blocked_count += 1;
                        private = tab.private;
                    }
                    self.blocked_total_session += 1;
                    // Log diblokir memuat URL: tab privat hanya
                    // dihitung, tidak dicatat barisnya.
                    if !private {
                        self.blocked_log_line(&source_host, &url, &kind);
                    }
                }
                WebEvent::Scriptlets { id, host, names } => {
                    let mut private = false;
                    let mut log_key_changed = false;
                    let key = format!("{host}\u{1}{}", names.join(","));
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        tab.scriptlet_names = names.clone();
                        private = tab.private;
                        log_key_changed = tab.scriptlet_log_key != key;
                        tab.scriptlet_log_key = key;
                    }
                    if !log_key_changed || private {
                        // Event berulang (prepare + jaminan
                        // sesudah navigasi/SPA) dengan isi sama:
                        // perisai sudah benar, log jangan spam.
                    } else if !names.is_empty() {
                        self.log_line(format!(
                            "Scriptlet adblock di {host}: {} diterapkan ({}).",
                            names.len(),
                            names.join(", ")
                        ));
                    } else if host == "youtube.com" || host.ends_with(".youtube.com") {
                        // YouTube cocok=0 = gejala dinding
                        // anti-adblock; sebut alasan yang bisa
                        // diperiksa: mesin belum siap, sumber
                        // scriptlet mati/gagal, pembaruan
                        // berjalan, atau mesin+sumber aktif
                        // tetapi tidak ada aturan cocok untuk
                        // URL/host ini.
                        let reason = scriptlet_empty_reason(
                            self.adblock.has_engine(),
                            self.adblock.scriptlet_count(),
                            self.filter_busy,
                            self.adblock.site_enabled(&host),
                        );
                        self.log_line(format!(
                            "Scriptlet adblock di {host}: tidak ada yang cocok — {reason}."
                        ));
                    }
                }
                WebEvent::AudioChanged { id, playing } => {
                    if let Some(index) = self.tabs.iter().position(|t| t.id == id) {
                        self.set_tab_audio(index, playing);
                    }
                }
                WebEvent::SuspendResult { id, success, error } => {
                    let mut message = None;
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        tab.suspend_pending = false;
                        let title = log_tab_label(tab.private, &tab.title);
                        if success {
                            message = Some(format!("Tab \"{title}\" beku (TrySuspend berhasil)."));
                        } else {
                            tab.frozen = false;
                            tab.freeze_reason = None;
                            message = Some(format!(
                                "Tab \"{title}\" gagal dibekukan: {}. Dicoba lagi paling cepat 30 detik lagi bila keadaan masih menuntut.",
                                error.unwrap_or_else(|| "penyebab tidak diketahui".to_string())
                            ));
                        }
                    }
                    if let Some(message) = message {
                        self.freeze_log_line(message);
                    }
                }
                WebEvent::MediaInfo { id, raw } => {
                    match raw.and_then(|text| parse_media_info(&text)) {
                        Ok(info) => {
                            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                                tab.media = Some(info);
                                tab.media_error_logged = false;
                            }
                        }
                        Err(e) => {
                            let mut message = None;
                            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                                if !tab.media_error_logged {
                                    tab.media_error_logged = true;
                                    message = Some(format!(
                                        "Polling mini player gagal untuk tab \"{}\": {e}",
                                        log_tab_label(tab.private, &tab.title)
                                    ));
                                }
                            }
                            if let Some(message) = message {
                                self.freeze_log_line(message);
                            }
                        }
                    }
                }
                WebEvent::MediaControl { id, action, raw } => {
                    let title = self
                        .tabs
                        .iter()
                        .find(|t| t.id == id)
                        .map(|t| log_tab_label(t.private, &t.title))
                        .unwrap_or_default();
                    match raw.and_then(|text| parse_media_control_result(&text)) {
                        Ok(result) if result.ok => {
                            self.freeze_log_line(format!(
                                "Aksi media {} berhasil di \"{title}\": {}.",
                                action.label(),
                                result.detail
                            ));
                        }
                        Ok(result) => {
                            self.freeze_log_line(format!(
                                "Aksi media {} tidak berhasil di \"{title}\": {}.",
                                action.label(),
                                result.detail
                            ));
                        }
                        Err(e) => {
                            self.freeze_log_line(format!(
                                "Aksi media {} gagal di \"{title}\": {e}",
                                action.label()
                            ));
                        }
                    }
                    self.last_media_poll = Instant::now() - Duration::from_secs(3);
                }
                WebEvent::ShortsInjectResult { id, error } => {
                    let mut failure: Option<bool> = None;
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        match &error {
                            Some(_) if !tab.shorts_error_logged => {
                                tab.shorts_error_logged = true;
                                failure = Some(tab.private);
                            }
                            None => tab.shorts_error_logged = false,
                            _ => {}
                        }
                    }
                    if let (Some(private), Some(error)) = (failure, error) {
                        // Tanpa URL/judul, apalagi tab privat.
                        self.log_line(if private {
                            format!("Auto-scroll Shorts di tab privat: {error}")
                        } else {
                            format!("Auto-scroll Shorts: {error}")
                        });
                    }
                }
                WebEvent::SiteDataCleared {
                    id,
                    host,
                    deleted,
                    error,
                } => {
                    let private = self
                        .tabs
                        .iter()
                        .find(|t| t.id == id)
                        .map(|t| t.private)
                        .unwrap_or(false);
                    // Tab privat: tombol nonaktif, tapi bila
                    // event datang juga host tidak dicatat.
                    match error {
                        None => self.log_line(if private {
                            format!("Data situs tab privat dihapus ({deleted} cookie).")
                        } else {
                            format!(
                                "Data situs {host} dihapus ({deleted} cookie + storage lokal); halaman dimuat ulang."
                            )
                        }),
                        Some(e) => self.log_line(if private {
                            format!("Hapus data situs tab privat gagal: {e}")
                        } else {
                            format!("Hapus data situs {host} gagal: {e}")
                        }),
                    }
                    if let Some(tab) = self.tabs.iter().find(|t| t.id == id) {
                        if let Some(view) = tab.view.as_ref() {
                            view.reload();
                        }
                    }
                }
                WebEvent::Log(message) => self.log_line(message),
            }
        }
    }

    /// Jawab permintaan izin terdepan. `remember` menyimpan
    /// keputusan "selalu" per host; tanpa itu hanya sekali ini.
    fn resolve_permission(&mut self, allow: bool, remember: bool) {
        if self.permission_queue.is_empty() {
            return;
        }
        let pending = self.permission_queue.remove(0);
        let answered = self
            .engine
            .as_ref()
            .map(|engine| engine.resolve_permission(pending.req_id, allow))
            .unwrap_or(false);
        let private = self
            .tabs
            .iter()
            .find(|t| t.id == pending.tab_id)
            .map(|t| t.private)
            .unwrap_or(false);
        if remember && should_persist_permission(private) {
            self.config
                .site_permissions
                .retain(|p| !(p.kind == pending.kind_code && host_matches(&pending.host, &p.host)));
            self.config.site_permissions.push(SitePermission {
                host: pending.host.clone(),
                kind: pending.kind_code,
                allow,
            });
            self.adblock.set_site_permissions(
                self.config
                    .site_permissions
                    .iter()
                    .map(|p| (p.host.clone(), p.kind, p.allow))
                    .collect(),
            );
            self.save_config();
        } else if remember && private {
            // "Selalu" di tab privat hanya berlaku sesi privat.
            self.adblock
                .set_private_permission(&pending.host, pending.kind_code, allow);
        }
        self.log_line(format!(
            "Izin {} untuk {}: {}{}.{}",
            pending.kind,
            if private {
                "situs di tab privat".to_string()
            } else {
                pending.host.clone()
            },
            if allow { "diizinkan" } else { "ditolak" },
            if remember && private {
                " (selalu, sesi privat saja)"
            } else if remember {
                " (selalu, tersimpan)"
            } else {
                " (sekali ini)"
            },
            if answered {
                ""
            } else {
                " Catatan: permintaan sudah tidak menunggu (halaman mungkin berpindah)."
            }
        ));
    }

    /// Panel izin yang diabaikan >60 detik ditolak otomatis supaya
    /// halaman tidak menggantung.
    fn expire_permissions(&mut self) {
        while self
            .permission_queue
            .first()
            .map(|p| p.since.elapsed() >= Duration::from_secs(60))
            .unwrap_or(false)
        {
            let pending = self.permission_queue.remove(0);
            if let Some(engine) = self.engine.as_ref() {
                engine.resolve_permission(pending.req_id, false);
            }
            let private = self
                .tabs
                .iter()
                .find(|t| t.id == pending.tab_id)
                .map(|t| t.private)
                .unwrap_or(false);
            self.log_line(format!(
                "Izin {} untuk {} ditolak otomatis: panel tidak dijawab dalam 60 detik.",
                pending.kind,
                if private {
                    "situs di tab privat".to_string()
                } else {
                    pending.host.clone()
                }
            ));
        }
    }

    fn init_engine_if_needed(&mut self, ctx: &egui::Context) {
        if matches!(self.runtime, RuntimeState::Unknown) {
            match Engine::runtime_version() {
                Ok(version) => {
                    self.log_line(format!("Mesin web siap, versi runtime {version}."));
                    self.runtime = RuntimeState::Ready;
                }
                Err(reason) => {
                    self.log_line(format!("Mesin web tidak tersedia: {reason}"));
                    self.runtime = RuntimeState::Missing(reason);
                }
            }
        }
        if self.engine.is_none()
            && matches!(self.runtime, RuntimeState::Ready)
            && self.hwnd.is_some()
        {
            let hwnd = self.hwnd.unwrap();
            match Engine::new(
                hwnd,
                self.store.profile_dir(),
                self.tx.clone(),
                ctx.clone(),
                self.adblock.clone(),
            ) {
                Ok(engine) => {
                    self.engine = Some(engine);
                    self.log_line("Mesin web terinisialisasi.".to_string());
                    if let Some(engine) = self.engine.as_ref() {
                        match engine.set_tracking_prevention(self.config.tracking_prevention_strict)
                        {
                            Ok(()) => self.log_line(format!(
                                "Tracking prevention: {}.",
                                if self.config.tracking_prevention_strict {
                                    "ketat"
                                } else {
                                    "seimbang (bawaan)"
                                }
                            )),
                            Err(e) => {
                                self.log_line(format!("Tracking prevention gagal diterapkan: {e}"))
                            }
                        }
                    }
                    // Muat tab aktif hasil restore sekarang; tab lain malas.
                    let active = self.active;
                    if !self.tabs[active].is_new_tab()
                        && self.tabs[active].view.is_none()
                        && self.ensure_view(active)
                    {
                        let url = self.tabs[active].url.clone();
                        self.navigate_tab(active, &url);
                    }
                }
                Err(e) => {
                    self.log_line(format!("Gagal menginisialisasi mesin web: {e}"));
                    self.runtime = RuntimeState::Failed(e);
                }
            }
        }
    }

    fn egui_shortcuts(&mut self, ctx: &egui::Context) {
        let address_focused = ctx.memory(|m| m.has_focus(self.address_id));
        let shortcut = ctx.input(|i| {
            let ctrl = i.modifiers.ctrl;
            let shift = i.modifiers.shift;
            if ctrl && shift && i.key_pressed(egui::Key::H) {
                Some(Shortcut::ToggleToolbarLock)
            } else if ctrl && shift && i.key_pressed(egui::Key::N) {
                Some(Shortcut::PrivateTab)
            } else if ctrl && i.key_pressed(egui::Key::D) {
                Some(Shortcut::Bookmark)
            } else if ctrl && i.key_pressed(egui::Key::H) {
                Some(Shortcut::History)
            } else if ctrl && i.key_pressed(egui::Key::J) {
                Some(Shortcut::Downloads)
            } else if ctrl && i.key_pressed(egui::Key::F) {
                Some(Shortcut::Find)
            } else if ctrl && (i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)) {
                Some(Shortcut::ZoomIn)
            } else if ctrl && i.key_pressed(egui::Key::Minus) {
                Some(Shortcut::ZoomOut)
            } else if ctrl && i.key_pressed(egui::Key::Num0) {
                Some(Shortcut::ZoomReset)
            } else if ctrl && i.key_pressed(egui::Key::T) {
                Some(Shortcut::NewTab)
            } else if ctrl && i.key_pressed(egui::Key::W) {
                Some(Shortcut::CloseTab)
            } else if ctrl && i.key_pressed(egui::Key::L) {
                Some(Shortcut::FocusAddress)
            } else if (ctrl && i.key_pressed(egui::Key::R)) || i.key_pressed(egui::Key::F5) {
                // Saat mengetik di address bar, R biasa bukan shortcut;
                // Ctrl+R dan F5 tetap reload.
                Some(Shortcut::Reload)
            } else if ctrl && shift && i.key_pressed(egui::Key::Tab) {
                Some(Shortcut::PrevTab)
            } else if ctrl && i.key_pressed(egui::Key::Tab) {
                Some(Shortcut::NextTab)
            } else if ctrl {
                [
                    egui::Key::Num1,
                    egui::Key::Num2,
                    egui::Key::Num3,
                    egui::Key::Num4,
                    egui::Key::Num5,
                    egui::Key::Num6,
                    egui::Key::Num7,
                    egui::Key::Num8,
                    egui::Key::Num9,
                ]
                .iter()
                .position(|k| i.key_pressed(*k))
                .map(Shortcut::TabIndex)
            } else {
                None
            }
        });
        if let Some(shortcut) = shortcut {
            // Ctrl+W/T/L saat mengetik tetap berlaku seperti browser lain.
            let _ = address_focused;
            self.handle_shortcut(shortcut);
        }
    }

    fn tab_strip(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // Aksen snowflake kecil di kiri.
            let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
            theme::snowflake(ui.painter(), rect.center(), 7.0, theme::ACCENT);

            // Mini player mengambil ruang kanan tab strip hanya
            // saat ada tab musik.
            let mini_visible = self.media_tab_id.is_some()
                && self
                    .tabs
                    .iter()
                    .any(|t| Some(t.id) == self.media_tab_id && t.media.is_some());
            // Jendela sempit: label kanan dipadatkan supaya
            // tab + mini player + tombol tidak tumpuk/potong.
            // Sangat sempit (<900) judul mini player disembunyikan
            // (kontrol tetap) supaya strip tab masih dapat ruang.
            let available = ui.available_width() + 18.0 + TAB_GAP;
            let compact_toolbar = available < 1150.0;
            let mini_title_width = if !mini_visible || available < 900.0 {
                0.0
            } else if compact_toolbar {
                86.0
            } else {
                196.0
            };
            let mini_width = if mini_visible {
                14.0 + TAB_GAP
                    + if mini_title_width > 0.0 {
                        mini_title_width + TAB_GAP
                    } else {
                        0.0
                    }
                    + 24.0 + TAB_GAP + 24.0 + TAB_GAP + 24.0
            } else {
                0.0
            };
            // Ruang kanan diukur dari label nyata (5.1.2):
            // tebakan tetap lama membuang ±100px ruang judul
            // tab. Label harus sama dengan tombol di bawah.
            let active_downloads = self
                .downloads
                .iter()
                .filter(|d| d.status.is_active())
                .count();
            let downloads_label = if active_downloads > 0 {
                format!("Unduhan ({active_downloads})")
            } else {
                "Unduhan".to_string()
            };
            // Tombol cepat Shorts disembunyikan di jendela
            // sangat sempit (<900) supaya strip tidak overflow;
            // toggle tetap ada di Pengaturan > Umum.
            let show_shorts_button = available >= 900.0;
            let mut right_labels: Vec<&str> = vec![
                if compact_toolbar { "Atur" } else { "Pengaturan" },
                "Log",
                if self.toolbar.locked() {
                    if compact_toolbar { "Terkunci" } else { "Toolbar terkunci" }
                } else if compact_toolbar {
                    "Auto"
                } else {
                    "Auto-sembunyi"
                },
                &downloads_label,
                "Riwayat",
                "Bookmark",
                if compact_toolbar { "Privat" } else { "Tab privat" },
            ];
            if show_shorts_button {
                right_labels.push("Shorts");
            }
            let right_elements = right_labels.len() + usize::from(mini_visible);
            let reserved = right_labels
                .iter()
                .map(|label| toolbar_label_width(ui, label))
                .sum::<f32>()
                + mini_width
                + TAB_GAP * (right_elements - 1) as f32
                + TAB_GAP;
            let (tab_area, tab_width, overflow) =
                tab_strip_plan(available, reserved, self.tabs.len());
            if overflow && !self.tab_strip_overflow {
                // Baru overflow (tab bertambah/jendela menyempit):
                // pastikan tab aktif tidak tertinggal di luar.
                self.tab_scroll_to_active = true;
            }
            self.tab_strip_overflow = overflow;
            let mut activate: Option<usize> = None;
            let mut close: Option<usize> = None;
            let mut pin_toggle: Option<usize> = None;
            let mut media_jump: Option<usize> = None;
            let mut media_action: Option<MediaAction> = None;
            // Roda mouse di atas strip menggeser horizontal
            // (ScrollArea satu arah mengonversi delta vertikal).
            let mut scroll_area = egui::ScrollArea::horizontal()
                .id_salt("tab-strip")
                .max_width(tab_area);
            let mut scroll_target = None;
            if self.tab_scroll_to_active {
                let target = tab_scroll_offset(
                    self.active,
                    tab_width,
                    tab_area,
                    self.tab_scroll_offset,
                    self.tabs.len(),
                );
                scroll_area = scroll_area.horizontal_scroll_offset(target);
                scroll_target = Some(target);
            }
            let scroll_output = scroll_area.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (index, tab) in self.tabs.iter().enumerate() {
                            let is_active = index == self.active;
                            // Tab sempit (lantai 92): label "Privat"
                            // dan pin disembunyikan (gembok/tooltip
                            // tetap) supaya isi tidak meluber dari
                            // lebar seragam (5.1.2).
                            let show_private_label = tab.private && tab_width >= 150.0;
                            let show_pin = tab.pinned_no_freeze && tab_width >= 130.0;
                            // Tab privat: isian indigo lebih gelap
                            // + gembok + label Privat, tetap
                            // Yukino Glass.
                            let fill = if tab.private && is_active {
                                egui::Color32::from_rgba_unmultiplied(88, 101, 242, 70)
                            } else if tab.private {
                                egui::Color32::from_rgba_unmultiplied(88, 101, 242, 30)
                            } else if is_active {
                                egui::Color32::from_rgba_unmultiplied(127, 212, 255, 55)
                            } else {
                                egui::Color32::from_rgba_unmultiplied(127, 212, 255, 16)
                            };
                            let frame = egui::Frame::new()
                                .fill(fill)
                                .stroke(egui::Stroke::new(
                                    1.0,
                                    if is_active {
                                        theme::ACCENT
                                    } else {
                                        egui::Color32::from_rgba_unmultiplied(127, 212, 255, 45)
                                    },
                                ))
                                .corner_radius(egui::CornerRadius::same(10))
                                .inner_margin(egui::Margin::symmetric(7, 4));
                            frame.show(ui, |ui| {
                                ui.set_width(tab_width - 14.0);
                                ui.set_max_width(tab_width - 14.0);
                                ui.horizontal(|ui| {
                                    if tab.loading {
                                        ui.add_sized([15.0, 15.0], egui::Spinner::new().size(13.0));
                                    } else if let Some(favicon) = &tab.favicon {
                                        ui.add(
                                            egui::Image::new(favicon)
                                                .fit_to_exact_size(egui::vec2(15.0, 15.0)),
                                        );
                                    } else {
                                        let initial = tab
                                            .title
                                            .chars()
                                            .next()
                                            .unwrap_or('Y')
                                            .to_uppercase()
                                            .to_string();
                                        ui.add_sized(
                                            [15.0, 15.0],
                                            egui::Label::new(
                                                egui::RichText::new(initial)
                                                    .color(theme::ACCENT)
                                                    .strong(),
                                            )
                                            .halign(egui::Align::Center),
                                        );
                                    }
                                    // Indikator Mode Beku: salju =
                                    // beku, segitiga = audio jalan,
                                    // belah ketupat = jangan bekukan.
                                    if tab.frozen {
                                        let (rect, _) = ui.allocate_exact_size(
                                            egui::vec2(14.0, 14.0),
                                            egui::Sense::hover(),
                                        );
                                        theme::snowflake(
                                            ui.painter(),
                                            rect.center(),
                                            6.0,
                                            theme::ACCENT,
                                        );
                                    } else if tab.playing_audio {
                                        let (rect, _) = ui.allocate_exact_size(
                                            egui::vec2(12.0, 14.0),
                                            egui::Sense::hover(),
                                        );
                                        draw_play(ui.painter(), rect, theme::ACCENT);
                                    }
                                    if show_pin {
                                        let (rect, _) = ui.allocate_exact_size(
                                            egui::vec2(10.0, 14.0),
                                            egui::Sense::hover(),
                                        );
                                        draw_pin(ui.painter(), rect, theme::ACCENT);
                                    }
                                    if tab.private {
                                        let (rect, _) = ui.allocate_exact_size(
                                            egui::vec2(13.0, 14.0),
                                            egui::Sense::hover(),
                                        );
                                        draw_lock(ui.painter(), rect, theme::ACCENT);
                                        if show_private_label {
                                        left_label(
                                            ui,
                                            [34.0, 15.0],
                                            egui::Label::new(
                                                egui::RichText::new("Privat")
                                                    .small()
                                                    .strong()
                                                    .color(theme::ACCENT),
                                            )
                                            .halign(egui::Align::Min),
                                        );
                                        }
                                    }
                                    let title = if tab.title.is_empty() {
                                        "Tab baru".to_string()
                                    } else {
                                        tab.title.clone()
                                    };
                                    // Lebar judul = sisa persis
                                    // tab seragam; indikator
                                    // tambahan mengurangi judul,
                                    // bukan melebarkan tab.
                                    let mut extras = 0.0;
                                    let mut elements = 3usize; // favicon, judul, tutup
                                    if tab.frozen {
                                        extras += 14.0;
                                        elements += 1;
                                    } else if tab.playing_audio {
                                        extras += 12.0;
                                        elements += 1;
                                    }
                                    if show_pin {
                                        extras += 10.0;
                                        elements += 1;
                                    }
                                    if tab.private {
                                        extras += 13.0;
                                        elements += 1;
                                        if show_private_label {
                                            extras += 34.0;
                                            elements += 1;
                                        }
                                    }
                                    let label = left_label(
                                        ui,
                                        [tab_title_width(tab_width, extras, elements), 18.0],
                                        egui::Label::new(egui::RichText::new(&title).color(
                                            if is_active {
                                                theme::TEXT
                                            } else {
                                                theme::TEXT_DIM
                                            },
                                        ))
                                        .truncate()
                                        .halign(egui::Align::Min)
                                        .sense(egui::Sense::click()),
                                    );
                                    if label.clicked() {
                                        activate = Some(index);
                                    }
                                    let pinned = tab.pinned_no_freeze;
                                    let status = if tab.frozen {
                                        format!(
                                            "Beku ({}) — klik untuk membangunkan. Klik kanan: tanda jangan bekukan.",
                                            tab.freeze_reason
                                                .map(|r| r.label())
                                                .unwrap_or("Mode Beku")
                                        )
                                    } else if tab.playing_audio {
                                        "Memutar audio — tidak dibekukan. Klik kanan: tanda jangan bekukan."
                                            .to_string()
                                    } else if pinned {
                                        "Ditandai jangan bekukan. Klik kanan untuk melepas tanda."
                                            .to_string()
                                    } else {
                                        "Klik kanan: tanda jangan bekukan.".to_string()
                                    };
                                    label
                                        .clone()
                                        .on_hover_text(format!("{title}\n{status}"));
                                    label.context_menu(|ui| {
                                        let mut value = pinned;
                                        if ui
                                            .checkbox(&mut value, "Jangan bekukan tab ini")
                                            .changed()
                                        {
                                            pin_toggle = Some(index);
                                            ui.close();
                                        }
                                    });
                                    if icon_button(ui, 16.0, true, "Tutup tab (Ctrl+W)", draw_x) {
                                        close = Some(index);
                                    }
                                });
                            });
                        }
                    });
                });
            self.tab_scroll_offset = scroll_target
                .unwrap_or_else(|| scroll_output.state.clamped_offset().x);
            self.tab_scroll_to_active = false;
            // Tombol + di luar area scroll: selalu terlihat
            // walau strip overflow (5.1.2).
            if icon_button(ui, 24.0, true, "Tab baru (Ctrl+T)", draw_plus) {
                self.new_tab(None);
            }
            if overflow {
                // Daftar semua tab: tab tersembunyi di luar
                // strip tetap terjangkau (klik pindah, × tutup;
                // menu tetap terbuka saat menutup tab).
                let list_button = icon_button_response(
                    ui,
                    24.0,
                    true,
                    "Daftar semua tab",
                    draw_chevron_down,
                );
                egui::Popup::menu(&list_button)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| {
                        ui.set_width(340.0);
                        egui::ScrollArea::vertical()
                            .id_salt("tab-list")
                            .max_height(420.0)
                            .show(ui, |ui| {
                                for (index, tab) in self.tabs.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        let (rect, _) = ui.allocate_exact_size(
                                            egui::vec2(14.0, 14.0),
                                            egui::Sense::hover(),
                                        );
                                        if tab.private {
                                            draw_lock(ui.painter(), rect, theme::ACCENT);
                                        } else if tab.frozen {
                                            theme::snowflake(
                                                ui.painter(),
                                                rect.center(),
                                                6.0,
                                                theme::ACCENT,
                                            );
                                        } else if tab.playing_audio {
                                            draw_play(ui.painter(), rect, theme::ACCENT);
                                        }
                                        let title = if tab.title.is_empty() {
                                            "Tab baru".to_string()
                                        } else {
                                            tab.title.clone()
                                        };
                                        let label = left_label(
                                            ui,
                                            [262.0, 20.0],
                                            egui::Label::new(
                                                egui::RichText::new(&title).color(
                                                    if index == self.active {
                                                        theme::ACCENT
                                                    } else {
                                                        theme::TEXT
                                                    },
                                                ),
                                            )
                                            .truncate()
                                            .sense(egui::Sense::click()),
                                        );
                                        if label.clicked() {
                                            activate = Some(index);
                                            ui.close();
                                        }
                                        label.on_hover_text(&title);
                                        if icon_button(
                                            ui,
                                            16.0,
                                            true,
                                            "Tutup tab",
                                            draw_x,
                                        ) {
                                            close = Some(index);
                                        }
                                    });
                                }
                            });
                    });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .selectable_label(
                        self.panel == Panel::Settings,
                        if compact_toolbar { "Atur" } else { "Pengaturan" },
                    )
                    .clicked()
                {
                    self.panel = if self.panel == Panel::Settings {
                        Panel::None
                    } else {
                        Panel::Settings
                    };
                }
                if ui.selectable_label(self.config.log_open, "Log").clicked() {
                    self.config.log_open = !self.config.log_open;
                    self.save_config();
                }
                // Toggle cepat toolbar sembunyi otomatis (4.1):
                // menyala = toolbar hilang saat browsing, hover
                // tepi atas memunculkan; Ctrl+Shift+H mengunci
                // tampil tanpa mematikan toggle ini.
                let auto_hide = ui.selectable_label(
                    self.config.toolbar_auto_hide,
                    if self.toolbar.locked() {
                        if compact_toolbar {
                            "Terkunci"
                        } else {
                            "Toolbar terkunci"
                        }
                    } else if compact_toolbar {
                        "Auto"
                    } else {
                        "Auto-sembunyi"
                    },
                );
                if auto_hide.clicked() {
                    self.config.toolbar_auto_hide = !self.config.toolbar_auto_hide;
                    self.save_config();
                    self.log_line(if self.config.toolbar_auto_hide {
                        "Toolbar sembunyi otomatis dinyalakan (hover tepi atas untuk memunculkan, Ctrl+Shift+H mengunci tampil)."
                            .to_string()
                    } else {
                        "Toolbar sembunyi otomatis dimatikan; toolbar selalu tampil.".to_string()
                    });
                }
                auto_hide.on_hover_text(
                    "Sembunyikan toolbar otomatis saat browsing; hover tepi atas jendela untuk memunculkan. Ctrl+Shift+H: kunci tampil/otomatis.",
                );
                // Fitur harian (milestone 5): panel bookmark,
                // riwayat, unduhan, dan tab privat baru.
                if ui
                    .selectable_label(self.panel == Panel::Downloads, &downloads_label)
                    .on_hover_text("Panel unduhan (Ctrl+J)")
                    .clicked()
                {
                    self.panel = if self.panel == Panel::Downloads {
                        Panel::None
                    } else {
                        Panel::Downloads
                    };
                }
                if ui
                    .selectable_label(self.panel == Panel::History, "Riwayat")
                    .on_hover_text("Panel history (Ctrl+H)")
                    .clicked()
                {
                    self.panel = if self.panel == Panel::History {
                        Panel::None
                    } else {
                        Panel::History
                    };
                }
                if ui
                    .selectable_label(self.panel == Panel::Bookmarks, "Bookmark")
                    .on_hover_text("Panel bookmark (Ctrl+D untuk menambah halaman ini)")
                    .clicked()
                {
                    self.panel = if self.panel == Panel::Bookmarks {
                        Panel::None
                    } else {
                        Panel::Bookmarks
                    };
                }
                if ui
                    .selectable_label(false, if compact_toolbar { "Privat" } else { "Tab privat" })
                    .on_hover_text(
                        "Tab privat baru (Ctrl+Shift+N): profil terpisah, tidak dicatat history/sesi",
                    )
                    .clicked()
                {
                    self.new_private_tab();
                }
                // Toggle cepat auto-scroll YouTube Shorts
                // (v0.1.1): menyala = ice-blue, mati = redup;
                // langsung berlaku di halaman Shorts terbuka.
                if show_shorts_button {
                    let shorts_toggle = ui
                        .selectable_label(self.config.auto_scroll_shorts, "Shorts")
                        .on_hover_text(if self.config.auto_scroll_shorts {
                            "Auto-scroll YouTube Shorts: MENYALA — Short selesai otomatis pindah ke berikutnya. Klik untuk mematikan."
                        } else {
                            "Auto-scroll YouTube Shorts: mati. Klik untuk menyalakan; Short yang selesai otomatis pindah ke berikutnya."
                        });
                    if shorts_toggle.clicked() {
                        let enabled = !self.config.auto_scroll_shorts;
                        self.set_auto_scroll_shorts(enabled);
                    }
                }
                // Mini player (milestone 4): judul lagu/tab musik
                // + prev/play-pause/next. Muncul hanya saat ada
                // tab musik; klik judul melompat ke tabnya.
                if mini_visible {
                    if let Some(media_id) = self.media_tab_id {
                        if let Some(index) =
                            self.tabs.iter().position(|t| t.id == media_id)
                        {
                            let tab = &self.tabs[index];
                            if let Some(media) = tab.media.clone() {
                                let playing = media.playing || tab.playing_audio;
                                let title = if media.title.is_empty() {
                                    tab.title.clone()
                                } else if media.artist.is_empty() {
                                    media.title.clone()
                                } else {
                                    format!("{} — {}", media.title, media.artist)
                                };
                                ui.allocate_ui_with_layout(
                                    egui::vec2(mini_width, 28.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        let (rect, _) = ui.allocate_exact_size(
                                            egui::vec2(14.0, 14.0),
                                            egui::Sense::hover(),
                                        );
                                        theme::snowflake(
                                            ui.painter(),
                                            rect.center(),
                                            6.0,
                                            theme::ACCENT,
                                        );
                                        if mini_title_width > 0.0 {
                                            let label = left_label(
                                                ui,
                                                [mini_title_width, 22.0],
                                                egui::Label::new(
                                                    egui::RichText::new(&title)
                                                        .small()
                                                        .color(theme::TEXT),
                                                )
                                                .truncate()
                                                .sense(egui::Sense::click()),
                                            );
                                            if label.clicked() {
                                                media_jump = Some(index);
                                            }
                                            label.on_hover_text(format!(
                                                "{title}\nTab musik — klik untuk melompat ke tabnya"
                                            ));
                                        }
                                        if icon_button(
                                            ui,
                                            24.0,
                                            media.can_previous,
                                            if media.can_previous {
                                                "Lagu sebelumnya"
                                            } else {
                                                "Situs ini tidak menyediakan tombol lagu sebelumnya yang terdeteksi"
                                            },
                                            draw_previous,
                                        ) {
                                            media_action = Some(MediaAction::Previous);
                                        }
                                        if icon_button(
                                            ui,
                                            24.0,
                                            true,
                                            if playing { "Jeda" } else { "Putar" },
                                            if playing { draw_pause } else { draw_play },
                                        ) {
                                            media_action = Some(MediaAction::PlayPause);
                                        }
                                        if icon_button(
                                            ui,
                                            24.0,
                                            media.can_next,
                                            if media.can_next {
                                                "Lagu berikutnya"
                                            } else {
                                                "Situs ini tidak menyediakan tombol lagu berikutnya yang terdeteksi"
                                            },
                                            draw_next,
                                        ) {
                                            media_action = Some(MediaAction::Next);
                                        }
                                    },
                                );
                            }
                        }
                    }
                }
            });
            if let Some(index) = pin_toggle {
                if let Some(tab) = self.tabs.get_mut(index) {
                    tab.pinned_no_freeze = !tab.pinned_no_freeze;
                    let title = log_tab_label(tab.private, &tab.title);
                    let pinned = tab.pinned_no_freeze;
                    self.freeze_log_line(format!(
                        "Tab \"{title}\" {} ditandai jangan bekukan.",
                        if pinned { "sekarang" } else { "tidak lagi" }
                    ));
                    self.mark_session_dirty();
                }
                let ctx = ui.ctx().clone();
                self.freeze_tick(&ctx, true);
            }
            if let Some(index) = close {
                self.close_tab(index);
            } else if let Some(index) = media_jump {
                self.activate(index, true);
            } else if let Some(index) = activate {
                self.activate(index, true);
            }
            if let Some(action) = media_action {
                let ctx = ui.ctx().clone();
                self.media_action(action, &ctx, "mini player");
            }
        });
    }

    fn nav_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (can_back, can_forward, loading, is_new_tab) = self
                .tabs
                .get(self.active)
                .map(|t| (t.can_back, t.can_forward, t.loading, t.is_new_tab()))
                .unwrap_or((false, false, false, true));
            if icon_button(ui, 28.0, can_back, "Kembali", draw_chevron_left) {
                if let Some(view) = self.tabs[self.active].view.as_ref() {
                    view.back();
                }
            }
            if icon_button(ui, 28.0, can_forward, "Maju", draw_chevron_right) {
                if let Some(view) = self.tabs[self.active].view.as_ref() {
                    view.forward();
                }
            }
            if loading {
                if icon_button(ui, 28.0, true, "Berhenti", draw_x) {
                    if let Some(view) = self.tabs[self.active].view.as_ref() {
                        view.stop();
                    }
                    self.tabs[self.active].loading = false;
                }
            } else if icon_button(ui, 28.0, !is_new_tab, "Muat ulang (Ctrl+R)", draw_reload) {
                if let Some(view) = self.tabs[self.active].view.as_ref() {
                    view.reload();
                }
            }
            // Indikator https: titik ice-blue; http: titik peringatan.
            let url = self
                .tabs
                .get(self.active)
                .map(|t| t.url.clone())
                .unwrap_or_default();
            if url.starts_with("https://") {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(rect.center(), 4.0, theme::ACCENT);
            } else if url.starts_with("http://") {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 4.0, theme::WARN);
            }

            // Perisai adblock + penghitung diblokir di tab aktif.
            {
                let (blocked, host) = self
                    .tabs
                    .get(self.active)
                    .map(|t| (t.blocked_count, host_of(&t.url)))
                    .unwrap_or((0, String::new()));
                let site_on = !host.is_empty() && self.adblock.site_enabled(&host);
                let color = if !self.config.adblock_enabled || (!host.is_empty() && !site_on) {
                    theme::TEXT_DIM
                } else if self.filter_error.is_some() {
                    theme::WARN
                } else {
                    theme::ACCENT
                };
                let tooltip = if !self.config.adblock_enabled {
                    "Adblock mati (global)".to_string()
                } else if self.filter_busy {
                    "Adblock: menyiapkan daftar filter…".to_string()
                } else if self.filter_error.is_some() {
                    "Adblock belum aktif: daftar filter gagal dimuat".to_string()
                } else if !host.is_empty() && !site_on {
                    format!("Adblock mati untuk {host}")
                } else {
                    format!("Adblock aktif — {blocked} request diblokir di halaman ini")
                };
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(22.0, 28.0), egui::Sense::click());
                if response.hovered() || self.panel == Panel::Adblock {
                    ui.painter().rect_filled(
                        rect,
                        egui::CornerRadius::same(8),
                        egui::Color32::from_rgba_unmultiplied(127, 212, 255, 45),
                    );
                }
                draw_shield(ui.painter(), rect.shrink2(egui::vec2(5.0, 6.0)), color);
                if response.clicked() {
                    self.panel = if self.panel == Panel::Adblock {
                        Panel::None
                    } else {
                        Panel::Adblock
                    };
                }
                response.on_hover_text(tooltip);
                if blocked > 0 {
                    ui.label(
                        egui::RichText::new(blocked.to_string())
                            .small()
                            .strong()
                            .color(color),
                    );
                }
            }
            // Tombol Mode Beku manual + status keadaan: klik
            // berputar Otomatis -> Paksa Beku -> Paksa Bangun.
            {
                let frozen_mode = self.freeze_state.is_frozen_mode();
                let label = match self.freeze_manual {
                    ManualOverride::Auto => {
                        if frozen_mode {
                            self.freeze_state.label().to_string()
                        } else {
                            "Beku: Otomatis".to_string()
                        }
                    }
                    ManualOverride::ForceFull => "Paksa Beku".to_string(),
                    ManualOverride::ForceAwake => "Paksa Bangun".to_string(),
                };
                let tooltip = format!(
                    "Mode Beku: {} ({}). Klik untuk ganti: Otomatis, Paksa Beku, Paksa Bangun.{}",
                    self.freeze_state.label(),
                    self.freeze_manual.label(),
                    self.freeze_trigger_active
                        .as_deref()
                        .map(|t| format!(" Pemicu aktif: {t}."))
                        .unwrap_or_default()
                );
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(128.0, 28.0), egui::Sense::click());
                let fill = if frozen_mode || response.hovered() {
                    egui::Color32::from_rgba_unmultiplied(127, 212, 255, 45)
                } else {
                    egui::Color32::from_rgba_unmultiplied(127, 212, 255, 16)
                };
                ui.painter()
                    .rect_filled(rect, egui::CornerRadius::same(8), fill);
                ui.painter().rect_stroke(
                    rect,
                    egui::CornerRadius::same(8),
                    egui::Stroke::new(
                        1.0,
                        if frozen_mode {
                            theme::ACCENT
                        } else {
                            egui::Color32::from_rgba_unmultiplied(127, 212, 255, 45)
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                theme::snowflake(
                    ui.painter(),
                    egui::pos2(rect.left() + 14.0, rect.center().y),
                    7.0,
                    if frozen_mode {
                        theme::ACCENT
                    } else {
                        theme::TEXT_DIM
                    },
                );
                ui.painter().text(
                    egui::pos2(rect.left() + 26.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    egui::FontId::proportional(12.5),
                    if frozen_mode {
                        theme::ACCENT
                    } else {
                        theme::TEXT_DIM
                    },
                );
                if response.clicked() {
                    self.freeze_manual = self.freeze_manual.next();
                    self.freeze_log_line(format!(
                        "Mode Beku manual dipilih pengguna: {}.",
                        self.freeze_manual.label()
                    ));
                    let ctx = ui.ctx().clone();
                    self.freeze_tick(&ctx, true);
                }
                response.on_hover_text(tooltip);
            }
            // Bintang bookmark: terisi bila halaman sudah
            // dibookmark; klik menambah atau membuka edit/hapus.
            {
                let bookmarked = !is_new_tab && bookmark_find(&self.bookmarks, &url).is_some();
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(26.0, 28.0), egui::Sense::click());
                if response.hovered() {
                    ui.painter().rect_filled(
                        rect,
                        egui::CornerRadius::same(8),
                        egui::Color32::from_rgba_unmultiplied(127, 212, 255, 45),
                    );
                }
                draw_star(
                    ui.painter(),
                    rect.shrink2(egui::vec2(5.0, 6.0)),
                    if bookmarked {
                        theme::ACCENT
                    } else {
                        theme::TEXT_DIM
                    },
                    bookmarked,
                );
                if response.clicked() && !is_new_tab {
                    self.toggle_bookmark_active();
                }
                response.on_hover_text(if bookmarked {
                    "Sudah dibookmark — klik untuk edit/hapus (Ctrl+D)"
                } else {
                    "Bookmark halaman ini (Ctrl+D)"
                });
            }
            // Indikator zoom: klik = reset 100%.
            {
                let percent = self
                    .tabs
                    .get(self.active)
                    .map(|t| t.zoom_percent)
                    .unwrap_or(100);
                if percent != 100
                    && !is_new_tab
                    && ui
                        .selectable_label(true, format!("{percent}%"))
                        .on_hover_text(
                            "Zoom halaman — klik untuk kembali 100% (Ctrl+Plus/Ctrl+Minus/Ctrl+0)",
                        )
                        .clicked()
                {
                    let index = self.active;
                    self.set_tab_zoom(index, 100, true);
                }
            }
            let response = ui.add_sized(
                [ui.available_width(), 28.0],
                egui::TextEdit::singleline(&mut self.address_text)
                    .id(self.address_id)
                    .hint_text("Cari atau ketik alamat")
                    .align(egui::Align2::LEFT_CENTER),
            );
            if let Some(failure) =
                address_context_menu(&response, &mut self.address_text, self.address_id)
            {
                self.log_line(failure);
            }
            if self.focus_address && !is_new_tab {
                response.request_focus();
                select_all_address(ui.ctx(), self.address_id, &self.address_text);
                self.focus_address = false;
            }
            self.address_suggestions_ui(ui, &response);
            if response.lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                && !self.submit_selected_suggestion()
            {
                self.submit_address();
            }
            if response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                if self.suggestion_index.is_some()
                    || self.suggestions_dismissed_for.as_deref() != Some(self.address_text.as_str())
                {
                    // Esc pertama menutup saran; Esc berikutnya
                    // mengembalikan alamat + fokus halaman.
                    self.suggestions_dismissed_for = Some(self.address_text.clone());
                    self.suggestion_index = None;
                } else {
                    self.sync_address_text();
                    self.suggestions_dismissed_for = None;
                    if let Some(view) = self.tabs[self.active].view.as_ref() {
                        view.focus();
                    }
                }
            }
        });
    }

    /// Saran alamat dari bookmark + history saat mengetik.
    /// Keyboard atas/bawah memilih, Enter membuka pilihan.
    fn current_suggestions(&self) -> Vec<Suggestion> {
        if self.suggestions_dismissed_for.as_deref() == Some(self.address_text.as_str()) {
            return Vec::new();
        }
        // Toggle "jangan simpan history": saran history tidak
        // muncul, bookmark tetap.
        let empty: Vec<HistoryEntry> = Vec::new();
        let history = if self.config.no_history {
            &empty
        } else {
            &self.history
        };
        address_suggestions(
            &self.bookmarks,
            history,
            &self.address_text,
            SUGGESTION_LIMIT,
        )
    }

    fn submit_selected_suggestion(&mut self) -> bool {
        let Some(index) = self.suggestion_index else {
            return false;
        };
        let suggestions = self.current_suggestions();
        let Some(suggestion) = suggestions.get(index) else {
            return false;
        };
        let url = suggestion.url.clone();
        self.suggestion_index = None;
        self.suggestions_dismissed_for = None;
        let tab_index = self.active;
        self.navigate_tab(tab_index, &url);
        if let Some(view) = self.tabs[tab_index].view.as_ref() {
            view.focus();
        }
        true
    }

    fn address_suggestions_ui(&mut self, ui: &mut egui::Ui, response: &egui::Response) {
        if !response.has_focus() {
            return;
        }
        // Teks yang sama persis dengan URL tab aktif bukan
        // ketikan pencarian; jangan tampilkan saran.
        let current_url = self
            .tabs
            .get(self.active)
            .map(|t| t.url.clone())
            .unwrap_or_default();
        if self.address_text.trim().is_empty() || self.address_text == current_url {
            self.suggestion_index = None;
            return;
        }
        if response.changed() {
            self.suggestion_index = None;
            if self.suggestions_dismissed_for.as_deref() != Some(self.address_text.as_str()) {
                self.suggestions_dismissed_for = None;
            }
        }
        let suggestions = self.current_suggestions();
        if suggestions.is_empty() {
            self.suggestion_index = None;
            return;
        }
        // Keyboard atas/bawah memilih saran.
        let (down, up) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
            )
        });
        if down {
            self.suggestion_index = Some(match self.suggestion_index {
                None => 0,
                Some(index) => (index + 1).min(suggestions.len() - 1),
            });
        } else if up {
            self.suggestion_index = Some(match self.suggestion_index {
                None | Some(0) => 0,
                Some(index) => index - 1,
            });
        }
        let mut clicked: Option<String> = None;
        let pos = egui::pos2(response.rect.left(), response.rect.bottom() + 4.0);
        egui::Area::new(egui::Id::unique("address-suggestions"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                theme::glass_card().show(ui, |ui| {
                    ui.set_width(response.rect.width().clamp(
                        240.0,
                        (ui.ctx().content_rect().width() - pos.x - 24.0).max(240.0),
                    ));
                    for (index, suggestion) in suggestions.iter().enumerate() {
                        let selected = self.suggestion_index == Some(index);
                        let frame = egui::Frame::new()
                            .fill(if selected {
                                egui::Color32::from_rgba_unmultiplied(127, 212, 255, 55)
                            } else {
                                egui::Color32::TRANSPARENT
                            })
                            .corner_radius(egui::CornerRadius::same(8))
                            .inner_margin(egui::Margin::symmetric(8, 4));
                        let row = frame.show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if suggestion.bookmark {
                                    let (rect, _) = ui.allocate_exact_size(
                                        egui::vec2(14.0, 14.0),
                                        egui::Sense::hover(),
                                    );
                                    draw_star(ui.painter(), rect, theme::ACCENT, true);
                                } else {
                                    ui.allocate_exact_size(
                                        egui::vec2(14.0, 14.0),
                                        egui::Sense::hover(),
                                    );
                                }
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&suggestion.title).color(theme::TEXT),
                                    )
                                    .truncate()
                                    .halign(egui::Align::Min),
                                );
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&suggestion.url)
                                            .small()
                                            .color(theme::TEXT_DIM),
                                    )
                                    .truncate()
                                    .halign(egui::Align::Min),
                                );
                            });
                        });
                        if row.response.interact(egui::Sense::click()).clicked() {
                            clicked = Some(suggestion.url.clone());
                        }
                    }
                });
            });
        if let Some(url) = clicked {
            self.suggestion_index = None;
            self.suggestions_dismissed_for = None;
            let tab_index = self.active;
            self.navigate_tab(tab_index, &url);
            if let Some(view) = self.tabs[tab_index].view.as_ref() {
                view.focus();
            }
        }
    }

    fn new_tab_page(&mut self, ui: &mut egui::Ui) {
        let private = self
            .tabs
            .get(self.active)
            .map(|t| t.private)
            .unwrap_or(false);
        ui.vertical_centered(|ui| {
            ui.add_space(48.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(54.0, 54.0), egui::Sense::hover());
            if private {
                draw_lock(ui.painter(), rect.shrink(8.0), theme::ACCENT);
            } else {
                theme::snowflake(ui.painter(), rect.center(), 24.0, theme::ACCENT);
            }
            ui.label(
                egui::RichText::new(if private { "Tab privat" } else { "YukiSurf" })
                    .size(34.0)
                    .strong()
                    .color(theme::TEXT),
            );
            if private {
                // Penjelasan jujur batas profil privat: baris
                // pendek rata tengah, lebar maks 560. Jangan
                // satu paragraf Label wrap di vertical_centered
                // — teks jadi justified bercelah besar dan
                // baris bertumpuk (screenshot pemilik 5.1).
                let text_width = (ui.available_width() - 32.0).clamp(240.0, 560.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(text_width, 96.0),
                    egui::Layout::top_down(egui::Align::Center),
                    |ui| {
                        for line in [
                            "Kunjungan di tab privat tidak dicatat ke history",
                            "dan tidak dipulihkan setelah aplikasi ditutup.",
                            "Cookie dan login terpisah dari tab biasa;",
                            "profil privat dibersihkan saat tab privat terakhir ditutup.",
                            "Yang tetap tersimpan hanya pilihanmu sendiri:",
                            "bookmark (Ctrl+D) dan berkas unduhan.",
                            "Situs dan penyedia jaringan tetap bisa melihat kunjunganmu.",
                        ] {
                            ui.label(egui::RichText::new(line).size(14.0).color(theme::TEXT_DIM));
                        }
                    },
                );
            } else {
                ui.label(
                    egui::RichText::new("Tenang, ringan, bebas gangguan.").color(theme::TEXT_DIM),
                );
            }
            ui.add_space(18.0);
            let width = (ui.available_width() * 0.62)
                .clamp(240.0, 640.0)
                .min((ui.available_width() - 32.0).max(200.0));
            let response = ui.add_sized(
                [width, 36.0],
                egui::TextEdit::singleline(&mut self.address_text)
                    .id(self.new_tab_address_id)
                    .hint_text(format!(
                        "Cari dengan {} atau ketik alamat",
                        self.config.search_engine.label()
                    ))
                    .align(egui::Align2::LEFT_CENTER),
            );
            if let Some(failure) =
                address_context_menu(&response, &mut self.address_text, self.new_tab_address_id)
            {
                self.log_line(failure);
            }
            if self.focus_address {
                response.request_focus();
                select_all_address(ui.ctx(), self.new_tab_address_id, &self.address_text);
                self.focus_address = false;
            }
            self.address_suggestions_ui(ui, &response);
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if !self.submit_selected_suggestion() {
                    self.submit_address();
                }
                return;
            }
            ui.add_space(20.0);
            let links: [(&str, &str); 5] = [
                ("YouTube", "https://www.youtube.com"),
                ("YouTube Music", "https://music.youtube.com"),
                ("Spotify", "https://open.spotify.com"),
                ("GitHub", "https://github.com"),
                ("DuckDuckGo", "https://duckduckgo.com"),
            ];
            ui.horizontal_wrapped(|ui| {
                let total = links.len() as f32 * 132.0;
                if ui.available_width() >= total {
                    ui.add_space((ui.available_width() - total) / 2.0);
                }
                for (label, url) in links {
                    if ui
                        .add_sized([124.0, 40.0], egui::Button::new(label))
                        .clicked()
                    {
                        let index = self.active;
                        self.navigate_tab(index, url);
                        if let Some(view) = self.tabs[index].view.as_ref() {
                            view.focus();
                        }
                    }
                }
            });
        });
    }

    /// Panel pilihan izin situs (milestone 3.1). Default tetap
    /// menolak yang sensitif: tanpa jawaban 60 detik = tolak.
    fn permission_card(&mut self, ui: &mut egui::Ui) {
        let Some(pending) = self.permission_queue.first() else {
            return;
        };
        let (kind, host, uri, tab_id) = (
            pending.kind.clone(),
            pending.host.clone(),
            pending.uri.clone(),
            pending.tab_id,
        );
        let tab_title = self
            .tabs
            .iter()
            .find(|t| t.id == tab_id)
            .map(|t| t.title.clone())
            .unwrap_or_default();
        let queued = self.permission_queue.len();
        ui.add_space(60.0);
        ui.vertical_centered(|ui| {
            theme::glass_card().show(ui, |ui| {
              ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 64.0).clamp(260.0, 460.0));
                ui.label(
                    egui::RichText::new("Permintaan izin situs")
                        .strong()
                        .size(18.0),
                );
                ui.label(
                    egui::RichText::new(format!("{host} meminta izin {kind}."))
                        .color(theme::TEXT),
                );
                if !tab_title.is_empty() {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("Tab: {tab_title}"))
                                .small()
                                .color(theme::TEXT_DIM),
                        )
                        .truncate()
                        .halign(egui::Align::Min),
                    );
                }
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&uri).small().color(theme::TEXT_DIM),
                    )
                    .truncate()
                    .halign(egui::Align::Min),
                );
                if queued > 1 {
                    ui.label(
                        egui::RichText::new(format!(
                            "Ada {} permintaan lain menunggu sesudah ini.",
                            queued - 1
                        ))
                        .small()
                        .color(theme::TEXT_DIM),
                    );
                }
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Izinkan sekali").clicked() {
                        self.resolve_permission(true, false);
                    }
                    if ui.button("Selalu izinkan").clicked() {
                        self.resolve_permission(true, true);
                    }
                    if ui.button("Tolak").clicked() {
                        self.resolve_permission(false, false);
                    }
                    if ui.button("Selalu tolak").clicked() {
                        self.resolve_permission(false, true);
                    }
                });
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "Keputusan \"selalu\" tersimpan per situs dan bisa dicabut di Pengaturan. Tanpa jawaban dalam 60 detik, izin ditolak.",
                        )
                        .small()
                        .color(theme::TEXT_DIM),
                    )
                    .wrap(),
                );
              });
            });
        });
    }

    /// Konfirmasi element picker: elemen sudah tersembunyi sebagai
    /// pratinjau; Simpan menjadikannya aturan permanen per situs.
    fn picker_card(&mut self, ui: &mut egui::Ui) {
        let Some((tab_id, host, selector)) = self.picker_pending.clone() else {
            return;
        };
        ui.add_space(60.0);
        ui.vertical_centered(|ui| {
            theme::glass_card().show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() - 64.0).clamp(260.0, 460.0));
                    ui.label(
                        egui::RichText::new("Sembunyikan elemen ini?")
                            .strong()
                            .size(18.0),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "Elemen di {host} sudah disembunyikan sebagai pratinjau."
                        ))
                        .color(theme::TEXT_DIM),
                    );
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("{host}##{selector}"))
                                .monospace()
                                .small()
                                .color(theme::TEXT_DIM),
                        )
                        .selectable(true),
                    );
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Simpan").clicked() {
                            let rule = format!("{host}##{selector}");
                            if self.config.picker_rules.contains(&rule) {
                                self.log_line(format!(
                                    "Aturan picker sudah ada, tidak didobel: {rule}"
                                ));
                            } else {
                                self.config.picker_rules.push(rule.clone());
                                self.save_config();
                                self.log_line(format!("Aturan picker disimpan: {rule}"));
                            }
                            if let Some(tab) = self.tabs.iter().find(|t| t.id == tab_id) {
                                if let Some(view) = tab.view.as_ref() {
                                    view.picker_cleanup(false);
                                }
                            }
                            self.picker_pending = None;
                            let ctx = ui.ctx().clone();
                            self.start_filter_prepare(&ctx, false);
                        }
                        if ui.button("Batal").clicked() {
                            if let Some(tab) = self.tabs.iter().find(|t| t.id == tab_id) {
                                if let Some(view) = tab.view.as_ref() {
                                    view.picker_cleanup(true);
                                }
                            }
                            self.log_line(
                                "Element picker dibatalkan; elemen ditampilkan lagi.".to_string(),
                            );
                            self.picker_pending = None;
                        }
                    });
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(
                                "Aturan tersimpan bisa dilihat/dihapus di Pengaturan > Adblock.",
                            )
                            .small()
                            .color(theme::TEXT_DIM),
                        )
                        .wrap(),
                    );
                });
            });
        });
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        let (sidebar_width, content_width, compact) = settings_layout(ui.available_width());
        // Tinggi badan dihitung dari tinggi tersedia supaya
        // sidebar + isi mengisi sampai tepi bawah jendela.
        let body_height = settings_body_height(ui.available_height(), compact);
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(SETTINGS_PAGE_PADDING);
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - SETTINGS_PAGE_PADDING).max(280.0));
                ui.label(
                    egui::RichText::new("Pengaturan")
                        .size(24.0)
                        .strong()
                        .color(theme::TEXT),
                );
                ui.add_space(10.0);
                if compact {
                    // Jendela sempit: kategori jadi baris tombol di
                    // atas, isi satu kolom selebar jendela setinggi
                    // sisa ruang.
                    self.settings_category_bar(ui);
                    ui.add_space(10.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(content_width, body_height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| self.settings_content(ui, content_width, body_height),
                    );
                } else {
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(sidebar_width, body_height),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| self.settings_sidebar(ui, sidebar_width, body_height),
                        );
                        ui.add_space(SETTINGS_GAP);
                        ui.allocate_ui_with_layout(
                            egui::vec2(content_width, body_height),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| self.settings_content(ui, content_width, body_height),
                        );
                    });
                }
            });
        });
    }

    /// Sidebar kategori tetap (pilihan B) setinggi penuh: kategori
    /// di atas, ringkasan adblock nyata di bawah (tanpa nomor
    /// versi — versi hanya di kategori Pembaruan).
    fn settings_sidebar(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        let total_rules: usize = self.filter_statuses.iter().map(|s| s.rule_count).sum();
        let status = if !self.config.adblock_enabled {
            "Mati (global)".to_string()
        } else if self.filter_busy {
            "Menyiapkan daftar…".to_string()
        } else if self.adblock.has_engine() {
            format!("Aktif · {total_rules} aturan")
        } else {
            "Belum aktif".to_string()
        };
        let blocked = self.blocked_total_session;
        let scriptlets = self.adblock.scriptlet_count();
        settings_card().show(ui, |ui| {
            ui.set_width((width - SETTINGS_CARD_PADDING * 2.0).max(120.0));
            ui.set_min_height((height - SETTINGS_CARD_PADDING * 2.0).max(120.0));
            ui.spacing_mut().item_spacing.y = 6.0;
            for category in SettingsCategory::ALL {
                let selected = self.settings_category == category;
                let text = egui::RichText::new(category.label())
                    .color(if selected { theme::ACCENT } else { theme::TEXT })
                    .strong();
                let button = egui::Button::new(text)
                    .fill(if selected {
                        egui::Color32::from_rgba_unmultiplied(127, 212, 255, 45)
                    } else {
                        egui::Color32::TRANSPARENT
                    })
                    .stroke(if selected {
                        egui::Stroke::new(1.0, theme::ACCENT)
                    } else {
                        egui::Stroke::NONE
                    });
                if ui
                    .add_sized(
                        [(width - SETTINGS_CARD_PADDING * 2.0).max(120.0), 32.0],
                        button,
                    )
                    .clicked()
                {
                    self.settings_category = category;
                }
            }
            // Ringkasan ringkas menempel di dasar sidebar
            // setinggi penuh (6 kategori sekarang, jendela pendek
            // tidak boleh meluber).
            let remaining = ui.available_height();
            ui.add_space((remaining - 92.0).max(10.0));
            ui.separator();
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!(
                        "Adblock: {status} · {blocked} diblokir{}",
                        if scriptlets > 0 {
                            format!(" · scriptlet {scriptlets}")
                        } else {
                            String::new()
                        }
                    ))
                    .small()
                    .color(theme::TEXT_DIM),
                )
                .wrap(),
            );
            ui.label(
                egui::RichText::new(format!(
                    "Mode Beku: {} · {} tab beku",
                    self.freeze_state.label(),
                    self.tabs.iter().filter(|t| t.frozen).count()
                ))
                .small()
                .color(theme::TEXT_DIM),
            );
        });
    }

    /// Baris kategori untuk jendela sempit.
    fn settings_category_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for category in SettingsCategory::ALL {
                let selected = self.settings_category == category;
                let text = egui::RichText::new(category.label())
                    .color(if selected { theme::ACCENT } else { theme::TEXT })
                    .strong();
                let button = egui::Button::new(text)
                    .fill(if selected {
                        egui::Color32::from_rgba_unmultiplied(127, 212, 255, 45)
                    } else {
                        egui::Color32::TRANSPARENT
                    })
                    .stroke(if selected {
                        egui::Stroke::new(1.0, theme::ACCENT)
                    } else {
                        egui::Stroke::NONE
                    });
                if ui.add_sized([118.0, 34.0], button).clicked() {
                    self.settings_category = category;
                }
            }
        });
    }

    /// Isi kategori terpilih selebar dan setinggi sisa jendela.
    /// Kategori padat (Adblock) scroll internal; kategori jarang
    /// isi ditata dua kolom dengan panel/log mengembang menyerap
    /// sisa tinggi, bukan menggantung di atas.
    fn settings_content(&mut self, ui: &mut egui::Ui, content_width: f32, height: f32) {
        ui.spacing_mut().item_spacing.y = 6.0;
        match self.settings_category {
            SettingsCategory::General => self.general_section(ui, content_width, height),
            SettingsCategory::Adblock => {
                egui::ScrollArea::vertical()
                    .id_salt("settings-adblock-scroll")
                    .auto_shrink([false, false])
                    .max_height(height)
                    .show(ui, |ui| {
                        ui.set_width(content_width);
                        self.adblock_section(ui, content_width, height);
                    });
            }
            SettingsCategory::Freeze => self.freeze_section(ui, content_width, height),
            SettingsCategory::Downloads => self.downloads_section(ui, content_width, height),
            SettingsCategory::Permissions => self.permissions_section(ui, content_width, height),
            SettingsCategory::Update => self.update_section(ui, content_width, height),
            SettingsCategory::Data => self.data_section(ui, content_width, height),
        }
    }

    /// Kategori Mode Beku: dua kolom setinggi penuh — kiri
    /// kontrol + status live + daftar pemicu, kanan log Mode
    /// Beku mengembang. Sempit: bertumpuk dengan scroll.
    fn freeze_section(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        match split_columns(width, 0.45, 300.0) {
            Some((left, right)) => {
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(left, height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| self.freeze_controls_card(ui, left, height),
                    );
                    ui.add_space(SETTINGS_GAP);
                    ui.allocate_ui_with_layout(
                        egui::vec2(right, height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| self.freeze_log_card(ui, right, height),
                    );
                });
            }
            None => {
                if height < 560.0 {
                    egui::ScrollArea::vertical()
                        .id_salt("settings-freeze-scroll")
                        .auto_shrink([false, false])
                        .max_height(height)
                        .show(ui, |ui| {
                            ui.set_width(width);
                            self.freeze_controls_card(ui, width, 520.0);
                            ui.add_space(SETTINGS_GAP);
                            self.freeze_log_card(ui, width, 260.0);
                        });
                } else {
                    let controls_height = (height * 0.58).max(320.0);
                    self.freeze_controls_card(ui, width, controls_height);
                    ui.add_space(SETTINGS_GAP);
                    let log_height = (height - SETTINGS_GAP - controls_height).max(160.0);
                    self.freeze_log_card(ui, width, log_height);
                }
            }
        }
    }

    fn freeze_controls_card(&mut self, ui: &mut egui::Ui, card_width: f32, height: f32) {
        let frozen_count = self.tabs.iter().filter(|t| t.frozen).count();
        let music_title = self
            .media_tab_id
            .and_then(|id| self.tabs.iter().find(|t| t.id == id))
            .map(|t| {
                t.media
                    .as_ref()
                    .map(|m| m.title.clone())
                    .filter(|title| !title.is_empty())
                    .unwrap_or_else(|| t.title.clone())
            });
        let mut changed = false;
        let mut manual_changed = false;
        let mut remove_trigger: Option<usize> = None;
        let mut add_trigger = false;
        let mut pin_changed = false;
        settings_card().show(ui, |ui| {
            ui.set_width((card_width - SETTINGS_CARD_PADDING * 2.0).max(200.0));
            ui.set_min_height((height - SETTINGS_CARD_PADDING * 2.0).max(120.0));
            egui::ScrollArea::vertical()
                .id_salt("freeze-controls-scroll")
                .auto_shrink([false, false])
                .max_height((height - SETTINGS_CARD_PADDING * 2.0).max(120.0))
                .show(ui, |ui| {
            ui.label(egui::RichText::new("Mode Beku").strong());
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "Saat Valorant/AutoCAD/Revit jadi jendela depan, tab tanpa audio dibekukan dan prioritas YukiSurf diturunkan serendah mungkin; musik dari web mana pun tetap jalan. Hanya prioritas YukiSurf sendiri yang diubah — proses game tidak disentuh.",
                    )
                    .small()
                    .color(theme::TEXT_DIM),
                )
                .wrap(),
            );
            ui.add_space(6.0);
            // Status live.
            ui.label(
                egui::RichText::new(format!(
                    "Keadaan: {} ({})",
                    self.freeze_state.label(),
                    self.freeze_manual.label()
                ))
                .small()
                .strong()
                .color(theme::ACCENT),
            );
            ui.label(
                egui::RichText::new(format!(
                    "Pemicu aktif: {} · Tab beku: {}/{} · Tab musik: {}",
                    self.freeze_trigger_active.as_deref().unwrap_or("tidak ada"),
                    frozen_count,
                    self.tabs.len(),
                    music_title.as_deref().unwrap_or("tidak ada")
                ))
                .small()
                .color(theme::TEXT_DIM),
            );
            ui.label(
                egui::RichText::new(format!(
                    "Tombol media keyboard: {} · Prioritas diturunkan: {}",
                    if self.media_keys.is_some() {
                        "aktif selama Mode Beku"
                    } else {
                        "tidak aktif"
                    },
                    if self.priority_applied { "ya" } else { "tidak" }
                ))
                .small()
                .color(theme::TEXT_DIM),
            );
            ui.add_space(8.0);
            if ui
                .checkbox(
                    &mut self.config.freeze_enabled,
                    "Mode Beku otomatis saat aplikasi pemicu berjalan",
                )
                .changed()
            {
                changed = true;
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Manual:").small().color(theme::TEXT_DIM));
                for manual in [
                    ManualOverride::Auto,
                    ManualOverride::ForceFull,
                    ManualOverride::ForceAwake,
                ] {
                    if ui
                        .selectable_label(self.freeze_manual == manual, manual.label())
                        .clicked()
                        && self.freeze_manual != manual
                    {
                        self.freeze_manual = manual;
                        manual_changed = true;
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Masa tenggang audio (detik):")
                        .small()
                        .color(theme::TEXT_DIM),
                );
                if ui
                    .add(
                        egui::Slider::new(&mut self.config.freeze_grace_secs, 0..=300)
                            .suffix(" dtk"),
                    )
                    .changed()
                {
                    changed = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Tab tidur:").small().color(theme::TEXT_DIM));
                for (minutes, label) in [
                    (5u64, "5 menit"),
                    (15, "15 menit"),
                    (30, "30 menit"),
                    (0, "Mati"),
                ] {
                    if ui
                        .selectable_label(self.config.tab_sleep_minutes == minutes, label)
                        .clicked()
                        && self.config.tab_sleep_minutes != minutes
                    {
                        self.config.tab_sleep_minutes = minutes;
                        changed = true;
                    }
                }
            });
            if let Some(tab) = self.tabs.get_mut(self.active) {
                if ui
                    .checkbox(
                        &mut tab.pinned_no_freeze,
                        "Jangan bekukan tab aktif ini",
                    )
                    .changed()
                {
                    changed = true;
                    pin_changed = true;
                }
            }
            ui.add_space(8.0);
            ui.separator();
            ui.label(egui::RichText::new("Aplikasi pemicu").strong().small());
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "Nama exe saja. Bawaan: VALORANT-Win64-Shipping.exe (proses game, bukan launcher Riot), acad.exe, Revit.exe.",
                    )
                    .small()
                    .color(theme::TEXT_DIM),
                )
                .wrap(),
            );
            egui::ScrollArea::vertical()
                .id_salt("freeze-trigger-list")
                .auto_shrink([false, true])
                .max_height(132.0)
                .show(ui, |ui| {
                    if self.config.freeze_triggers.is_empty() {
                        ui.label(
                            egui::RichText::new(
                                "Tidak ada pemicu: Mode Beku otomatis tidak akan aktif.",
                            )
                            .small()
                            .color(theme::WARN),
                        );
                    }
                    for (index, trigger) in self.config.freeze_triggers.iter().enumerate() {
                        ui.horizontal(|ui| {
                            left_label(
                                ui,
                                [(ui.available_width() - 76.0).max(120.0), 22.0],
                                egui::Label::new(
                                    egui::RichText::new(trigger).monospace().small(),
                                )
                                .truncate()
                                .halign(egui::Align::Min),
                            );
                            if ui.button("Hapus").clicked() {
                                remove_trigger = Some(index);
                            }
                        });
                    }
                });
            ui.horizontal(|ui| {
                let response = ui.add_sized(
                    [(ui.available_width() - 92.0).max(140.0), 28.0],
                    egui::TextEdit::singleline(&mut self.trigger_input)
                        .hint_text("nama.exe"),
                );
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    add_trigger = true;
                }
                if ui.button("Tambah").clicked() {
                    add_trigger = true;
                }
            });
            if let Some(error) = &self.trigger_error {
                ui.add(
                    egui::Label::new(egui::RichText::new(error).small().color(theme::WARN))
                        .wrap(),
                );
            }
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "Unduhan yang sudah berjalan dibiarkan selesai selama Beku Penuh; yang ditunda hanya pembaruan otomatis daftar filter dan cek pembaruan aplikasi.",
                    )
                    .small()
                    .color(theme::TEXT_DIM),
                )
                .wrap(),
            );
                });
        });
        if let Some(index) = remove_trigger {
            if index < self.config.freeze_triggers.len() {
                let removed = self.config.freeze_triggers.remove(index);
                self.freeze_log_line(format!("Pemicu Mode Beku dihapus: {removed}"));
                changed = true;
            }
        }
        if add_trigger {
            match normalize_trigger(&self.trigger_input) {
                Ok(name) => {
                    if self
                        .config
                        .freeze_triggers
                        .iter()
                        .any(|t| t.eq_ignore_ascii_case(&name))
                    {
                        self.trigger_error = Some(format!("{name} sudah ada di daftar pemicu."));
                        self.freeze_log_line(format!(
                            "Pemicu Mode Beku ditolak: {name} sudah ada di daftar."
                        ));
                    } else {
                        self.config.freeze_triggers.push(name.clone());
                        self.trigger_input.clear();
                        self.trigger_error = None;
                        self.freeze_log_line(format!("Pemicu Mode Beku ditambah: {name}"));
                        changed = true;
                    }
                }
                Err(reason) => {
                    self.trigger_error = Some(reason.clone());
                    self.freeze_log_line(format!("Pemicu Mode Beku ditolak: {reason}"));
                }
            }
        }
        if pin_changed {
            self.mark_session_dirty();
        }
        if manual_changed {
            self.freeze_log_line(format!(
                "Mode Beku manual dipilih pengguna: {}.",
                self.freeze_manual.label()
            ));
        }
        if changed {
            self.save_config();
            self.freeze_log_line("Pengaturan Mode Beku disimpan.".to_string());
        }
        if changed || manual_changed {
            let ctx = ui.ctx().clone();
            self.freeze_tick(&ctx, true);
        }
    }

    fn freeze_log_card(&mut self, ui: &mut egui::Ui, card_width: f32, height: f32) {
        let mut copy_log = false;
        settings_card().show(ui, |ui| {
            ui.set_width((card_width - SETTINGS_CARD_PADDING * 2.0).max(200.0));
            ui.set_min_height((height - SETTINGS_CARD_PADDING * 2.0).max(80.0));
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Log Mode Beku").strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Bersihkan").clicked() {
                        self.freeze_log.clear();
                        self.freeze_log_line(
                            "Log Mode Beku dibersihkan dari panel (berkas log tetap ada)."
                                .into(),
                        );
                    }
                    if ui.button("Salin log").clicked() {
                        copy_log = true;
                    }
                });
            });
            ui.add_space(4.0);
            let log_height = ui.available_height().max(60.0);
            egui::ScrollArea::vertical()
                .id_salt("freeze-log-scroll")
                .auto_shrink([false, false])
                .max_height(log_height)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    if self.freeze_log.is_empty() {
                        ui.label(
                            egui::RichText::new(
                                "Belum ada catatan. Transisi keadaan, pembekuan tab, dan aksi media akan tercatat di sini.",
                            )
                            .small()
                            .color(theme::TEXT_DIM),
                        );
                    }
                    for line in &self.freeze_log {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(line)
                                    .monospace()
                                    .small()
                                    .color(theme::TEXT_DIM),
                            )
                            .selectable(true)
                            .wrap(),
                        );
                    }
                });
        });
        if copy_log {
            let text = self.freeze_log.join("\n");
            self.copy_log(ui.ctx(), "Log Mode Beku", text, false);
        }
    }

    /// Kategori Izin situs: panel setinggi penuh, daftar keputusan
    /// scroll internal mengisi sisa tinggi.
    fn permissions_section(&mut self, ui: &mut egui::Ui, card_width: f32, height: f32) {
        settings_card().show(ui, |ui| {
            ui.set_width((card_width - SETTINGS_CARD_PADDING * 2.0).max(200.0));
            ui.set_min_height((height - SETTINGS_CARD_PADDING * 2.0).max(120.0));
            ui.label(egui::RichText::new("Izin situs tersimpan").strong());
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "Izin kamera, mikrofon, lokasi, dan notifikasi ditanyakan per situs; tanpa jawaban dalam 60 detik ditolak dan dicatat di log. Keputusan \"selalu\"                          tersimpan di sini dan bisa dicabut kapan pun.",
                    )
                    .small()
                    .color(theme::TEXT_DIM),
                )
                .wrap(),
            );
            ui.add_space(8.0);
            let list_height = ui.available_height().max(80.0);
            self.site_permissions_list(ui, list_height);
        });
    }

    /// Baris-baris log diagnostik (dipakai panel bawah + Umum).
    fn diagnostic_log_lines(&self, ui: &mut egui::Ui, height: f32) {
        egui::ScrollArea::vertical()
            .id_salt("diagnostic-log-scroll")
            .auto_shrink([false, false])
            .max_height(height.max(60.0))
            .stick_to_bottom(true)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                if self.log.is_empty() {
                    ui.label(
                        egui::RichText::new("Belum ada catatan.")
                            .small()
                            .color(theme::TEXT_DIM),
                    );
                }
                for line in &self.log {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(line)
                                .monospace()
                                .small()
                                .color(theme::TEXT_DIM),
                        )
                        .selectable(true)
                        .wrap(),
                    );
                }
            });
    }

    /// Kartu log diagnostik setinggi `height`: area log
    /// mengembang mengisi sisa tinggi kartu.
    fn diagnostic_log_card(&mut self, ui: &mut egui::Ui, card_width: f32, height: f32) {
        let mut copy_log = false;
        settings_card().show(ui, |ui| {
            ui.set_width((card_width - SETTINGS_CARD_PADDING * 2.0).max(200.0));
            ui.set_min_height((height - SETTINGS_CARD_PADDING * 2.0).max(80.0));
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Log diagnostik").strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Bersihkan").clicked() {
                        self.log.clear();
                        self.log_line("Log dibersihkan dari panel (berkas log tetap ada).".into());
                    }
                    if ui.button("Salin log").clicked() {
                        copy_log = true;
                    }
                });
            });
            ui.add_space(4.0);
            let log_height = ui.available_height().max(60.0);
            self.diagnostic_log_lines(ui, log_height);
        });
        if copy_log {
            let text = self.log.join("\n");
            self.copy_log(ui.ctx(), "Log diagnostik", text, false);
        }
    }

    /// Kategori Umum: dua kolom setinggi penuh — kiri mesin
    /// pencari + sesi/tampilan, kanan log diagnostik mengembang.
    /// Sempit: bertumpuk, log menyerap sisa tinggi.
    fn general_section(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        match split_columns(width, 0.45, 300.0) {
            Some((left, right)) => {
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(left, height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            let first = settings_card().show(ui, |ui| {
                                ui.set_width((left - SETTINGS_CARD_PADDING * 2.0).max(200.0));
                                ui.label(egui::RichText::new("Umum").strong());
                                ui.add_space(4.0);
                                self.search_engine_controls(ui);
                                ui.add_space(8.0);
                                self.default_browser_controls(ui);
                            });
                            ui.add_space(SETTINGS_GAP);
                            let second_height =
                                (height - SETTINGS_GAP - first.response.rect.height()).max(120.0);
                            settings_card().show(ui, |ui| {
                                ui.set_width((left - SETTINGS_CARD_PADDING * 2.0).max(200.0));
                                ui.set_min_height(
                                    (second_height - SETTINGS_CARD_PADDING * 2.0).max(80.0),
                                );
                                ui.label(egui::RichText::new("Sesi & tampilan").strong());
                                ui.add_space(4.0);
                                self.session_controls(ui);
                            });
                        },
                    );
                    ui.add_space(SETTINGS_GAP);
                    ui.allocate_ui_with_layout(
                        egui::vec2(right, height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| self.diagnostic_log_card(ui, right, height),
                    );
                });
            }
            None => {
                if height < 560.0 {
                    egui::ScrollArea::vertical()
                        .id_salt("settings-general-scroll")
                        .auto_shrink([false, false])
                        .max_height(height)
                        .show(ui, |ui| {
                            ui.set_width(width);
                            self.general_controls_card(ui, width);
                            ui.add_space(SETTINGS_GAP);
                            self.diagnostic_log_card(ui, width, 260.0);
                        });
                } else {
                    let first = self.general_controls_card(ui, width);
                    ui.add_space(SETTINGS_GAP);
                    let log_height = (height - SETTINGS_GAP - first).max(160.0);
                    self.diagnostic_log_card(ui, width, log_height);
                }
            }
        }
    }

    /// Kartu Umum satu kolom (sempit); mengembalikan tinggi kartu.
    fn general_controls_card(&mut self, ui: &mut egui::Ui, card_width: f32) -> f32 {
        settings_card()
            .show(ui, |ui| {
                ui.set_width((card_width - SETTINGS_CARD_PADDING * 2.0).max(200.0));
                ui.label(egui::RichText::new("Umum").strong());
                ui.add_space(4.0);
                self.search_engine_controls(ui);
                ui.add_space(8.0);
                self.default_browser_controls(ui);
                ui.add_space(8.0);
                self.session_controls(ui);
            })
            .response
            .rect
            .height()
    }

    fn search_engine_controls(&mut self, ui: &mut egui::Ui) {
        ui.label(
            egui::RichText::new("Mesin pencari")
                .small()
                .color(theme::TEXT_DIM),
        );
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            for engine in [
                SearchEngine::DuckDuckGo,
                SearchEngine::Google,
                SearchEngine::Bing,
            ] {
                if ui
                    .radio_value(&mut self.config.search_engine, engine, engine.label())
                    .changed()
                {
                    changed = true;
                }
            }
        });
        if changed {
            self.save_config();
            self.log_line("Pengaturan disimpan.".to_string());
        }
    }

    /// Browser default (milestone 6): status jujur dari
    /// UserChoice Windows + tombol mendaftarkan dan membuka
    /// Pengaturan Aplikasi default. Windows 11 mewajibkan
    /// pilihan akhir oleh pengguna, jadi tombol tidak
    /// menjanjikan langsung jadi default.
    fn default_browser_controls(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("Browser default")
                .small()
                .color(theme::TEXT_DIM),
        );
        ui.add(
            egui::Label::new(egui::RichText::new(self.default_browser_status.label()).small())
                .wrap(),
        );
        ui.horizontal_wrapped(|ui| {
            if ui.button("Jadikan browser default").clicked() {
                match default_browser::register() {
                    Ok(message) => self.log_line(message),
                    Err(e) => self.log_line(e),
                }
                match default_browser::open_default_apps_settings() {
                    Ok(()) => self.log_line(
                        "Pengaturan Aplikasi default Windows dibuka; pilih YukiSurf di sana                          untuk menyelesaikan (aturan Windows 11)."
                            .to_string(),
                    ),
                    Err(e) => self.log_line(format!(
                        "Gagal membuka Pengaturan Aplikasi default: {e}. Buka manual:                          Pengaturan Windows > Aplikasi > Aplikasi default > YukiSurf."
                    )),
                }
                self.default_browser_status = default_browser::status();
            }
            if ui.button("Periksa lagi").clicked() {
                self.default_browser_status = default_browser::status();
                self.log_line(format!(
                    "Status browser default diperiksa: {}",
                    self.default_browser_status.label()
                ));
            }
        });
        ui.add(
            egui::Label::new(
                egui::RichText::new(
                    "Klik link di aplikasi lain dan berkas .html akan membuka tab baru di jendela YukiSurf yang berjalan.",
                )
                .small()
                .color(theme::TEXT_DIM),
            )
            .wrap(),
        );
    }

    fn session_controls(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        if ui
            .checkbox(
                &mut self.config.restore_session,
                "Pulihkan tab dari sesi sebelumnya saat dibuka",
            )
            .changed()
        {
            changed = true;
        }
        if ui
            .checkbox(&mut self.config.log_open, "Tampilkan panel log")
            .changed()
        {
            changed = true;
        }
        if ui
            .checkbox(
                &mut self.config.no_history,
                "Jangan simpan history (kunjungan tidak dicatat, saran history mati)",
            )
            .changed()
        {
            self.save_config();
            self.log_line(if self.config.no_history {
                "History tidak lagi disimpan; riwayat lama tetap ada sampai dihapus.".to_string()
            } else {
                "History kembali disimpan.".to_string()
            });
        }
        // Toolbar sembunyi otomatis (4.1): bawaan menyala atas
        // permintaan pemilik; kunci tampil hanya sesi ini.
        if ui
            .checkbox(
                &mut self.config.toolbar_auto_hide,
                "Sembunyikan toolbar otomatis saat browsing",
            )
            .changed()
        {
            self.save_config();
            self.log_line(if self.config.toolbar_auto_hide {
                "Toolbar sembunyi otomatis dinyalakan (hover tepi atas untuk memunculkan, Ctrl+Shift+H mengunci tampil)."
                    .to_string()
            } else {
                "Toolbar sembunyi otomatis dimatikan; toolbar selalu tampil.".to_string()
            });
        }
        let mut toolbar_locked = self.toolbar.locked();
        if ui
            .checkbox(
                &mut toolbar_locked,
                "Kunci toolbar tetap tampil (Ctrl+Shift+H)",
            )
            .changed()
            && toolbar_locked != self.toolbar.locked()
        {
            self.toggle_toolbar_lock();
        }
        ui.add(
            egui::Label::new(
                egui::RichText::new(
                    "Saat toolbar sembunyi, website memakai seluruh jendela. Sentuh tepi atas jendela, tekan Ctrl+L, atau pindah tab untuk memunculkannya; halaman tab baru dan Pengaturan selalu menampilkan toolbar.",
                )
                .small()
                .color(theme::TEXT_DIM),
            )
            .wrap(),
        );
        ui.add_space(6.0);
        // Auto-scroll YouTube Shorts (v0.1.1): bawaan mati,
        // toggle juga ada sebagai tombol Shorts di toolbar.
        let mut auto_scroll = self.config.auto_scroll_shorts;
        if ui
            .checkbox(&mut auto_scroll, "Auto-scroll YouTube Shorts")
            .changed()
        {
            self.set_auto_scroll_shorts(auto_scroll);
        }
        ui.add(
            egui::Label::new(
                egui::RichText::new(
                    "Saat menyala, Short yang selesai diputar di tab aktif otomatis pindah ke Short berikutnya. Tidak berjalan saat video dijeda, tab latar/beku, atau di luar youtube.com/shorts. Tombol Shorts di toolbar mengubahnya sambil menonton.",
                )
                .small()
                .color(theme::TEXT_DIM),
            )
            .wrap(),
        );
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(
                    "Pengaturan tersimpan otomatis dan tidak ter-reset saat aplikasi diperbarui.",
                )
                .small()
                .color(theme::TEXT_DIM),
            )
            .wrap(),
        );
        ui.add_space(10.0);
        ui.separator();
        ui.label(egui::RichText::new("Shortcut").strong().small());
        ui.add_space(4.0);
        // Grid dua kolom (3.1.4): kolom tombol terkunci sejajar
        // di tiap sel, kartu tidak lagi separuh kosong di bawah.
        // Kartu sempit (<380) kembali satu kolom.
        let shortcuts = [
            ("Ctrl+T", "tab baru"),
            ("Ctrl+Shift+N", "tab privat baru"),
            ("Ctrl+W", "tutup tab"),
            ("Ctrl+L", "fokus address bar"),
            ("Ctrl+R / F5", "muat ulang halaman"),
            ("Ctrl+Tab", "tab berikutnya"),
            ("Ctrl+1\u{2026}9", "lompat ke tab"),
            ("Ctrl+D", "bookmark halaman ini"),
            ("Ctrl+H", "panel riwayat"),
            ("Ctrl+J", "panel unduhan"),
            ("Ctrl+F", "cari di halaman"),
            ("Ctrl+Plus/Minus", "zoom halaman"),
            ("Ctrl+0", "zoom kembali 100%"),
            ("Ctrl+Shift+H", "kunci toolbar tampil/otomatis"),
        ];
        let cell = |ui: &mut egui::Ui, cell_width: f32, keys: &str, action: &str| {
            ui.allocate_ui_with_layout(
                egui::vec2(cell_width, 20.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(96.0, 20.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label(
                                egui::RichText::new(keys)
                                    .monospace()
                                    .small()
                                    .color(theme::ACCENT),
                            );
                        },
                    );
                    ui.label(egui::RichText::new(action).small().color(theme::TEXT_DIM));
                },
            );
        };
        let inner = ui.available_width();
        if inner >= 380.0 {
            let cell_width = (inner - SETTINGS_GAP) / 2.0;
            for pair in shortcuts.chunks(2) {
                ui.horizontal(|ui| {
                    cell(ui, cell_width, pair[0].0, pair[0].1);
                    ui.add_space(SETTINGS_GAP);
                    if let Some(second) = pair.get(1) {
                        cell(ui, cell_width, second.0, second.1);
                    }
                });
            }
        } else {
            for (keys, action) in shortcuts {
                cell(ui, inner, keys, action);
            }
        }
        if changed {
            self.save_config();
            self.log_line("Pengaturan disimpan.".to_string());
        }
    }

    /// Kategori Data: grid kartu info setinggi penuh (2x2 di
    /// lebar, bertumpuk mengisi tinggi di sempit).
    fn data_section(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        let dir = self.store.dir.display().to_string();
        let runtime = match &self.runtime {
            RuntimeState::Ready => "Siap",
            RuntimeState::Missing(_) => "Komponen belum ditemukan",
            RuntimeState::Failed(_) => "Gagal dimulai (lihat log)",
            RuntimeState::Unknown => "Memeriksa…",
        }
        .to_string();
        let cards: [(&str, Vec<String>); 4] = [
            (
                "Folder data",
                vec![
                    dir,
                    "Semua data YukiSurf ada di folder ini; tidak ada yang dikirim ke mana pun oleh YukiSurf sendiri."
                        .to_string(),
                    "Berkas yang rusak dicadangkan ke *.corrupt.bak dan dicatat di log — tidak pernah di-reset diam-diam.".to_string(),
                ],
            ),
            (
                "Mesin web",
                vec![
                    runtime,
                    "Halaman web dirender komponen web resmi Microsoft yang sudah ada di Windows; YukiSurf tidak menginstal apa pun otomatis."
                        .to_string(),
                ],
            ),
            (
                "Isi folder data",
                vec![
                    "config.json — pengaturan".to_string(),
                    "session.json — tab sesi sebelumnya".to_string(),
                    "profile/ — profil situs (cookie, cache)".to_string(),
                    "filters/ — daftar filter + scriptlet unduhan".to_string(),
                    "yukisurf.log — berkas log diagnostik".to_string(),
                ],
            ),
            (
                "Izin & unduhan",
                vec![
                    "Izin kamera, mikrofon, lokasi, dan notifikasi ditanyakan per situs; tanpa jawaban ditolak dan dicatat di log."
                        .to_string(),
                    "Keputusan \"selalu\" bisa dilihat dan dicabut di kategori Izin situs.".to_string(),
                    "Unduhan masuk folder per kategori jenis berkas di dalam Downloads (Compressed/Documents/Music/Programs/Video/General), diatur di kategori Unduhan.".to_string(),
                ],
            ),
        ];
        let show_card = |ui: &mut egui::Ui, card_width: f32, card_height: f32, index: usize| {
            let (title, lines) = &cards[index];
            settings_card().show(ui, |ui| {
                ui.set_width((card_width - SETTINGS_CARD_PADDING * 2.0).max(160.0));
                ui.set_min_height((card_height - SETTINGS_CARD_PADDING * 2.0).max(60.0));
                ui.label(egui::RichText::new(*title).strong());
                ui.add_space(4.0);
                for line in lines {
                    ui.add(
                        egui::Label::new(egui::RichText::new(line).small().color(theme::TEXT_DIM))
                            .wrap(),
                    );
                }
            });
        };
        match split_columns(width, 0.5, 280.0) {
            Some((left, right)) => {
                let card_height = ((height - SETTINGS_GAP) / 2.0).max(120.0);
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(left, height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            show_card(ui, left, card_height, 0);
                            ui.add_space(SETTINGS_GAP);
                            show_card(ui, left, card_height, 2);
                        },
                    );
                    ui.add_space(SETTINGS_GAP);
                    ui.allocate_ui_with_layout(
                        egui::vec2(right, height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            show_card(ui, right, card_height, 1);
                            ui.add_space(SETTINGS_GAP);
                            show_card(ui, right, card_height, 3);
                        },
                    );
                });
            }
            None => {
                if height < 640.0 {
                    egui::ScrollArea::vertical()
                        .id_salt("settings-data-scroll")
                        .auto_shrink([false, false])
                        .max_height(height)
                        .show(ui, |ui| {
                            ui.set_width(width);
                            for index in 0..4 {
                                show_card(ui, width, 0.0, index);
                                ui.add_space(SETTINGS_GAP);
                            }
                        });
                } else {
                    let card_height = ((height - SETTINGS_GAP * 3.0) / 4.0).max(100.0);
                    for index in 0..4 {
                        show_card(ui, width, card_height, index);
                        if index < 3 {
                            ui.add_space(SETTINGS_GAP);
                        }
                    }
                }
            }
        }
    }

    /// Panel kecil perisai: status adblock situs aktif + toggle
    /// per situs (whitelist persisten, berlaku setelah muat ulang).
    /// Kerangka panel fitur harian 5.1: drawer kanan selebar
    /// 520 (maks 92% jendela sempit), tinggi penuh di bawah
    /// toolbar, isi vertikal mulai dari atas: header satu
    /// baris (judul kiri, Tutup kanan), lalu isi panel
    /// (cari lebar penuh + daftar scroll internal).
    /// PENTING: jangan bangun di dalam `ui.horizontal` tanpa
    /// `ui.vertical` di dalam kartu — layout horizontal
    /// mewarisi ke isi kartu sehingga semua kontrol jadi satu
    /// baris menggantung di tengah vertikal (screenshot
    /// pemilik milestone 5).
    fn daily_panel_frame(
        &mut self,
        ui: &mut egui::Ui,
        title: &str,
        content: impl FnOnce(&mut Self, &mut egui::Ui, f32),
    ) {
        let available = ui.available_size();
        let (width, height, left) = daily_panel_layout(available);
        ui.add_space(14.0);
        ui.horizontal_top(|ui| {
            ui.add_space(left);
            theme::glass_card().show(ui, |ui| {
                ui.set_width(width - 32.0);
                ui.set_min_height(height - 32.0);
                ui.vertical(|ui| {
                    ui.set_width(width - 32.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(title).strong().size(18.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Tutup (Esc)").clicked() {
                                self.panel = Panel::None;
                            }
                        });
                    });
                    ui.add_space(8.0);
                    // Sisa tinggi untuk cari + daftar: tinggi
                    // panel - padding kartu 32 - header ±34 -
                    // celah 8; daftar scroll mengisi sisanya.
                    content(self, ui, (height - 106.0).max(120.0));
                });
            });
        });
    }

    fn bookmarks_panel(&mut self, ui: &mut egui::Ui) {
        self.daily_panel_frame(ui, "Bookmark", |app, ui, list_height| {
            ui.add_sized(
                [ui.available_width(), 30.0],
                egui::TextEdit::singleline(&mut app.bookmark_search)
                    .hint_text("Cari judul atau alamat bookmark"),
            );
            // Edit nama bookmark terbuka (dari bintang/Ctrl+D
            // atau tombol Edit).
            if let Some((url, name)) = app.bookmark_edit.clone() {
                ui.add_space(6.0);
                theme::glass_card().show(ui, |ui| {
                  ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        egui::RichText::new("Edit bookmark")
                            .strong()
                            .color(theme::ACCENT),
                    );
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&url).small().color(theme::TEXT_DIM),
                        )
                        .truncate(),
                    );
                    let mut edited = name.clone();
                    ui.add_sized(
                        [ui.available_width(), 26.0],
                        egui::TextEdit::singleline(&mut edited).hint_text("Nama bookmark"),
                    );
                    if edited != name {
                        app.bookmark_edit = Some((url.clone(), edited.clone()));
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Simpan nama").clicked() {
                            if bookmark_rename(&mut app.bookmarks, &url, &edited) {
                                app.save_bookmarks();
                                app.log_line("Nama bookmark diperbarui.".to_string());
                                app.bookmark_edit = None;
                            } else {
                                app.log_line(
                                    "Nama bookmark kosong ditolak; isi nama dulu."
                                        .to_string(),
                                );
                            }
                        }
                        if ui.button("Hapus bookmark").clicked() {
                            if bookmark_remove(&mut app.bookmarks, &url) {
                                app.save_bookmarks();
                                app.log_line("Bookmark dihapus.".to_string());
                            }
                            app.bookmark_edit = None;
                        }
                        if ui.button("Batal").clicked() {
                            app.bookmark_edit = None;
                        }
                    });
                  });
                });
            }
            ui.add_space(6.0);
            let query = app.bookmark_search.clone();
            let rows: Vec<Bookmark> = bookmark_search(&app.bookmarks, &query)
                .into_iter()
                .cloned()
                .collect();
            if rows.is_empty() {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "Belum ada bookmark yang cocok. Tekan Ctrl+D atau bintang di toolbar untuk menambah halaman ini.",
                        )
                        .color(theme::TEXT_DIM),
                    )
                    .wrap(),
                );
                return;
            }
            let mut open: Option<(String, bool)> = None;
            let mut edit: Option<Bookmark> = None;
            let mut remove: Option<String> = None;
            egui::ScrollArea::vertical()
                .id_salt("bookmark-list")
                .max_height(list_height.max(120.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for bookmark in &rows {
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(15.0, 15.0),
                                    egui::Sense::hover(),
                                );
                                draw_star(ui.painter(), rect, theme::ACCENT, true);
                                let title_width = (ui.available_width() - 118.0).max(80.0);
                                let label = left_label(
                                    ui,
                                    [title_width, 20.0],
                                    egui::Label::new(
                                        egui::RichText::new(&bookmark.title).color(theme::TEXT),
                                    )
                                    .truncate()
                                    .halign(egui::Align::Min)
                                    .sense(egui::Sense::click()),
                                );
                                if label.clicked() {
                                    let new_tab =
                                        ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
                                    open = Some((bookmark.url.clone(), new_tab));
                                }
                                if label.middle_clicked() {
                                    open = Some((bookmark.url.clone(), true));
                                }
                                label.on_hover_text(format!(
                                    "{}\nKlik: buka di tab aktif. Ctrl+klik/klik tengah: tab baru.",
                                    bookmark.url
                                ));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("Hapus").clicked() {
                                            remove = Some(bookmark.url.clone());
                                        }
                                        if ui.small_button("Edit").clicked() {
                                            edit = Some(bookmark.clone());
                                        }
                                    },
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.add_space(21.0);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&bookmark.url)
                                            .small()
                                            .color(theme::TEXT_DIM),
                                    )
                                    .truncate()
                                    .halign(egui::Align::Min),
                                );
                            });
                        });
                        ui.separator();
                    }
                });
            if let Some(bookmark) = edit {
                app.bookmark_edit = Some((bookmark.url, bookmark.title));
            }
            if let Some(url) = remove {
                if bookmark_remove(&mut app.bookmarks, &url) {
                    app.save_bookmarks();
                    app.log_line("Bookmark dihapus.".to_string());
                }
            }
            if let Some((url, new_tab)) = open {
                app.panel = Panel::None;
                if new_tab {
                    // Tab baru dari panel mewarisi sifat privat
                    // tab aktif saat ini.
                    let private = app
                        .tabs
                        .get(app.active)
                        .map(|t| t.private)
                        .unwrap_or(false);
                    app.new_tab_inner(Some(url), private);
                } else {
                    let index = app.active;
                    app.navigate_tab(index, &url);
                    if let Some(view) = app.tabs[index].view.as_ref() {
                        view.focus();
                    }
                }
            }
        });
    }

    fn history_panel(&mut self, ui: &mut egui::Ui) {
        self.daily_panel_frame(ui, "Riwayat", |app, ui, list_height| {
            if app.config.no_history {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "History tidak disimpan (toggle \"Jangan simpan history\" menyala di Pengaturan > Umum). Riwayat lama di bawah tetap ada sampai kamu hapus.",
                        )
                        .color(theme::WARN),
                    )
                    .wrap(),
                );
                ui.add_space(4.0);
            }
            ui.add_sized(
                [ui.available_width(), 30.0],
                egui::TextEdit::singleline(&mut app.history_search)
                    .hint_text("Cari judul atau alamat riwayat"),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if app.history_clear_confirm {
                    if ui.button("Ya, hapus semua").clicked() {
                        app.history.clear();
                        app.save_history();
                        app.history_clear_confirm = false;
                        app.log_line("Semua history dihapus atas permintaan pengguna.".to_string());
                    }
                    if ui.button("Batal").clicked() {
                        app.history_clear_confirm = false;
                    }
                } else if ui.button("Hapus semua").clicked() {
                    app.history_clear_confirm = true;
                }
                });
            });
            ui.add_space(6.0);
            let query = app.history_search.clone();
            let rows: Vec<HistoryEntry> = history_search(&app.history, &query)
                .into_iter()
                .cloned()
                .collect();
            if rows.is_empty() {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new("Belum ada riwayat yang cocok.")
                            .color(theme::TEXT_DIM),
                    )
                    .wrap(),
                );
                return;
            }
            let now = now_unix();
            let mut open: Option<(String, bool)> = None;
            let mut remove: Option<String> = None;
            egui::ScrollArea::vertical()
                .id_salt("history-list")
                .max_height(list_height.max(120.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for entry in &rows {
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let title_width = (ui.available_width() - 72.0).max(80.0);
                                let label = left_label(
                                    ui,
                                    [title_width, 20.0],
                                    egui::Label::new(
                                        egui::RichText::new(&entry.title).color(theme::TEXT),
                                    )
                                    .truncate()
                                    .halign(egui::Align::Min)
                                    .sense(egui::Sense::click()),
                                );
                                if label.clicked() {
                                    let new_tab =
                                        ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
                                    open = Some((entry.url.clone(), new_tab));
                                }
                                if label.middle_clicked() {
                                    open = Some((entry.url.clone(), true));
                                }
                                label.on_hover_text(format!(
                                    "{}\nKlik: buka di tab aktif. Ctrl+klik/klik tengah: tab baru.",
                                    entry.url
                                ));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("Hapus").clicked() {
                                            remove = Some(entry.url.clone());
                                        }
                                    },
                                );
                            });
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!(
                                        "{} · {} · {}x",
                                        entry.url,
                                        relative_time_label(now - entry.last_unix),
                                        entry.visits
                                    ))
                                    .small()
                                    .color(theme::TEXT_DIM),
                                )
                                .truncate()
                                .halign(egui::Align::Min),
                            );
                        });
                        ui.separator();
                    }
                });
            if let Some(url) = remove {
                app.history.retain(|entry| entry.url != url);
                app.save_history();
                app.log_line("Satu entri history dihapus.".to_string());
            }
            if let Some((url, new_tab)) = open {
                app.panel = Panel::None;
                if new_tab {
                    let private = app
                        .tabs
                        .get(app.active)
                        .map(|t| t.private)
                        .unwrap_or(false);
                    app.new_tab_inner(Some(url), private);
                } else {
                    let index = app.active;
                    app.navigate_tab(index, &url);
                    if let Some(view) = app.tabs[index].view.as_ref() {
                        view.focus();
                    }
                }
            }
        });
    }

    /// Dialog sebelum unduh gaya IDM (5.2): nama bisa diedit,
    /// ukuran jujur, kategori dropdown, folder + pilih folder
    /// Windows, URL terpotong/tooltip, Unduh sekarang/Nanti/
    /// Batal. Rata kiri, kompak, tidak terpotong jendela sempit.
    fn download_dialog_card(&mut self, ui: &mut egui::Ui) {
        if self.download_queue.is_empty() {
            return;
        }
        let categories = self.effective_download_categories();
        let queued = self.download_queue.len();
        let mut action: Option<&'static str> = None;
        let mut pick_folder = false;
        let area = ui.max_rect();
        let card_rect = download_dialog_rect(area);
        ui.add_space((card_rect.top() - area.top()).max(0.0));
        ui.horizontal_top(|ui| {
            ui.add_space((card_rect.left() - area.left()).max(0.0));
            ui.vertical(|ui| {
                ui.set_width(card_rect.width());
                theme::glass_card().show(ui, |ui| {
                ui.vertical(|ui| {
                    // Isian mengisi lebar dalam kartu persis.
                    ui.set_width((card_rect.width() - 32.0).max(240.0));
                    ui.spacing_mut().item_spacing.y = 7.0;
                    ui.label(
                        egui::RichText::new("Unduh berkas ini?")
                            .strong()
                            .size(18.0)
                            .color(theme::TEXT),
                    );
                    let pending = &mut self.download_queue[0];
                    if pending.private {
                        ui.label(
                            egui::RichText::new(
                                "Dari tab privat — nama/alamat tidak dicatat ke log/riwayat.",
                            )
                            .small()
                            .color(theme::ACCENT),
                        );
                    }
                    ui.label(egui::RichText::new("Nama berkas").small().color(theme::TEXT_DIM));
                    ui.add_sized(
                        [ui.available_width(), 28.0],
                        egui::TextEdit::singleline(&mut pending.file_name),
                    );
                    let name_error = validate_file_name(&pending.file_name).err();
                    if let Some(error) = &name_error {
                        ui.label(egui::RichText::new(error).small().color(theme::WARN));
                    }
                    let size_text = match pending.total_bytes {
                        Some(total) => format!("Ukuran: {}", format_bytes(total)),
                        None => "Ukuran: tidak diketahui dari server".to_string(),
                    };
                    ui.label(egui::RichText::new(size_text).color(theme::TEXT));
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Kategori").small().color(theme::TEXT_DIM),
                        );
                        let current = categories
                            .get(pending.category_index)
                            .map(|c| c.name.clone())
                            .unwrap_or_else(|| "General".to_string());
                        egui::ComboBox::from_id_salt("download-category")
                            .selected_text(current)
                            .show_ui(ui, |ui| {
                                for (index, category) in categories.iter().enumerate() {
                                    if ui
                                        .selectable_label(
                                            pending.category_index == index,
                                            &category.name,
                                        )
                                        .clicked()
                                        && pending.category_index != index
                                    {
                                        pending.category_index = index;
                                        pending.folder_custom = false;
                                    }
                                }
                            });
                    });
                    // Folder mengikuti kategori sampai pengguna
                    // mengedit/memilih sendiri.
                    if !pending.folder_custom {
                        if let Some(category) = categories.get(pending.category_index) {
                            let base = user_downloads_dir();
                            let folder = if self.config.download_split_folders
                                && !category.subfolder.trim().is_empty()
                            {
                                base.join(category.subfolder.trim())
                            } else {
                                base
                            };
                            pending.folder_text = folder.display().to_string();
                        }
                    }
                    ui.label(
                        egui::RichText::new("Folder tujuan").small().color(theme::TEXT_DIM),
                    );
                    ui.horizontal(|ui| {
                        let width = (ui.available_width() - 92.0).max(160.0);
                        let response = ui.add_sized(
                            [width, 28.0],
                            egui::TextEdit::singleline(&mut pending.folder_text),
                        );
                        if response.changed() {
                            pending.folder_custom = true;
                        }
                        if ui.button("Pilih folder").clicked() {
                            pick_folder = true;
                        }
                    });
                    let folder_error = if pending.folder_text.trim().is_empty() {
                        Some("folder tujuan kosong".to_string())
                    } else if !std::path::Path::new(pending.folder_text.trim()).is_absolute() {
                        Some("folder tujuan harus path absolut, mis. C:\\Users\\...\\Downloads".to_string())
                    } else {
                        None
                    };
                    if let Some(error) = &folder_error {
                        ui.label(egui::RichText::new(error).small().color(theme::WARN));
                    }
                    if let Some(error) = &pending.error {
                        ui.label(egui::RichText::new(error).small().color(theme::WARN));
                    }
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&pending.source_url)
                                .small()
                                .color(theme::TEXT_DIM),
                        )
                        .truncate()
                        .halign(egui::Align::Min),
                    )
                    .on_hover_text(&pending.source_url);
                    if queued > 1 {
                        ui.label(
                            egui::RichText::new(format!(
                                "Ada {} unduhan lain menunggu sesudah ini.",
                                queued - 1
                            ))
                            .small()
                            .color(theme::TEXT_DIM),
                        );
                    }
                    ui.add_space(4.0);
                    let can_start = name_error.is_none() && folder_error.is_none();
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(can_start, egui::Button::new("Unduh sekarang"))
                            .clicked()
                        {
                            action = Some("start");
                        }
                        if ui
                            .add_enabled(can_start, egui::Button::new("Nanti"))
                            .on_hover_text(
                                "Masuk antrean panel Unduhan dalam keadaan dijeda; tekan Mulai di sana.",
                            )
                            .clicked()
                        {
                            action = Some("later");
                        }
                        if ui.button("Batal").clicked() {
                            action = Some("cancel");
                        }
                    });
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(
                                "Tanpa jawaban dalam 5 menit unduhan dibatalkan dan dicatat. Matikan dialog ini di Pengaturan > Unduhan.",
                            )
                            .small()
                            .color(theme::TEXT_DIM),
                        )
                        .wrap(),
                    );
                });
                });
            });
        });
        if pick_folder {
            match self
                .engine
                .as_ref()
                .map(|engine| engine.pick_download_folder("Pilih folder tujuan unduhan"))
            {
                Some(Ok(Some(folder))) => {
                    if let Some(pending) = self.download_queue.first_mut() {
                        pending.folder_text = folder;
                        pending.folder_custom = true;
                        pending.error = None;
                    }
                }
                Some(Ok(None)) => {}
                Some(Err(error)) => {
                    if let Some(pending) = self.download_queue.first_mut() {
                        pending.error = Some(format!(
                            "Dialog folder gagal: {error} Edit kolom folder manual."
                        ));
                    }
                    self.log_line(format!("Dialog pilih folder unduhan gagal: {error}"));
                }
                None => {
                    if let Some(pending) = self.download_queue.first_mut() {
                        pending.error =
                            Some("Mesin web belum siap; edit kolom folder manual.".to_string());
                    }
                }
            }
        }
        if let Some(action) = action {
            self.answer_download_dialog(action);
        }
    }

    /// Strip notifikasi unduhan di bawah konten (5.2): panel
    /// bawah mengecilkan bounds WebView2 sebentar supaya kartu
    /// tidak tertutup HWND halaman (airspace), pojok kanan,
    /// maks 3 tampil, hilang otomatis. Toolbar tersembunyi
    /// tidak dipaksa tampil oleh notifikasi.
    fn download_notifications_strip(&mut self, ui: &mut egui::Ui) {
        let now = Instant::now();
        self.download_notifications.retain(|n| n.expires > now);
        if self.download_notifications.is_empty() {
            return;
        }
        let shown: Vec<DownloadNotification> = self
            .download_notifications
            .iter()
            .take(2)
            .map(|n| DownloadNotification {
                id: n.id,
                download_id: n.download_id,
                title: n.title.clone(),
                body: n.body.clone(),
                target_path: n.target_path.clone(),
                finished: n.finished,
                expires: n.expires,
            })
            .collect();
        let mut close_id: Option<u64> = None;
        let mut open_path: Option<String> = None;
        let mut open_panel = false;
        ui.horizontal(|ui| {
            // Dorong kartu ke pojok kanan.
            let (card_width, _) = download_notification_geometry(ui.available_width(), shown.len());
            ui.add_space((ui.available_width() - card_width - 12.0).max(0.0));
            ui.vertical(|ui| {
                ui.set_width(card_width);
                for note in &shown {
                    theme::glass_card()
                        .inner_margin(egui::Margin::same(12))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(card_width - 24.0);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(&note.title)
                                            .strong()
                                            .color(theme::TEXT),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("Tutup").clicked() {
                                                close_id = Some(note.id);
                                            }
                                        },
                                    );
                                });
                                // Progres ringkas unduhan berjalan.
                                let mut body = note.body.clone();
                                if !note.finished {
                                    if let Some(record) =
                                        self.downloads.iter().find(|d| d.id == note.download_id)
                                    {
                                        if record.status == DownloadStatus::Running {
                                            body = format!(
                                                "{} — {}",
                                                record.file_name,
                                                download_progress_text(
                                                    record.received_bytes,
                                                    record.total_bytes,
                                                    None,
                                                )
                                            );
                                        }
                                    }
                                }
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(body).small().color(theme::TEXT_DIM),
                                    )
                                    .truncate()
                                    .halign(egui::Align::Min),
                                )
                                .on_hover_text(&note.body);
                                ui.horizontal_wrapped(|ui| {
                                    if note.finished && !note.target_path.is_empty() {
                                        if ui.small_button("Buka berkas").clicked() {
                                            open_path = Some(note.target_path.clone());
                                        }
                                        if ui.small_button("Buka folder").clicked() {
                                            open_path = Some(
                                                std::path::Path::new(&note.target_path)
                                                    .parent()
                                                    .map(|p| p.display().to_string())
                                                    .unwrap_or_else(|| note.target_path.clone()),
                                            );
                                        }
                                    } else if ui.small_button("Lihat unduhan").clicked() {
                                        open_panel = true;
                                    }
                                });
                            });
                        });
                    ui.add_space(4.0);
                }
            });
        });
        if let Some(id) = close_id {
            self.download_notifications.retain(|n| n.id != id);
        }
        if open_panel {
            self.panel = Panel::Downloads;
        }
        if let Some(path) = open_path {
            if let Err(error) = crate::web::open_external(&path) {
                self.log_line(format!("Gagal membuka {path}: {error}"));
            }
        }
    }

    /// Kategori Pengaturan Unduhan (5.2): toggle dialog +
    /// pisah folder, daftar kategori IDM bisa diedit.
    /// Layout 3.1.4: dua kolom setinggi penuh, sempit bertumpuk.
    fn downloads_section(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        match split_columns(width, 0.38, 300.0) {
            Some((left, right)) => {
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(left, height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| self.download_settings_controls(ui, left, height),
                    );
                    ui.add_space(SETTINGS_GAP);
                    ui.allocate_ui_with_layout(
                        egui::vec2(right, height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| self.download_categories_card(ui, right, height),
                    );
                });
            }
            None => {
                egui::ScrollArea::vertical()
                    .id_salt("settings-downloads-scroll")
                    .auto_shrink([false, false])
                    .max_height(height)
                    .show(ui, |ui| {
                        ui.set_width(width);
                        self.download_settings_controls(ui, width, 300.0);
                        ui.add_space(SETTINGS_GAP);
                        self.download_categories_card(ui, width, 520.0);
                    });
            }
        }
    }

    fn download_settings_controls(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        settings_card().show(ui, |ui| {
            ui.set_width((width - SETTINGS_CARD_PADDING * 2.0).max(160.0));
            ui.set_min_height((height - SETTINGS_CARD_PADDING * 2.0).max(120.0));
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(egui::RichText::new("Unduhan").strong().size(17.0));
            if ui
                .checkbox(
                    &mut self.config.download_ask_before,
                    "Tanya sebelum mengunduh (dialog gaya IDM)",
                )
                .changed()
            {
                self.save_config();
                self.log_line(format!(
                    "Dialog sebelum unduh {}.",
                    if self.config.download_ask_before {
                        "dinyalakan"
                    } else {
                        "dimatikan; unduhan langsung ke folder kategorinya"
                    }
                ));
            }
            if ui
                .checkbox(
                    &mut self.config.download_split_folders,
                    "Pisah folder per kategori jenis berkas",
                )
                .changed()
            {
                self.save_config();
            }
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!(
                        "Folder dasar: {}. Kategori menentukan subfoldernya; General langsung di folder dasar. Folder dibuat otomatis saat dibutuhkan.",
                        user_downloads_dir().display()
                    ))
                    .small()
                    .color(theme::TEXT_DIM),
                )
                .wrap(),
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "\"Nanti\" di dialog memasukkan unduhan ke antrean panel Unduhan dalam keadaan dijeda; tekan Mulai di sana. Nama bentrok diberi akhiran (1), (2), tidak menimpa.",
                    )
                    .small()
                    .color(theme::TEXT_DIM),
                )
                .wrap(),
            );
            if ui.button("Buka panel Unduhan").clicked() {
                self.panel = Panel::Downloads;
            }
            if ui.button("Reset kategori ke bawaan IDM").clicked() {
                self.config.download_categories = default_download_categories();
                self.resync_download_ext_texts();
                self.save_config();
                self.log_line("Kategori unduhan direset ke bawaan IDM.".to_string());
            }
        });
    }

    fn download_categories_card(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        settings_card().show(ui, |ui| {
            ui.set_width((width - SETTINGS_CARD_PADDING * 2.0).max(160.0));
            ui.set_min_height((height - SETTINGS_CARD_PADDING * 2.0).max(120.0));
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(egui::RichText::new("Kategori, ekstensi, folder").strong());
            let errors = validate_categories(&self.config.download_categories);
            for error in &errors {
                ui.label(egui::RichText::new(error).small().color(theme::WARN));
            }
            if !errors.is_empty() {
                ui.label(
                    egui::RichText::new(
                        "Perubahan tidak sah belum disimpan; unduhan memakai kategori bawaan sampai diperbaiki.",
                    )
                    .small()
                    .color(theme::TEXT_DIM),
                );
            }
            let list_height = (height - 150.0).max(160.0);
            let mut remove_index: Option<usize> = None;
            let mut changed = false;
            // Buffer teks ekstensi sejajar daftar kategori.
            if self.download_ext_texts.len() != self.config.download_categories.len() {
                self.resync_download_ext_texts();
            }
            egui::ScrollArea::vertical()
                .id_salt("download-categories")
                .auto_shrink([false, false])
                .max_height(list_height)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let count = self.config.download_categories.len();
                    for index in 0..count {
                        ui.horizontal(|ui| {
                            let name_width = (ui.available_width() - 76.0).clamp(120.0, 220.0);
                            if ui
                                .add_sized(
                                    [name_width, 26.0],
                                    egui::TextEdit::singleline(
                                        &mut self.config.download_categories[index].name,
                                    )
                                    .hint_text("Nama kategori"),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                            if count > 1 && ui.small_button("Hapus").clicked() {
                                remove_index = Some(index);
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Ekstensi").small().color(theme::TEXT_DIM),
                            );
                            let ext_width = (ui.available_width() - 70.0).max(140.0);
                            if ui
                                .add_sized(
                                    [ext_width, 26.0],
                                    egui::TextEdit::singleline(
                                        &mut self.download_ext_texts[index],
                                    )
                                    .hint_text("zip rar 7z (kosong = sisanya)"),
                                )
                                .changed()
                            {
                                self.config.download_categories[index].extensions =
                                    parse_extensions(&self.download_ext_texts[index].clone());
                                changed = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Subfolder").small().color(theme::TEXT_DIM),
                            );
                            let sub_width = (ui.available_width() - 78.0).max(140.0);
                            if ui
                                .add_sized(
                                    [sub_width, 26.0],
                                    egui::TextEdit::singleline(
                                        &mut self.config.download_categories[index].subfolder,
                                    )
                                    .hint_text("kosong = Downloads langsung"),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                        });
                        ui.separator();
                    }
                });
            if ui.button("Tambah kategori").clicked() {
                self.config.download_categories.push(DownloadCategory {
                    name: "Kategori baru".to_string(),
                    extensions: Vec::new(),
                    subfolder: "Kategori baru".to_string(),
                });
                self.resync_download_ext_texts();
                changed = true;
            }
            if let Some(index) = remove_index {
                let removed = self.config.download_categories.remove(index);
                self.resync_download_ext_texts();
                changed = true;
                self.log_line(format!("Kategori unduhan \"{}\" dihapus.", removed.name));
            }
            if changed {
                self.save_download_categories_if_valid();
            }
        });
    }

    fn downloads_panel(&mut self, ui: &mut egui::Ui) {
        self.daily_panel_frame(ui, "Unduhan", |app, ui, list_height| {
            if app.downloads.is_empty() {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "Belum ada unduhan. Berkas yang kamu unduh dari halaman akan muncul di sini dengan progresnya.",
                        )
                        .color(theme::TEXT_DIM),
                    )
                    .wrap(),
                );
                return;
            }
            let rows = app.downloads.clone();
            let mut action: Option<(u64, &'static str)> = None;
            let mut open_path: Option<String> = None;
            let mut remove_id: Option<u64> = None;
            egui::ScrollArea::vertical()
                .id_salt("download-list")
                .max_height(list_height.max(120.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for record in &rows {
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(16.0, 16.0),
                                egui::Sense::hover(),
                            );
                            draw_download(
                                ui.painter(),
                                rect,
                                if record.status == DownloadStatus::Running {
                                    theme::ACCENT
                                } else {
                                    theme::TEXT_DIM
                                },
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&record.file_name)
                                        .strong()
                                        .color(theme::TEXT),
                                )
                                .truncate()
                                .halign(egui::Align::Min),
                            );
                            if record.private {
                                ui.label(
                                    egui::RichText::new("Privat — tidak dicatat")
                                        .small()
                                        .strong()
                                        .color(theme::ACCENT),
                                );
                            }
                            ui.label(
                                egui::RichText::new(record.status.label())
                                    .small()
                                    .color(
                                        if record.status == DownloadStatus::Interrupted {
                                            theme::WARN
                                        } else {
                                            theme::TEXT_DIM
                                        },
                                    ),
                            );
                        });
                        if record.status.is_active() {
                            let speed = app
                                .download_speeds
                                .get(&record.id)
                                .and_then(|(_, _, speed)| *speed);
                            if let Some(percent) =
                                download_percent(record.received_bytes, record.total_bytes)
                            {
                                ui.add(
                                    egui::ProgressBar::new(percent as f32 / 100.0)
                                        .desired_width(ui.available_width()),
                                );
                            }
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(download_progress_text(
                                        record.received_bytes,
                                        record.total_bytes,
                                        speed,
                                    ))
                                    .small()
                                    .color(theme::TEXT_DIM),
                                )
                                .truncate()
                                .halign(egui::Align::Min),
                            );
                        } else {
                            let size = record
                                .total_bytes
                                .map(format_bytes)
                                .unwrap_or_else(|| format_bytes(record.received_bytes));
                            let mut detail = size;
                            if !record.interrupt_reason.is_empty()
                                && record.status != DownloadStatus::Completed
                            {
                                detail.push_str(&format!(" — {}", record.interrupt_reason));
                            }
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(detail)
                                        .small()
                                        .color(theme::TEXT_DIM),
                                )
                                .truncate()
                                .halign(egui::Align::Min),
                            );
                        }
                        {
                            let folder = std::path::Path::new(&record.target_path)
                                .parent()
                                .map(|p| p.display().to_string())
                                .unwrap_or_default();
                            let category = if record.category.is_empty() {
                                "General"
                            } else {
                                &record.category
                            };
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!("{category} — {folder}"))
                                        .small()
                                        .color(theme::TEXT_DIM),
                                )
                                .truncate()
                                .halign(egui::Align::Min),
                            );
                        }
                        if !record.private && !record.source_url.is_empty() {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&record.source_url)
                                        .small()
                                        .color(theme::TEXT_DIM),
                                )
                                .truncate()
                                .halign(egui::Align::Min),
                            );
                        }
                        ui.horizontal_wrapped(|ui| {
                            match record.status {
                                DownloadStatus::Running => {
                                    if ui.small_button("Jeda").clicked() {
                                        action = Some((record.id, "pause"));
                                    }
                                    if ui.small_button("Batal").clicked() {
                                        action = Some((record.id, "cancel"));
                                    }
                                }
                                DownloadStatus::Queued => {
                                    if record.id != 0 && ui.small_button("Mulai").clicked() {
                                        action = Some((record.id, "resume"));
                                    }
                                    if record.id != 0 && ui.small_button("Batal").clicked() {
                                        action = Some((record.id, "cancel"));
                                    }
                                }
                                DownloadStatus::Paused | DownloadStatus::Interrupted => {
                                    if record.id != 0
                                        && ui.small_button("Lanjut").clicked()
                                    {
                                        action = Some((record.id, "resume"));
                                    }
                                    if record.id != 0
                                        && ui.small_button("Batal").clicked()
                                    {
                                        action = Some((record.id, "cancel"));
                                    }
                                }
                                _ => {}
                            }
                            if record.status == DownloadStatus::Completed
                                && ui.small_button("Buka berkas").clicked()
                            {
                                open_path = Some(record.target_path.clone());
                            }
                            if ui.small_button("Buka folder").clicked() {
                                let folder = std::path::Path::new(&record.target_path)
                                    .parent()
                                    .map(|p| p.display().to_string())
                                    .unwrap_or_else(|| record.target_path.clone());
                                open_path = Some(folder);
                            }
                            if !record.status.is_active()
                                && ui.small_button("Hapus dari daftar").clicked()
                            {
                                remove_id = Some(record.id);
                            }
                        });
                        ui.separator();
                    }
                });
            if let Some((download_id, kind)) = action {
                let result = match (app.engine.as_ref(), kind) {
                    (Some(engine), "pause") => engine.download_pause(download_id),
                    (Some(engine), "resume") => engine.download_resume(download_id),
                    (Some(engine), "cancel") => engine.download_cancel(download_id),
                    _ => Err("mesin web belum siap".to_string()),
                };
                match result {
                    Ok(()) => {
                        if kind == "resume" {
                            if let Some(record) =
                                app.downloads.iter_mut().find(|d| d.id == download_id)
                            {
                                record.status = DownloadStatus::Running;
                            }
                        }
                        app.log_line(format!(
                            "Unduhan {} atas permintaan pengguna.",
                            match kind {
                                "pause" => "dijeda",
                                "resume" => "dimulai/dilanjutkan",
                                _ => "dibatalkan",
                            }
                        ))
                    }
                    Err(error) => {
                        app.log_line(format!("Kontrol unduhan gagal: {error}"));
                    }
                }
            }
            if let Some(path) = open_path {
                if let Err(error) = crate::web::open_external(&path) {
                    app.log_line(format!("Gagal membuka {path}: {error}"));
                }
            }
            if let Some(download_id) = remove_id {
                app.downloads.retain(|record| record.id != download_id);
                app.save_downloads();
                app.log_line("Satu unduhan dihapus dari daftar (berkas tidak dihapus).".to_string());
            }
        });
    }

    /// Bar find-in-page di bawah toolbar (Ctrl+F).
    fn find_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Cari").color(theme::TEXT_DIM));
            let find_width = (ui.available_width() - 190.0).clamp(140.0, 280.0);
            let response = ui.add_sized(
                [find_width, 26.0],
                egui::TextEdit::singleline(&mut self.find_text).hint_text("Kata di halaman ini"),
            );
            if self.focus_find {
                response.request_focus();
                self.focus_find = false;
            }
            if response.changed() {
                self.run_find_start();
            }
            let enter = response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let shift = ui.input(|i| i.modifiers.shift);
            if enter {
                if shift {
                    self.find_step(true);
                } else if self.find_text.trim().is_empty() {
                    self.run_find_start();
                } else {
                    self.find_step(false);
                }
            }
            let label = if self.find_text.trim().is_empty() {
                String::new()
            } else if let Some(error) = &self.find_error {
                error.clone()
            } else {
                find_count_label(self.find_active, self.find_count)
            };
            ui.label(egui::RichText::new(label).small().color(theme::TEXT_DIM));
            if icon_button(
                ui,
                24.0,
                true,
                "Hasil sebelumnya (Shift+Enter)",
                draw_chevron_left,
            ) {
                self.find_step(true);
            }
            if icon_button(
                ui,
                24.0,
                true,
                "Hasil berikutnya (Enter)",
                draw_chevron_right,
            ) {
                self.find_step(false);
            }
            if icon_button(ui, 24.0, true, "Tutup cari (Esc)", draw_x) {
                self.close_find();
                if let Some(tab) = self.tabs.get(self.active) {
                    if let Some(view) = tab.view.as_ref() {
                        view.focus();
                    }
                }
            }
            if response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.close_find();
                if let Some(tab) = self.tabs.get(self.active) {
                    if let Some(view) = tab.view.as_ref() {
                        view.focus();
                    }
                }
            }
        });
    }

    fn adblock_panel(&mut self, ui: &mut egui::Ui) {
        let (host, blocked, is_new_tab, scriptlet_names, private) = self
            .tabs
            .get(self.active)
            .map(|t| {
                (
                    host_of(&t.url),
                    t.blocked_count,
                    t.is_new_tab(),
                    t.scriptlet_names.clone(),
                    t.private,
                )
            })
            .unwrap_or_default();
        ui.add_space(14.0);
        ui.horizontal_top(|ui| {
            ui.add_space(16.0);
            theme::glass_card().show(ui, |ui| {
              ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 64.0).clamp(260.0, 420.0));
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(20.0, 24.0), egui::Sense::hover());
                    draw_shield(ui.painter(), rect.shrink2(egui::vec2(3.0, 3.0)), theme::ACCENT);
                    ui.label(egui::RichText::new("Adblock").strong().size(18.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Tutup").clicked() {
                            self.panel = Panel::None;
                        }
                    });
                });
                if is_new_tab || host.is_empty() {
                    ui.label(
                        egui::RichText::new("Buka situs dulu untuk melihat status adblock-nya.")
                            .color(theme::TEXT_DIM),
                    );
                } else {
                    ui.label(
                        egui::RichText::new(&host)
                            .strong()
                            .color(theme::TEXT),
                    );
                    let status = if !self.config.adblock_enabled {
                        "Mati secara global (nyalakan di Pengaturan).".to_string()
                    } else if self.filter_busy {
                        "Menyiapkan daftar filter…".to_string()
                    } else if let Some(error) = &self.filter_error {
                        format!("Belum aktif: {error}")
                    } else if !self.adblock.has_engine() {
                        "Mesin belum siap.".to_string()
                    } else if self.adblock.site_enabled(&host) {
                        format!("Aktif — {blocked} request diblokir di halaman ini.")
                    } else {
                        "Mati untuk situs ini (whitelist).".to_string()
                    };
                    ui.label(egui::RichText::new(status).color(theme::TEXT_DIM));
                    // Status scriptlet halaman ini (milestone 3).
                    let scriptlet_status = if !self.config.adblock_enabled
                        || !self.adblock.site_enabled(&host)
                    {
                        "Scriptlet: tidak disuntik (adblock mati untuk situs ini)."
                            .to_string()
                    } else if self.adblock.scriptlet_count() == 0 {
                        "Scriptlet: sumber daya belum terunduh/gagal — lihat Pengaturan."
                            .to_string()
                    } else if scriptlet_names.is_empty() {
                        "Scriptlet: aktif, tidak ada yang cocok untuk halaman ini."
                            .to_string()
                    } else {
                        format!(
                            "Scriptlet: {} diterapkan ({})",
                            scriptlet_names.len(),
                            scriptlet_names.join(", ")
                        )
                    };
                    ui.label(
                        egui::RichText::new(scriptlet_status)
                            .small()
                            .color(theme::TEXT_DIM),
                    );
                    // Diagnosis jujur: daftar uBO / sumber
                    // scriptlet yang mati/gagal/basi disebut,
                    // karena itu sebab scriptlet tidak cocok.
                    let problem_sources: Vec<String> = self
                        .filter_statuses
                        .iter()
                        .filter(|st| {
                            (st.id.starts_with("ubo-")
                                || SCRIPTLET_SOURCES.iter().any(|d| d.id == st.id))
                                && !matches!(st.state, ListState::Active)
                        })
                        .map(|st| {
                            let state = match &st.state {
                                ListState::Disabled => "mati".to_string(),
                                ListState::Failed(_) => "gagal unduh".to_string(),
                                ListState::Stale(_) => "basi (unduhan gagal)".to_string(),
                                ListState::Downloading => "mengunduh".to_string(),
                                _ => "belum siap".to_string(),
                            };
                            format!(
                                "{} ({state})",
                                LISTS
                                    .iter()
                                    .chain(SCRIPTLET_SOURCES.iter())
                                    .find(|d| d.id == st.id)
                                    .map(|d| d.name)
                                    .unwrap_or(&st.id)
                            )
                        })
                        .collect();
                    if !problem_sources.is_empty() {
                        ui.label(
                            egui::RichText::new(format!(
                                "Sumber bermasalah: {}. Nyalakan/perbarui di Pengaturan > Adblock, lalu muat ulang halaman.",
                                problem_sources.join(", ")
                            ))
                            .small()
                            .color(theme::TEXT_DIM),
                        );
                    }
                    ui.add_space(6.0);
                    let mut site_on = self.adblock.site_enabled(&host);
                    // Whitelist menyimpan host persisten: di tab
                    // privat dinonaktifkan agar host privat tidak
                    // tercatat.
                    let toggle_enabled = self.config.adblock_enabled && !private;
                    if ui
                        .add_enabled(
                            toggle_enabled,
                            egui::Checkbox::new(&mut site_on, "Adblock untuk situs ini"),
                        )
                        .changed()
                    {
                        if site_on {
                            self.config
                                .adblock_whitelist
                                .retain(|w| !host_matches(&host, w));
                            self.log_line(format!("Adblock dinyalakan untuk {host}."));
                        } else if !self
                            .config
                            .adblock_whitelist
                            .iter()
                            .any(|w| host_matches(&host, w))
                        {
                            self.config.adblock_whitelist.push(host.clone());
                            self.log_line(format!("Adblock dimatikan untuk {host} (whitelist)."));
                        }
                        self.adblock
                            .set_whitelist(self.config.adblock_whitelist.clone());
                        self.save_config();
                    }
                    ui.label(
                        egui::RichText::new(if private {
                            "Tab privat: whitelist dan element picker dinonaktifkan agar host privat tidak tersimpan. Adblock tetap aktif."
                        } else {
                            "Perubahan berlaku setelah halaman dimuat ulang."
                        })
                        .small()
                        .color(theme::TEXT_DIM),
                    );
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                self.adblock.site_enabled(&host) && !private,
                                egui::Button::new("Sembunyikan elemen"),
                            )
                            .clicked()
                        {
                            self.panel = Panel::None;
                            if let Some(view) = self.tabs[self.active].view.as_ref() {
                                view.start_picker();
                                view.focus();
                            }
                            self.log_line(format!(
                                "Element picker dimulai di {host}: klik elemen yang mau disembunyikan."
                            ));
                        }
                        if ui.button("Muat ulang halaman").clicked() {
                            if let Some(view) = self.tabs[self.active].view.as_ref() {
                                view.reload();
                            }
                            self.panel = Panel::None;
                        }
                        if ui.button("Pengaturan adblock").clicked() {
                            self.settings_category = SettingsCategory::Adblock;
                            self.panel = Panel::Settings;
                        }
                        if ui
                            .add_enabled(!private, egui::Button::new("Hapus data situs ini"))
                            .clicked()
                        {
                            match crate::web::clear_site_action(
                                self.clear_site_armed.as_deref(),
                                &host,
                                private,
                            ) {
                                crate::web::ClearSiteAction::Arm => {
                                    self.clear_site_armed = Some(host.clone());
                                }
                                crate::web::ClearSiteAction::Execute => {
                                    self.clear_site_armed = None;
                                    if let Some(view) = self.tabs[self.active].view.as_ref() {
                                        view.clear_site_data(&host, &self.tx, &self.ctx);
                                    }
                                    self.panel = Panel::None;
                                }
                                crate::web::ClearSiteAction::Blocked => {}
                            }
                        }
                    });
                    if self.clear_site_armed.as_deref() == Some(host.as_str()) && !private {
                        ui.label(
                            egui::RichText::new(format!(
                                "Hapus cookie + storage lokal {host} (termasuk domain induknya)? Kamu akan logout dari situs ini. Situs lain tidak disentuh."
                            ))
                            .small()
                            .color(theme::TEXT_DIM),
                        );
                        ui.horizontal(|ui| {
                            if ui.button("Ya, hapus & muat ulang").clicked() {
                                self.clear_site_armed = None;
                                if let Some(view) = self.tabs[self.active].view.as_ref() {
                                    view.clear_site_data(&host, &self.tx, &self.ctx);
                                }
                                self.panel = Panel::None;
                            }
                            if ui.button("Batal").clicked() {
                                self.clear_site_armed = None;
                            }
                        });
                    }
                }
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "Iklan first-party seperti Spotify/YouTube adalah kucing-kucingan; tidak ada jaminan 100%.",
                        )
                        .small()
                        .color(theme::TEXT_DIM),
                    )
                    .wrap(),
                );
              });
            });
        });
    }

    /// Bagian Adblock di Pengaturan: toggle global, status daftar
    /// filter, tombol perbarui, log diblokir, atribusi lisensi.
    fn adblock_section(&mut self, ui: &mut egui::Ui, card_width: f32, height: f32) {
        settings_card().show(ui, |ui| {
            ui.set_width((card_width - SETTINGS_CARD_PADDING * 2.0).max(200.0));
            ui.set_min_height((height - SETTINGS_CARD_PADDING * 2.0).max(120.0));
            ui.label(egui::RichText::new("Adblock").strong());
            let mut enabled = self.config.adblock_enabled;
            if ui
                .checkbox(&mut enabled, "Aktifkan adblock")
                .changed()
            {
                self.config.adblock_enabled = enabled;
                self.adblock.set_enabled(enabled);
                self.save_config();
                self.log_line(format!(
                    "Adblock global: {}.",
                    if enabled { "menyala" } else { "mati" }
                ));
            }
            let mut block_popups = self.config.block_ad_popups;
            if ui
                .checkbox(&mut block_popups, "Blokir popup iklan (popunder)")
                .changed()
            {
                self.config.block_ad_popups = block_popups;
                self.adblock.set_popup_block_enabled(block_popups);
                self.save_config();
                self.log_line(format!(
                    "Pemblokir popup iklan: {}.",
                    if block_popups { "menyala" } else { "mati" }
                ));
            }
            ui.label(
                egui::RichText::new(
                    "Popup about:blank, popup tanpa klik, dan tab popup yang berpindah sendiri ke situs lain (mis. Shopee afiliasi) diblokir dan dihitung perisai. Tautan hasil klik, login OAuth, dan situs whitelist tetap jalan.",
                )
                .small()
                .color(theme::TEXT_DIM),
            );
            let total_rules: usize = self.filter_statuses.iter().map(|s| s.rule_count).sum();
            let summary = if self.filter_busy {
                "Menyiapkan daftar filter dan scriptlet…".to_string()
            } else if self.adblock.has_engine() {
                let scriptlet = if self.adblock.scriptlet_count() > 0 {
                    format!(
                        "Scriptlet aktif: {} sumber daya.",
                        self.adblock.scriptlet_count()
                    )
                } else {
                    "Scriptlet belum aktif (sumber daya belum terunduh/gagal)."
                        .to_string()
                };
                format!(
                    "Aktif: {total_rules} aturan dari {} daftar. {scriptlet} \
                     Sesi ini {} request diblokir.",
                    self.filter_statuses
                        .iter()
                        .filter(|s| {
                            LISTS.iter().any(|def| def.id == s.id)
                                && matches!(s.state, ListState::Active | ListState::Stale(_))
                        })
                        .count(),
                    self.blocked_total_session
                )
            } else {
                "Belum aktif.".to_string()
            };
            ui.label(egui::RichText::new(summary).small().color(theme::TEXT_DIM));
            if let Some(error) = &self.filter_error {
                ui.label(egui::RichText::new(error).small().color(theme::WARN));
            }
            ui.add_space(6.0);
            // Status per daftar + sumber scriptlet: tabel lebar
            // kolom terkunci (toggle | nama | status | jumlah |
            // tanggal) di kartu lebar, entri bertumpuk di sempit.
            let inner_width = (card_width - SETTINGS_CARD_PADDING * 2.0).max(200.0);
            let defs: Vec<&ListDef> = LISTS.iter().chain(SCRIPTLET_SOURCES.iter()).collect();
            match filter_table_columns(inner_width) {
                Some((name_w, status_w, count_w, date_w)) => {
                    ui.horizontal(|ui| {
                        ui.add_space(28.0);
                        ui.allocate_ui_with_layout(
                            egui::vec2(name_w, 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.label(
                                    egui::RichText::new("Nama")
                                        .small()
                                        .strong()
                                        .color(theme::TEXT_DIM),
                                );
                            },
                        );
                        ui.add_space(10.0);
                        for (title, width) in
                            [("Status", status_w), ("Jumlah", count_w), ("Diperbarui", date_w)]
                        {
                            ui.allocate_ui_with_layout(
                                egui::vec2(width, 0.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(title)
                                            .small()
                                            .strong()
                                            .color(theme::TEXT_DIM),
                                    );
                                },
                            );
                            ui.add_space(10.0);
                        }
                    });
                    ui.separator();
                    for def in &defs {
                        self.filter_table_row(ui, def, name_w, status_w, count_w, date_w);
                        ui.add_space(3.0);
                    }
                }
                None => {
                    for def in &defs {
                        self.filter_entry(ui, def);
                        ui.add_space(4.0);
                    }
                }
            }
            ui.add_space(6.0);
            // Kontrol pembaruan + privasi dan aturan kustom
            // berdampingan di kartu lebar supaya scroll pendek.
            if inner_width >= 760.0 {
                let column_width = (inner_width - SETTINGS_GAP) / 2.0;
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(column_width);
                        self.adblock_controls_section(ui);
                    });
                    ui.add_space(SETTINGS_GAP);
                    ui.vertical(|ui| {
                        ui.set_width(column_width);
                        self.user_rules_section(ui);
                    });
                });
            } else {
                self.adblock_controls_section(ui);
                ui.add_space(6.0);
                self.user_rules_section(ui);
            }

            ui.label(
                egui::RichText::new(
                    "Daftar filter dan sumber daya scriptlet diunduh dari sumber resminya dan disimpan di folder data (filters\\). Tombol di atas memperbarui keduanya. Pembaruan otomatis terjadwal menyusul.",
                )
                .small()
                .color(theme::TEXT_DIM),
            );
            ui.add_space(8.0);
            // Log request diblokir: collapsible, state diingat.
            let mut copy_blocked_log = false;
            ui.horizontal(|ui| {
                let label = if self.config.blocked_log_open {
                    "–  Log request diblokir"
                } else {
                    "+  Log request diblokir"
                };
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new(label).strong())
                            .fill(egui::Color32::TRANSPARENT)
                            .stroke(egui::Stroke::NONE),
                    )
                    .clicked()
                {
                    self.config.blocked_log_open = !self.config.blocked_log_open;
                    self.save_config();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Bersihkan").clicked() {
                        self.blocked_log.clear();
                    }
                    if ui.button("Salin log").clicked() {
                        copy_blocked_log = true;
                    }
                });
            });
            if copy_blocked_log {
                let text = self.blocked_log.lines.join("\n");
                self.copy_log(ui.ctx(), "Log request diblokir", text, false);
            }
            if self.config.blocked_log_open {
                ui.label(
                    egui::RichText::new("300 baris terakhir; baris berulang digabung dengan hitungan ×N.")
                        .small()
                        .color(theme::TEXT_DIM),
                );
                egui::ScrollArea::vertical()
                    .id_salt("blocked-log-scroll")
                    .max_height(170.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        if self.blocked_log.lines.is_empty() {
                            ui.label(
                                egui::RichText::new("Belum ada request yang diblokir.")
                                    .small()
                                    .color(theme::TEXT_DIM),
                            );
                        }
                        for line in &self.blocked_log.lines {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(line)
                                        .monospace()
                                        .small()
                                        .color(theme::TEXT_DIM),
                                )
                                .selectable(true)
                                .wrap(),
                            );
                        }
                    });
            }
            ui.add_space(6.0);
            // Atribusi lisensi daftar filter + sumber scriptlet.
            let label = if self.attribution_expanded {
                "–  Atribusi & lisensi daftar filter dan scriptlet"
            } else {
                "+  Atribusi & lisensi daftar filter dan scriptlet"
            };
            if ui
                .add(
                    egui::Button::new(egui::RichText::new(label).small().color(theme::TEXT_DIM))
                        .fill(egui::Color32::TRANSPARENT)
                        .stroke(egui::Stroke::NONE),
                )
                .clicked()
            {
                self.attribution_expanded = !self.attribution_expanded;
            }
            if self.attribution_expanded {
                for def in LISTS.iter().chain(SCRIPTLET_SOURCES.iter()) {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!(
                                "{} — {} — lisensi {}\n{}",
                                def.name, def.attribution, def.license, def.url
                            ))
                            .small()
                            .color(theme::TEXT_DIM),
                        )
                        .selectable(true),
                    );
                }
                ui.label(
                    egui::RichText::new(
                        "Mesin adblock: adblock-rust dari Brave (MPL-2.0).                          Daftar filter dan scriptlet tidak dibundel; diunduh dari sumbernya.",
                    )
                    .small()
                    .color(theme::TEXT_DIM),
                );
            }
        });
    }

    /// Tombol perbarui + auto-update + privasi (kolom kiri
    /// sub-bagian Adblock di kartu lebar).
    fn adblock_controls_section(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let label = if self.filter_error.is_some() {
                "Coba lagi"
            } else {
                "Perbarui daftar filter"
            };
            if ui
                .add_enabled(!self.filter_busy, egui::Button::new(label))
                .clicked()
            {
                let ctx = ui.ctx().clone();
                self.start_filter_prepare(&ctx, true);
            }
            if self.filter_busy {
                ui.add(egui::Spinner::new().size(16.0));
            }
        });
        let mut auto_filters = self.config.filter_auto_update;
        if ui
            .checkbox(
                &mut auto_filters,
                "Perbarui daftar filter + scriptlet otomatis (bila >24 jam)",
            )
            .changed()
        {
            self.config.filter_auto_update = auto_filters;
            self.save_config();
            self.log_line(format!(
                "Pembaruan otomatis daftar filter: {}.",
                if auto_filters { "menyala" } else { "mati" }
            ));
            self.last_filter_schedule_check = Instant::now() - Duration::from_secs(61);
        }
        ui.label(
            egui::RichText::new(if self.config.filter_last_update_label.is_empty() {
                "Pembaruan daftar terakhir: belum tercatat.".to_string()
            } else {
                format!(
                    "Pembaruan daftar terakhir: {}.",
                    self.config.filter_last_update_label
                )
            })
            .small()
            .color(theme::TEXT_DIM),
        );
        ui.add_space(6.0);
        ui.label(egui::RichText::new("Privasi").strong());
        let mut strict = self.config.tracking_prevention_strict;
        if ui
            .checkbox(&mut strict, "Tracking prevention ketat")
            .changed()
        {
            self.config.tracking_prevention_strict = strict;
            self.save_config();
            match self
                .engine
                .as_ref()
                .map(|engine| engine.set_tracking_prevention(strict))
            {
                Some(Ok(())) => self.log_line(format!(
                    "Tracking prevention: {}.",
                    if strict { "ketat" } else { "seimbang (bawaan)" }
                )),
                Some(Err(e)) => self.log_line(format!("Tracking prevention gagal diterapkan: {e}")),
                None => self.log_line(
                    "Tracking prevention disimpan; berlaku saat mesin web siap.".to_string(),
                ),
            }
        }
        let mut strip_params = self.config.strip_tracking_params;
        if ui
            .checkbox(
                &mut strip_params,
                "Buang parameter pelacak URL (utm_*, fbclid, gclid, ...)",
            )
            .changed()
        {
            self.config.strip_tracking_params = strip_params;
            self.adblock
                .set_privacy(strip_params, self.config.block_third_party_cookies);
            self.save_config();
            self.log_line(format!(
                "Pembersihan parameter pelacak URL: {}.",
                if strip_params { "menyala" } else { "mati" }
            ));
        }
        let mut block_cookies = self.config.block_third_party_cookies;
        if ui
            .checkbox(
                &mut block_cookies,
                "Jangan kirim cookie pihak ketiga (bisa merusak login embed)",
            )
            .changed()
        {
            self.config.block_third_party_cookies = block_cookies;
            self.adblock
                .set_privacy(self.config.strip_tracking_params, block_cookies);
            self.save_config();
            self.log_line(format!(
                "Cookie pihak ketiga tidak dikirim: {}.",
                if block_cookies { "menyala" } else { "mati" }
            ));
        }
        ui.label(
            egui::RichText::new(
                "Situs yang adblock-nya dimatikan (whitelist perisai) juga bebas dari pembersihan parameter dan cookie di atas. Cookie pihak ketiga hanya tidak dikirim; mesin web tidak menyediakan pemblokiran penyimpanannya.",
            )
            .small()
            .color(theme::TEXT_DIM),
        );
    }

    /// Checkbox aktif/nonaktif satu daftar filter (persisten,
    /// mesin dimuat ulang tanpa restart).
    fn list_toggle(&mut self, ui: &mut egui::Ui, def: &ListDef) {
        let mut list_on = !self.config.disabled_lists.iter().any(|id| id == def.id);
        if ui
            .add_enabled(!self.filter_busy, egui::Checkbox::new(&mut list_on, ""))
            .on_hover_text("Aktifkan daftar ini")
            .changed()
        {
            if list_on {
                self.config.disabled_lists.retain(|id| id != def.id);
                self.log_line(format!("Daftar filter {} dinyalakan.", def.name));
            } else {
                self.config.disabled_lists.push(def.id.to_string());
                self.log_line(format!("Daftar filter {} dimatikan.", def.name));
            }
            self.save_config();
            let ctx = ui.ctx().clone();
            self.start_filter_prepare(&ctx, false);
        }
    }

    /// Satu baris tabel daftar filter: toggle | nama | status |
    /// jumlah | tanggal, lebar kolom terkunci sejajar.
    fn filter_table_row(
        &mut self,
        ui: &mut egui::Ui,
        def: &ListDef,
        name_w: f32,
        status_w: f32,
        count_w: f32,
        date_w: f32,
    ) {
        let status = self
            .filter_statuses
            .iter()
            .find(|s| s.id == def.id)
            .cloned();
        let (state_text, count_text, updated) = filter_status_texts(status.as_ref());
        let is_list = LISTS.iter().any(|d| d.id == def.id);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(28.0, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    if is_list {
                        self.list_toggle(ui, def);
                    }
                },
            );
            let name = if def.default_enabled {
                def.name.to_string()
            } else {
                format!("{} (bawaan mati)", def.name)
            };
            for (text, width, dim) in [
                (name, name_w, false),
                (state_text, status_w, true),
                (count_text, count_w, true),
                (updated, date_w, true),
            ] {
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(width);
                        let mut rich = egui::RichText::new(text).small();
                        if dim {
                            rich = rich.color(theme::TEXT_DIM);
                        }
                        ui.add(egui::Label::new(rich).wrap());
                    },
                );
                ui.add_space(10.0);
            }
        });
    }

    /// Satu entri daftar filter/sumber scriptlet di grid Adblock:
    /// baris nama (dengan toggle untuk daftar) + baris keterangan
    /// keadaan · jumlah aturan/sumber daya · tanggal diperbarui.
    fn filter_entry(&mut self, ui: &mut egui::Ui, def: &ListDef) {
        let status = self
            .filter_statuses
            .iter()
            .find(|s| s.id == def.id)
            .cloned();
        let is_list = LISTS.iter().any(|d| d.id == def.id);
        ui.horizontal_top(|ui| {
            if is_list {
                self.list_toggle(ui, def);
            } else {
                ui.add_space(24.0);
            }
            ui.add(
                egui::Label::new(
                    egui::RichText::new(if def.default_enabled {
                        def.name.to_string()
                    } else {
                        format!("{} (bawaan mati)", def.name)
                    })
                    .small(),
                )
                .wrap(),
            );
        });
        let (state_text, count_text, updated) = filter_status_texts(status.as_ref());
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!("{state_text} · {count_text} · {updated}"))
                        .small()
                        .color(theme::TEXT_DIM),
                )
                .wrap(),
            );
        });
    }

    /// Aturan kustom + aturan element picker (milestone 3.1):
    /// tambah dengan validasi, aktif/nonaktif, hapus; berlaku
    /// langsung dengan memuat ulang mesin tanpa restart.
    fn user_rules_section(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Aturan kustom & element picker").strong());
        ui.horizontal(|ui| {
            let input_width = (ui.available_width() - 132.0).clamp(180.0, 560.0);
            let response = ui.add_sized(
                [input_width, 28.0],
                egui::TextEdit::singleline(&mut self.custom_rule_input)
                    .hint_text("mis. ||iklan.example.com^ atau detik.com##.banner"),
            );
            let submit = ui.button("Tambah aturan").clicked()
                || (response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            if submit {
                match validate_custom_rule(&self.custom_rule_input) {
                    Ok(rule) => {
                        if self.config.custom_rules.iter().any(|r| r.rule == rule) {
                            self.custom_rule_error = Some("Aturan itu sudah ada.".to_string());
                            self.log_line(format!("Aturan kustom ditolak (sudah ada): {rule}"));
                        } else {
                            self.config.custom_rules.push(CustomRule {
                                rule: rule.clone(),
                                enabled: true,
                            });
                            self.custom_rule_input.clear();
                            self.custom_rule_error = None;
                            self.save_config();
                            self.log_line(format!("Aturan kustom ditambahkan: {rule}"));
                            let ctx = ui.ctx().clone();
                            self.start_filter_prepare(&ctx, false);
                        }
                    }
                    Err(reason) => {
                        self.custom_rule_error = Some(format!("Ditolak: {reason}"));
                        self.log_line(format!(
                            "Aturan kustom ditolak: {:?} — {reason}",
                            self.custom_rule_input.trim()
                        ));
                    }
                }
            }
        });
        if let Some(error) = &self.custom_rule_error {
            ui.label(egui::RichText::new(error).small().color(theme::WARN));
        }
        let label = if self.rules_expanded {
            "–  Daftar aturan pengguna"
        } else {
            "+  Daftar aturan pengguna"
        };
        if ui
            .add(
                egui::Button::new(egui::RichText::new(label).small().color(theme::TEXT_DIM))
                    .fill(egui::Color32::TRANSPARENT)
                    .stroke(egui::Stroke::NONE),
            )
            .clicked()
        {
            self.rules_expanded = !self.rules_expanded;
        }
        if !self.rules_expanded {
            ui.label(
                egui::RichText::new(format!(
                    "{} aturan kustom, {} aturan picker tersimpan.",
                    self.config.custom_rules.len(),
                    self.config.picker_rules.len()
                ))
                .small()
                .color(theme::TEXT_DIM),
            );
            return;
        }
        let mut reload_engine = false;
        let mut delete_custom: Option<usize> = None;
        for (index, rule) in self.config.custom_rules.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                if ui.checkbox(&mut rule.enabled, "").changed() {
                    reload_engine = true;
                }
                ui.add(
                    egui::Label::new(egui::RichText::new(&rule.rule).monospace().small())
                        .truncate(),
                );
                if ui.button("Hapus").clicked() {
                    delete_custom = Some(index);
                }
            });
        }
        if let Some(index) = delete_custom {
            let removed = self.config.custom_rules.remove(index);
            self.log_line(format!("Aturan kustom dihapus: {}", removed.rule));
            reload_engine = true;
        }
        let mut delete_picker: Option<usize> = None;
        for (index, rule) in self.config.picker_rules.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("picker").small().color(theme::TEXT_DIM));
                ui.add(egui::Label::new(egui::RichText::new(rule).monospace().small()).truncate());
                if ui.button("Hapus").clicked() {
                    delete_picker = Some(index);
                }
            });
        }
        if let Some(index) = delete_picker {
            let removed = self.config.picker_rules.remove(index);
            self.log_line(format!("Aturan picker dihapus: {removed}"));
            reload_engine = true;
        }
        if self.config.custom_rules.is_empty() && self.config.picker_rules.is_empty() {
            ui.label(
                egui::RichText::new(
                    "Belum ada aturan pengguna. Pakai tombol \"Sembunyikan elemen\" di panel perisai untuk membuat aturan picker.",
                )
                .small()
                .color(theme::TEXT_DIM),
            );
        }
        if reload_engine {
            self.save_config();
            let ctx = ui.ctx().clone();
            self.start_filter_prepare(&ctx, false);
        }
    }

    /// Keputusan izin "selalu" tersimpan, bisa dicabut.
    /// Daftar keputusan izin tersimpan; scroll internal setinggi
    /// `list_height` (keadaan kosong tetap di panel penuh).
    fn site_permissions_list(&mut self, ui: &mut egui::Ui, list_height: f32) {
        if self.config.site_permissions.is_empty() {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "Belum ada keputusan \"selalu\". Situs yang meminta kamera/mikrofon/lokasi/notifikasi akan ditanyakan dulu; pilihan \"selalu izinkan/tolak\" akan muncul di sini dan bisa dicabut.",
                    )
                    .small()
                    .color(theme::TEXT_DIM),
                )
                .wrap(),
            );
            return;
        }
        let mut revoke: Option<usize> = None;
        egui::ScrollArea::vertical()
            .id_salt("site-permissions-scroll")
            .auto_shrink([false, false])
            .max_height(list_height.max(60.0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for (index, permission) in self.config.site_permissions.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} — {}: {}",
                                permission.host,
                                permission_kind_label(permission.kind),
                                if permission.allow {
                                    "selalu izinkan"
                                } else {
                                    "selalu tolak"
                                }
                            ))
                            .small(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Cabut").clicked() {
                                revoke = Some(index);
                            }
                        });
                    });
                }
            });
        if let Some(index) = revoke {
            let removed = self.config.site_permissions.remove(index);
            self.adblock.set_site_permissions(
                self.config
                    .site_permissions
                    .iter()
                    .map(|p| (p.host.clone(), p.kind, p.allow))
                    .collect(),
            );
            self.save_config();
            self.log_line(format!(
                "Keputusan izin {} untuk {} dicabut; akan ditanyakan lagi.",
                permission_kind_label(removed.kind),
                removed.host
            ));
        }
    }

    /// Bagian Pembaruan: dua klik — Periksa pembaruan, lalu Unduh
    /// dan pasang — lengkap catatan rilis dan log pembaruan live.
    /// Nomor versi hanya tampil di bagian ini.
    fn update_section(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        match split_columns(width, 0.45, 320.0) {
            Some((left, right)) => {
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(left, height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| self.update_controls_card(ui, left, height),
                    );
                    ui.add_space(SETTINGS_GAP);
                    ui.allocate_ui_with_layout(
                        egui::vec2(right, height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| self.update_log_card(ui, right, height),
                    );
                });
            }
            None => {
                if height < 560.0 {
                    egui::ScrollArea::vertical()
                        .id_salt("settings-update-scroll")
                        .auto_shrink([false, false])
                        .max_height(height)
                        .show(ui, |ui| {
                            ui.set_width(width);
                            self.update_controls_card(ui, width, 0.0);
                            ui.add_space(SETTINGS_GAP);
                            self.update_log_card(ui, width, 260.0);
                        });
                } else {
                    let first = self.update_controls_card(ui, width, 0.0);
                    ui.add_space(SETTINGS_GAP);
                    let log_height = (height - SETTINGS_GAP - first).max(160.0);
                    self.update_log_card(ui, width, log_height);
                }
            }
        }
    }

    /// Kartu kontrol Pembaruan; catatan rilis mengembang mengisi
    /// sisa tinggi kartu. Mengembalikan tinggi kartu.
    fn update_controls_card(&mut self, ui: &mut egui::Ui, card_width: f32, height: f32) -> f32 {
        settings_card()
            .show(ui, |ui| {
                ui.set_width((card_width - SETTINGS_CARD_PADDING * 2.0).max(200.0));
                if height > 0.0 {
                    ui.set_min_height((height - SETTINGS_CARD_PADDING * 2.0).max(120.0));
                }
                ui.label(egui::RichText::new("Pembaruan").strong());
                ui.label(
                    egui::RichText::new(format!(
                        "Versi saat ini: {}",
                        updater::CURRENT_VERSION
                    ))
                    .small()
                    .color(theme::TEXT_DIM),
                );
                let mut auto = self.config.auto_update_check;
                if ui
                    .checkbox(&mut auto, "Periksa pembaruan otomatis saat aplikasi dibuka")
                    .changed()
                {
                    self.config.auto_update_check = auto;
                    self.save_config();
                    self.update_log_line(format!(
                        "Periksa pembaruan otomatis saat dibuka: {}.",
                        if auto { "menyala" } else { "mati" }
                    ));
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    // Klik pertama.
                    let check_enabled = !self.checking_update && !self.installing_update;
                    if ui
                        .add_enabled(check_enabled, egui::Button::new("Periksa pembaruan"))
                        .clicked()
                    {
                        let ctx = ui.ctx().clone();
                        self.start_update_check(&ctx, false);
                    }
                    // Klik kedua: hanya aktif bila ada versi lebih baru.
                    let install_enabled = self.update_available.is_some()
                        && !self.installing_update
                        && !self.checking_update;
                    if ui
                        .add_enabled(install_enabled, egui::Button::new("Unduh dan pasang"))
                        .clicked()
                    {
                        let ctx = ui.ctx().clone();
                        self.start_update_install(&ctx);
                    }
                    if self.checking_update {
                        ui.add(egui::Spinner::new().size(16.0));
                        ui.label(
                            egui::RichText::new("Memeriksa…").color(theme::TEXT_DIM),
                        );
                    } else if self.installing_update {
                        ui.add(egui::Spinner::new().size(16.0));
                        ui.label(
                            egui::RichText::new("Mengunduh dan memasang…")
                                .color(theme::TEXT_DIM),
                        );
                    }
                });
                if let Some((downloaded, total)) = self.update_progress {
                    let (fraction, text) = match total {
                        Some(total) if total > 0 => (
                            downloaded as f32 / total as f32,
                            format!(
                                "{:.2} / {:.2} MB",
                                downloaded as f64 / 1_048_576.0,
                                total as f64 / 1_048_576.0
                            ),
                        ),
                        _ => (
                            0.0,
                            format!("{:.2} MB", downloaded as f64 / 1_048_576.0),
                        ),
                    };
                    ui.add(
                        egui::ProgressBar::new(fraction)
                            .desired_width((card_width - SETTINGS_CARD_PADDING * 2.0).max(200.0))
                            .text(text),
                    );
                }
                if let Some(status) = &self.update_status {
                    ui.add(
                        egui::Label::new(egui::RichText::new(status).color(theme::ACCENT))
                            .wrap(),
                    );
                }
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "Unduhan diverifikasi SHA-256 sebelum dipasang. \
                             Tidak ada pembaruan diam-diam.",
                        )
                        .small()
                        .color(theme::TEXT_DIM),
                    )
                    .wrap(),
                );
                ui.add_space(8.0);
                // Catatan rilis menyerap sisa tinggi kartu.
                match self.update_available.clone() {
                    Some(release) => {
                        if let Some(body) =
                            release.body.as_deref().filter(|b| !b.trim().is_empty())
                        {
                            let label = if self.notes_expanded {
                                "–  Sembunyikan catatan rilis"
                            } else {
                                "+  Catatan rilis"
                            };
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(label)
                                            .small()
                                            .color(theme::TEXT_DIM),
                                    )
                                    .fill(egui::Color32::TRANSPARENT)
                                    .stroke(egui::Stroke::NONE),
                                )
                                .clicked()
                            {
                                self.notes_expanded = !self.notes_expanded;
                            }
                            if self.notes_expanded {
                                let notes_height = ui.available_height().max(80.0);
                                egui::ScrollArea::vertical()
                                    .id_salt("release-notes-scroll")
                                    .auto_shrink([false, false])
                                    .max_height(notes_height)
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(body)
                                                    .small()
                                                    .color(theme::TEXT_DIM),
                                            )
                                            .selectable(true)
                                            .wrap(),
                                        );
                                    });
                            }
                        }
                    }
                    None => {
                        ui.label(egui::RichText::new("Catatan rilis").strong().small());
                        ui.add_space(4.0);
                        // Sub-panel mengisi sisa tinggi kartu supaya
                        // tidak ada kekosongan di dalam kartu.
                        let panel_height = ui.available_height().max(60.0);
                        egui::Frame::new()
                            .fill(egui::Color32::from_rgba_unmultiplied(7, 13, 24, 160))
                            .stroke(egui::Stroke::new(
                                1.0,
                                egui::Color32::from_rgba_unmultiplied(127, 212, 255, 40),
                            ))
                            .corner_radius(egui::CornerRadius::same(12))
                            .inner_margin(egui::Margin::same(12))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.set_min_height((panel_height - 24.0).max(40.0));
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(
                                            "Catatan rilis versi baru akan tampil di sini setelah pemeriksaan menemukan pembaruan.",
                                        )
                                        .small()
                                        .color(theme::TEXT_DIM),
                                    )
                                    .wrap(),
                                );
                            });
                    }
                }
            })
            .response
            .rect
            .height()
    }

    /// Kartu Log pembaruan setinggi `height`: area log
    /// mengembang, scroll internal, auto-scroll ke bawah.
    fn update_log_card(&mut self, ui: &mut egui::Ui, card_width: f32, height: f32) {
        let mut copy_update_log = false;
        settings_card().show(ui, |ui| {
            ui.set_width((card_width - SETTINGS_CARD_PADDING * 2.0).max(200.0));
            ui.set_min_height((height - SETTINGS_CARD_PADDING * 2.0).max(80.0));
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Log pembaruan").strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Bersihkan").clicked() {
                        self.update_log.clear();
                        self.update_log_line("Log pembaruan dibersihkan.".to_string());
                    }
                    if ui.button("Salin log").clicked() {
                        copy_update_log = true;
                    }
                });
            });
            ui.add_space(4.0);
            let log_height = ui.available_height().max(60.0);
            egui::ScrollArea::vertical()
                .id_salt("update-log-scroll")
                .auto_shrink([false, false])
                .max_height(log_height)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    if self.update_log.is_empty() {
                        ui.label(
                            egui::RichText::new("Belum ada catatan pembaruan.")
                                .small()
                                .color(theme::TEXT_DIM),
                        );
                    }
                    for line in &self.update_log {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(line)
                                    .monospace()
                                    .small()
                                    .color(theme::TEXT_DIM),
                            )
                            .selectable(true)
                            .wrap(),
                        );
                    }
                });
        });
        if copy_update_log {
            let text = self.update_log.join("\n");
            self.copy_log(ui.ctx(), "Log pembaruan", text, true);
        }
    }

    fn runtime_missing_page(&mut self, ui: &mut egui::Ui, reason: &str) {
        ui.vertical_centered(|ui| {
            ui.add_space(60.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(54.0, 54.0), egui::Sense::hover());
            theme::snowflake(ui.painter(), rect.center(), 24.0, theme::WARN);
            ui.label(
                egui::RichText::new("Komponen web belum ditemukan")
                    .size(24.0)
                    .strong()
                    .color(theme::TEXT),
            );
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(
                    "YukiSurf membutuhkan komponen web resmi Microsoft agar halaman \
                     bisa ditampilkan. Di sebagian edisi Windows komponen ini belum \
                     terpasang. YukiSurf tidak menginstal apa pun otomatis.",
                )
                .color(theme::TEXT_DIM),
            );
            ui.label(
                egui::RichText::new(format!("Detail: {reason}"))
                    .color(theme::WARN)
                    .small(),
            );
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                let total = 430.0;
                ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
                if ui
                    .add_sized([260.0, 40.0], egui::Button::new("Unduh komponen web resmi"))
                    .clicked()
                {
                    match crate::web::open_external(RUNTIME_DOWNLOAD_URL) {
                        Ok(()) => self.log_line("Halaman unduh komponen web dibuka.".to_string()),
                        Err(e) => self.log_line(format!(
                            "Gagal membuka halaman unduh: {e}. Buka manual: {RUNTIME_DOWNLOAD_URL}"
                        )),
                    }
                }
                if ui
                    .add_sized([150.0, 40.0], egui::Button::new("Coba lagi"))
                    .clicked()
                {
                    self.runtime = RuntimeState::Unknown;
                    self.engine = None;
                    self.log_line("Memeriksa ulang komponen web…".to_string());
                }
            });
        });
    }

    fn log_panel(&mut self, ui: &mut egui::Ui) {
        let mut copy_diagnostic_log = false;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Log diagnostik").strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Tutup").clicked() {
                    self.config.log_open = false;
                    self.save_config();
                }
                if ui.button("Bersihkan").clicked() {
                    self.log.clear();
                    self.log_line("Log dibersihkan dari panel (berkas log tetap ada).".into());
                }
                if ui.button("Salin log").clicked() {
                    copy_diagnostic_log = true;
                }
            });
        });
        if copy_diagnostic_log {
            let text = self.log.join("\n");
            self.copy_log(ui.ctx(), "Log diagnostik", text, false);
        }
        egui::ScrollArea::vertical()
            .id_salt("log-scroll")
            .stick_to_bottom(true)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for line in &self.log {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(line)
                                .monospace()
                                .small()
                                .color(theme::TEXT_DIM),
                        )
                        .selectable(true),
                    );
                }
            });
    }

    /// Samakan bounds/visibilitas controller dengan area konten egui.
    fn sync_views(&mut self, ctx: &egui::Context, content: egui::Rect) {
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let ppp = ctx.pixels_per_point();
        let bounds = (
            (content.min.x * ppp).round() as i32,
            (content.min.y * ppp).round() as i32,
            (content.width() * ppp).round() as i32,
            (content.height() * ppp).round() as i32,
        );
        for (index, tab) in self.tabs.iter_mut().enumerate() {
            let Some(view) = tab.view.as_ref() else {
                continue;
            };
            let visible = index == self.active
                && !tab.frozen
                && self.panel == Panel::None
                && self.permission_queue.is_empty()
                && self.download_queue.is_empty()
                && self.picker_pending.is_none()
                && !tab.is_new_tab()
                && !minimized
                && matches!(self.runtime, RuntimeState::Ready);
            if visible && tab.last_bounds != Some(bounds) {
                view.set_bounds(bounds.0, bounds.1, bounds.2, bounds.3);
                tab.last_bounds = Some(bounds);
            }
            if tab.last_visible != visible {
                view.set_visible(visible);
                tab.last_visible = visible;
            }
        }
    }
}

impl eframe::App for YukiSurfApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.ctx = ctx.clone();

        if self.hwnd.is_none() {
            self.hwnd = window_hwnd(frame);
        }
        self.drain_events(&ctx);
        self.drain_instance_events(&ctx);
        self.drain_update_events();
        self.drain_filter_events();
        self.drain_media_key_events(&ctx);
        self.freeze_tick(&ctx, false);
        self.expire_permissions();
        self.expire_download_dialogs();
        self.download_notifications
            .retain(|n| n.expires > Instant::now());
        self.maybe_auto_update_filters(&ctx);
        self.init_engine_if_needed(&ctx);
        self.egui_shortcuts(&ctx);
        if self.panel != Panel::None
            && !self.find_open
            && ctx.input(|i| i.key_pressed(egui::Key::Escape))
            && !ctx.memory(|m| m.has_focus(self.address_id) || m.has_focus(self.new_tab_address_id))
        {
            self.panel = Panel::None;
            self.bookmark_edit = None;
            self.history_clear_confirm = false;
        }

        // Judul jendela mengikuti tab aktif.
        let title = self
            .tabs
            .get(self.active)
            .map(|t| {
                if t.title.is_empty() || t.is_new_tab() {
                    "YukiSurf".to_string()
                } else {
                    format!("{} — YukiSurf", t.title)
                }
            })
            .unwrap_or_else(|| "YukiSurf".to_string());
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }

        // Toolbar sembunyi otomatis (4.1): saat tab website aktif
        // dan tidak ada panel/edit yang memaksa tampil, toolbar
        // hilang dan website memakai seluruh jendela. Mouse di
        // atas WebView2 tidak sampai ke egui, jadi posisi kursor
        // dibaca dari Windows (read-only); polling repaint singkat
        // di bawah menjaga deteksi hover tepi atas. Muncul/hilang
        // instan: menganimasikan panel egui berarti me-resize
        // bounds HWND anak WebView2 tiap frame (halaman reflow/
        // berkedip) — instan bersih lebih aman.
        let toolbar_visible = {
            let active_is_website = self
                .tabs
                .get(self.active)
                .map(|t| !t.is_new_tab())
                .unwrap_or(false);
            let eligible = active_is_website && matches!(self.runtime, RuntimeState::Ready);
            let address_editing = self.focus_address
                || ctx.memory(|m| {
                    m.has_focus(self.address_id) || m.has_focus(self.new_tab_address_id)
                });
            let force_visible = self.panel != Panel::None
                || self.find_open
                || self.config.log_open
                || !self.permission_queue.is_empty()
                || !self.download_queue.is_empty()
                || self.picker_pending.is_some()
                || address_editing
                || ctx.any_popup_open();
            // Gerbang hover = jendela YukiSurf yang di depan,
            // bukan fokus egui: klik halaman memberi fokus ke
            // HWND anak WebView2 dan fokus egui bisa terbaca
            // lepas padahal jendela tetap di depan. Di Windows
            // foreground_info memeriksa pid jendela depan
            // (top-level = shell sendiri).
            #[cfg(windows)]
            let focused = foreground_info().is_self;
            #[cfg(not(windows))]
            let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
            let mouse = if focused {
                self.hwnd
                    .and_then(|hwnd| cursor_client_points(hwnd, ctx.pixels_per_point()))
                    .or_else(|| ctx.input(|i| i.pointer.hover_pos().map(|p| (p.x, p.y))))
            } else {
                None
            };
            let window = ctx.content_rect();
            let zone = classify_zone(
                mouse,
                window.width(),
                window.height(),
                self.toolbar.visible(),
                self.toolbar_height,
            );
            let now = self.toolbar_now_ms();
            self.toolbar.update(
                ToolbarInput {
                    enabled: self.config.toolbar_auto_hide,
                    eligible,
                    force_visible,
                    zone,
                },
                now,
            )
        };
        if toolbar_visible {
            let panel = egui::Panel::top("toolbar")
                .frame(theme::glass_bar())
                .show_separator_line(false)
                .show(ui, |ui| {
                    self.tab_strip(ui);
                    self.nav_bar(ui);
                });
            self.toolbar_height = panel.response.rect.height();
        }

        if self.find_open {
            egui::Panel::top("find-bar")
                .frame(theme::glass_bar())
                .show_separator_line(false)
                .show(ui, |ui| self.find_bar(ui));
        }

        if !self.download_notifications.is_empty() {
            let shown = self.download_notifications.len().min(2);
            let (_, strip_height) = download_notification_geometry(ui.available_width(), shown);
            egui::Panel::bottom("download-notifications")
                .exact_size(strip_height)
                .frame(egui::Frame::new().fill(theme::BG))
                .show_separator_line(false)
                .show(ui, |ui| self.download_notifications_strip(ui));
        }

        if self.config.log_open {
            egui::Panel::bottom("log-panel")
                .exact_size(190.0)
                .frame(theme::glass_bar())
                .show(ui, |ui| self.log_panel(ui));
        }

        let mut content_rect = egui::Rect::NOTHING;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG))
            .show(ui, |ui| {
                content_rect = ui.max_rect();
                match &self.runtime {
                    RuntimeState::Missing(reason) => {
                        let reason = reason.clone();
                        self.runtime_missing_page(ui, &reason);
                    }
                    RuntimeState::Failed(reason) => {
                        let reason = reason.clone();
                        self.runtime_missing_page(ui, &reason);
                    }
                    _ => {
                        if !self.permission_queue.is_empty() {
                            self.permission_card(ui);
                        } else if !self.download_queue.is_empty() {
                            self.download_dialog_card(ui);
                        } else if self.picker_pending.is_some() {
                            self.picker_card(ui);
                        } else if self.panel == Panel::Settings {
                            self.settings_page(ui);
                        } else if self.panel == Panel::Adblock {
                            self.adblock_panel(ui);
                        } else if self.panel == Panel::Bookmarks {
                            self.bookmarks_panel(ui);
                        } else if self.panel == Panel::History {
                            self.history_panel(ui);
                        } else if self.panel == Panel::Downloads {
                            self.downloads_panel(ui);
                        } else if self
                            .tabs
                            .get(self.active)
                            .map(|t| t.is_new_tab())
                            .unwrap_or(true)
                        {
                            self.new_tab_page(ui);
                        } else {
                            // Area ini ditutupi controller WebView2.
                            ui.painter().rect_filled(
                                ui.max_rect(),
                                egui::CornerRadius::ZERO,
                                theme::BG,
                            );
                            if self.engine.is_none() {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(60.0);
                                    ui.add(egui::Spinner::new().size(28.0));
                                    ui.label(
                                        egui::RichText::new("Menyiapkan halaman…")
                                            .color(theme::TEXT_DIM),
                                    );
                                });
                            }
                        }
                    }
                }
            });

        if content_rect.is_positive() {
            self.sync_views(&ctx, content_rect);
        }

        // Simpan sesi dengan jeda singkat setelah perubahan terakhir.
        if let Some(since) = self.session_dirty_since {
            if since.elapsed() >= Duration::from_millis(800) {
                self.save_session();
            } else {
                ctx.request_repaint_after(Duration::from_millis(850));
            }
        }
        if self
            .tabs
            .get(self.active)
            .map(|t| t.loading)
            .unwrap_or(false)
            || self.checking_update
            || self.installing_update
            || self.filter_busy
            || self.downloads.iter().any(|d| d.status.is_active())
            || !self.permission_queue.is_empty()
            || !self.download_queue.is_empty()
            || !self.download_notifications.is_empty()
        {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        // Polling hover toolbar otomatis: mouse di atas WebView2
        // tidak membangunkan egui, jadi selama fitur menyala,
        // tidak terkunci, tab website aktif, dan jendela fokus,
        // bangun berkala singkat untuk membaca posisi kursor
        // (hover tepi atas + jeda sembunyi). Di luar keadaan itu
        // tidak ada polling ekstra.
        if self.config.toolbar_auto_hide
            && !self.toolbar.locked()
            && self.panel == Panel::None
            && self
                .tabs
                .get(self.active)
                .map(|t| !t.is_new_tab())
                .unwrap_or(false)
        {
            // Sama seperti gerbang hover di atas: polling hanya
            // saat jendela di depan; tick 1 detik di bawah
            // menghidupkan lagi polling setelah alt-tab kembali.
            #[cfg(windows)]
            let foreground = foreground_info().is_self;
            #[cfg(not(windows))]
            let foreground = ctx.input(|i| i.viewport().focused.unwrap_or(true));
            if foreground {
                ctx.request_repaint_after(Duration::from_millis(75));
            }
        }
        // Tick Mode Beku 1 detik tetap jalan saat jendela di
        // belakang game (deteksi pemicu, audio, tab tidur).
        ctx.request_repaint_after(Duration::from_secs(1));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.stop_media_keys();
        if self.priority_applied {
            for line in crate::freeze::restore_priority() {
                self.freeze_log_line(line);
            }
            self.priority_applied = false;
        }
        self.save_session();
        self.save_config();
        self.log_line("YukiSurf ditutup, sesi disimpan.".to_string());
    }
}

#[cfg(windows)]
fn window_hwnd(frame: &eframe::Frame) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = frame.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
        _ => None,
    }
}

#[cfg(not(windows))]
fn window_hwnd(_frame: &eframe::Frame) -> Option<isize> {
    None
}

// --- Ikon digambar manual supaya tidak bergantung glyph font ---

fn icon_button(
    ui: &mut egui::Ui,
    size: f32,
    enabled: bool,
    tooltip: &str,
    draw: fn(&egui::Painter, egui::Rect, egui::Color32),
) -> bool {
    let response = icon_button_response(ui, size, enabled, tooltip, draw);
    enabled && response.clicked()
}

fn icon_button_response(
    ui: &mut egui::Ui,
    size: f32,
    enabled: bool,
    tooltip: &str,
    draw: fn(&egui::Painter, egui::Rect, egui::Color32),
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), sense);
    let color = if !enabled {
        egui::Color32::from_rgba_unmultiplied(169, 188, 214, 90)
    } else if response.hovered() {
        theme::ACCENT
    } else {
        theme::TEXT
    };
    if enabled && response.hovered() {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(8),
            egui::Color32::from_rgba_unmultiplied(127, 212, 255, 45),
        );
    }
    draw(ui.painter(), rect.shrink(size * 0.28), color);
    response.on_hover_text(tooltip)
}

fn draw_chevron_down(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let stroke = egui::Stroke::new(2.0, color);
    painter.line_segment(
        [
            egui::pos2(rect.left(), rect.top()),
            egui::pos2(rect.center().x, rect.bottom()),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::pos2(rect.center().x, rect.bottom()),
            egui::pos2(rect.right(), rect.top()),
        ],
        stroke,
    );
}

fn draw_chevron_left(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let stroke = egui::Stroke::new(2.0, color);
    painter.line_segment(
        [
            egui::pos2(rect.right(), rect.top()),
            egui::pos2(rect.left(), rect.center().y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::pos2(rect.left(), rect.center().y),
            egui::pos2(rect.right(), rect.bottom()),
        ],
        stroke,
    );
}

fn draw_chevron_right(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let stroke = egui::Stroke::new(2.0, color);
    painter.line_segment(
        [
            egui::pos2(rect.left(), rect.top()),
            egui::pos2(rect.right(), rect.center().y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::pos2(rect.right(), rect.center().y),
            egui::pos2(rect.left(), rect.bottom()),
        ],
        stroke,
    );
}

fn draw_x(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let stroke = egui::Stroke::new(1.8, color);
    painter.line_segment([rect.left_top(), rect.right_bottom()], stroke);
    painter.line_segment([rect.right_top(), rect.left_bottom()], stroke);
}

fn draw_plus(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let stroke = egui::Stroke::new(2.0, color);
    painter.line_segment(
        [
            egui::pos2(rect.center().x, rect.top()),
            egui::pos2(rect.center().x, rect.bottom()),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::pos2(rect.left(), rect.center().y),
            egui::pos2(rect.right(), rect.center().y),
        ],
        stroke,
    );
}

fn draw_reload(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let stroke = egui::Stroke::new(2.0, color);
    let center = rect.center();
    let radius = rect.width() / 2.0;
    // Busur 300 derajat mulai dari atas, plus mata panah di ujungnya.
    let mut points = Vec::new();
    for i in 0..=24 {
        let angle = -std::f32::consts::FRAC_PI_2 + (i as f32 / 24.0) * std::f32::consts::TAU * 0.83;
        points.push(center + egui::vec2(angle.cos(), angle.sin()) * radius);
    }
    painter.add(egui::Shape::line(points, stroke));
    let tip = center + egui::vec2(0.0, -radius);
    painter.line_segment(
        [tip, tip + egui::vec2(-radius * 0.55, -radius * 0.1)],
        stroke,
    );
    painter.line_segment(
        [tip, tip + egui::vec2(-radius * 0.1, radius * 0.55)],
        stroke,
    );
}

fn draw_shield(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let stroke = egui::Stroke::new(1.8, color);
    let top = rect.top();
    let bottom = rect.bottom();
    let left = rect.left();
    let right = rect.right();
    let center_x = rect.center().x;
    let points = vec![
        egui::pos2(center_x, top),
        egui::pos2(right, top + rect.height() * 0.18),
        egui::pos2(right, top + rect.height() * 0.45),
        egui::pos2(center_x, bottom),
        egui::pos2(left, top + rect.height() * 0.45),
        egui::pos2(left, top + rect.height() * 0.18),
        egui::pos2(center_x, top),
    ];
    painter.add(egui::Shape::line(points, stroke));
    // Tanda centang kecil di tengah perisai.
    painter.line_segment(
        [
            egui::pos2(center_x - rect.width() * 0.18, rect.center().y),
            egui::pos2(
                center_x - rect.width() * 0.04,
                rect.center().y + rect.height() * 0.14,
            ),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::pos2(
                center_x - rect.width() * 0.04,
                rect.center().y + rect.height() * 0.14,
            ),
            egui::pos2(
                center_x + rect.width() * 0.2,
                rect.center().y - rect.height() * 0.16,
            ),
        ],
        stroke,
    );
}

fn draw_play(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let r = rect.shrink2(egui::vec2(rect.width() * 0.22, rect.height() * 0.18));
    painter.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(r.left(), r.top()),
            egui::pos2(r.right(), r.center().y),
            egui::pos2(r.left(), r.bottom()),
        ],
        color,
        egui::Stroke::NONE,
    ));
}

fn draw_pause(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let r = rect.shrink2(egui::vec2(rect.width() * 0.24, rect.height() * 0.18));
    let bar = r.width() * 0.32;
    painter.rect_filled(
        egui::Rect::from_min_size(r.min, egui::vec2(bar, r.height())),
        egui::CornerRadius::same(1),
        color,
    );
    painter.rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(r.right() - bar, r.top()),
            egui::vec2(bar, r.height()),
        ),
        egui::CornerRadius::same(1),
        color,
    );
}

fn draw_next(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let r = rect.shrink2(egui::vec2(rect.width() * 0.18, rect.height() * 0.2));
    painter.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(r.left(), r.top()),
            egui::pos2(r.right() - 3.0, r.center().y),
            egui::pos2(r.left(), r.bottom()),
        ],
        color,
        egui::Stroke::NONE,
    ));
    painter.rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(r.right() - 2.5, r.top()),
            egui::vec2(2.5, r.height()),
        ),
        egui::CornerRadius::ZERO,
        color,
    );
}

fn draw_previous(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let r = rect.shrink2(egui::vec2(rect.width() * 0.18, rect.height() * 0.2));
    painter.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(r.right(), r.top()),
            egui::pos2(r.left() + 3.0, r.center().y),
            egui::pos2(r.right(), r.bottom()),
        ],
        color,
        egui::Stroke::NONE,
    ));
    painter.rect_filled(
        egui::Rect::from_min_size(r.min, egui::vec2(2.5, r.height())),
        egui::CornerRadius::ZERO,
        color,
    );
}

/// Tanda "jangan bekukan": belah ketupat ice-blue.
fn draw_pin(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let c = rect.center();
    let rx = rect.width() * 0.42;
    let ry = rect.height() * 0.42;
    painter.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(c.x, c.y - ry),
            egui::pos2(c.x + rx, c.y),
            egui::pos2(c.x, c.y + ry),
            egui::pos2(c.x - rx, c.y),
        ],
        color,
        egui::Stroke::NONE,
    ));
}

/// Bintang bookmark digambar manual; `filled` = sudah dibookmark.
fn draw_star(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32, filled: bool) {
    let c = rect.center();
    let outer = rect.width().min(rect.height()) * 0.46;
    let inner = outer * 0.45;
    let mut points = Vec::with_capacity(10);
    for i in 0..10 {
        let radius = if i % 2 == 0 { outer } else { inner };
        let angle = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        points.push(egui::pos2(
            c.x + radius * angle.cos(),
            c.y + radius * angle.sin(),
        ));
    }
    if filled {
        painter.add(egui::Shape::convex_polygon(
            points,
            color,
            egui::Stroke::NONE,
        ));
    } else {
        painter.add(egui::Shape::closed_line(
            points,
            egui::Stroke::new(1.4, color),
        ));
    }
}

/// Gembok tab privat digambar manual (bukan emoji).
fn draw_lock(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let c = rect.center();
    let body = egui::Rect::from_center_size(
        egui::pos2(c.x, c.y + rect.height() * 0.16),
        egui::vec2(rect.width() * 0.72, rect.height() * 0.52),
    );
    painter.rect_filled(body, egui::CornerRadius::same(2), color);
    // Lengkung gembok: setengah lingkaran garis di atas badan.
    let radius = rect.width() * 0.26;
    let center = egui::pos2(c.x, body.top());
    let points: Vec<egui::Pos2> = (0..=12)
        .map(|i| {
            let angle = std::f32::consts::PI + i as f32 * std::f32::consts::PI / 12.0;
            egui::pos2(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            )
        })
        .collect();
    painter.add(egui::Shape::line(points, egui::Stroke::new(1.6, color)));
    painter.circle_filled(body.center(), 1.8, theme::BG);
}

/// Panah unduhan digambar manual.
fn draw_download(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let c = rect.center();
    let top = rect.top() + rect.height() * 0.14;
    let bottom = rect.bottom() - rect.height() * 0.22;
    painter.line_segment(
        [egui::pos2(c.x, top), egui::pos2(c.x, bottom)],
        egui::Stroke::new(1.8, color),
    );
    painter.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(c.x - rect.width() * 0.28, bottom - rect.height() * 0.24),
            egui::pos2(c.x + rect.width() * 0.28, bottom - rect.height() * 0.24),
            egui::pos2(c.x, bottom + rect.height() * 0.08),
        ],
        color,
        egui::Stroke::NONE,
    ));
    painter.line_segment(
        [
            egui::pos2(rect.left() + 2.0, rect.bottom() - 2.0),
            egui::pos2(rect.right() - 2.0, rect.bottom() - 2.0),
        ],
        egui::Stroke::new(1.8, color),
    );
}

fn permission_kind_label(kind: i32) -> &'static str {
    match kind {
        1 => "mikrofon",
        2 => "kamera",
        3 => "lokasi",
        4 => "notifikasi",
        5 => "sensor lain",
        6 => "baca clipboard",
        7 => "unduhan otomatis berganda",
        8 => "baca/tulis berkas",
        9 => "putar otomatis",
        10 => "font lokal",
        11 => "MIDI",
        12 => "manajemen jendela",
        _ => "izin lain",
    }
}

/// Label waktu relatif history tanpa bergantung zona waktu.
fn relative_time_label(age_secs: i64) -> String {
    if age_secs < 60 {
        "baru saja".to_string()
    } else if age_secs < 3600 {
        format!("{} mnt lalu", age_secs / 60)
    } else if age_secs < 86_400 {
        format!("{} jam lalu", age_secs / 3600)
    } else {
        format!("{} hari lalu", age_secs / 86_400)
    }
}

fn push_capped(lines: &mut Vec<String>, line: String, cap: usize) {
    lines.push(line);
    if lines.len() > cap {
        let excess = lines.len() - cap;
        lines.drain(..excess);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AddressMenuAction {
    Paste,
    Copy,
    Cut,
    SelectAll,
}

/// Menu klik-kanan address bar ala browser: Tempel, Salin, Potong,
/// Pilih semua. Mengembalikan pesan kegagalan untuk dicatat di log
/// (mis. clipboard kosong/bukan teks saat Tempel).
fn address_context_menu(
    response: &egui::Response,
    text: &mut String,
    id: egui::Id,
) -> Option<String> {
    let ctx = &response.ctx;
    let (start, end) = egui::TextEdit::load_state(ctx, id)
        .and_then(|state| state.cursor.char_range())
        .map(|range| (range.primary.index.0, range.secondary.index.0))
        .unwrap_or_else(|| {
            let len = text.chars().count();
            (len, len)
        });
    let has_selection = start != end;
    let mut action = None;
    response.context_menu(|ui| {
        ui.set_min_width(170.0);
        if ui.button("Tempel").clicked() {
            action = Some(AddressMenuAction::Paste);
            ui.close();
        }
        if ui
            .add_enabled(has_selection, egui::Button::new("Salin"))
            .clicked()
        {
            action = Some(AddressMenuAction::Copy);
            ui.close();
        }
        if ui
            .add_enabled(has_selection, egui::Button::new("Potong"))
            .clicked()
        {
            action = Some(AddressMenuAction::Cut);
            ui.close();
        }
        ui.separator();
        if ui
            .add_enabled(!text.is_empty(), egui::Button::new("Pilih semua"))
            .clicked()
        {
            action = Some(AddressMenuAction::SelectAll);
            ui.close();
        }
    });
    let action = action?;
    response.request_focus();
    let set_cursor = |cursor: usize| {
        if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(cursor),
                )));
            egui::TextEdit::store_state(ctx, id, state);
        }
    };
    match action {
        AddressMenuAction::Paste => match crate::clipboard::read_text() {
            Some(raw) => {
                let clean = crate::clipboard::sanitize_paste(&raw);
                let (new_text, cursor) = crate::clipboard::apply_edit(text, start, end, &clean);
                *text = new_text;
                set_cursor(cursor);
                None
            }
            None => Some(
                "Tempel dari menu klik-kanan gagal: clipboard kosong atau bukan teks.".to_string(),
            ),
        },
        AddressMenuAction::Copy => {
            let selected = crate::clipboard::selection_text(text, start, end);
            if !crate::clipboard::copy_text(&selected) {
                ctx.copy_text(selected);
            }
            None
        }
        AddressMenuAction::Cut => {
            let selected = crate::clipboard::selection_text(text, start, end);
            if !crate::clipboard::copy_text(&selected) {
                ctx.copy_text(selected);
            }
            let (new_text, cursor) = crate::clipboard::apply_edit(text, start, end, "");
            *text = new_text;
            set_cursor(cursor);
            None
        }
        AddressMenuAction::SelectAll => {
            select_all_address(ctx, id, text);
            None
        }
    }
}

/// Fokus address bar ala browser: seluruh teks langsung terseleksi
/// supaya bisa ditimpa ketikan baru (Ctrl+L).
fn select_all_address(ctx: &egui::Context, id: egui::Id, text: &str) {
    if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::select_all_str(text)));
        egui::TextEdit::store_state(ctx, id, state);
    }
}

/// Alasan diagnostik scriptlet cocok=0 (log perisai YouTube):
/// bedakan mesin belum siap, adblock mati/whitelist, sumber
/// scriptlet belum/gagal terunduh, pembaruan daftar berjalan,
/// dan mesin+sumber aktif tetapi tidak ada aturan cocok.
fn scriptlet_empty_reason(
    has_engine: bool,
    scriptlet_count: usize,
    filter_busy: bool,
    site_enabled: bool,
) -> &'static str {
    if !site_enabled {
        "adblock mati untuk situs ini (toggle/whitelist), scriptlet memang tidak disuntik"
    } else if !has_engine {
        "mesin adblock belum siap (daftar masih dimuat/diunduh); tunggu lalu muat ulang halaman"
    } else if scriptlet_count == 0 {
        "sumber daya scriptlet belum terunduh/gagal/mati; periksa Pengaturan > Adblock lalu tekan Perbarui daftar filter"
    } else if filter_busy {
        "pembaruan daftar filter + scriptlet sedang berjalan; tunggu selesai lalu muat ulang halaman"
    } else {
        "mesin dan sumber scriptlet aktif tetapi tidak ada aturan scriptlet cocok untuk URL/host ini; periksa daftar uBlock filters/quick-fixes aktif di Pengaturan > Adblock, tekan Perbarui daftar filter, lalu muat ulang halaman"
    }
}

#[cfg(test)]
mod tests {
    use super::{
        daily_panel_layout, download_dialog_rect, download_notification_geometry,
        filter_table_columns, scriptlet_empty_reason, settings_body_height, settings_layout,
        split_columns, tab_scroll_offset, tab_strip_content_width, tab_strip_plan, tab_title_width,
        uniform_tab_width, upsert_download_notification, DownloadNotification, SettingsCategory,
        SETTINGS_GAP, SETTINGS_PAGE_PADDING, SETTINGS_SIDEBAR_WIDTH, TAB_GAP, TAB_WIDTH_MAX,
        TAB_WIDTH_MIN,
    };

    #[test]
    fn download_dialog_card_compact_centered() {
        // 1920x984 area konten: kartu 620 di tengah persis,
        // isian 588 mengisi kartu, bukan 975 di kiri atas.
        let area = egui::Rect::from_min_size(egui::pos2(0.0, 76.0), egui::vec2(1920.0, 984.0));
        let card = download_dialog_rect(area);
        assert_eq!(card.width(), 620.0);
        assert_eq!(card.center(), area.center());
        assert_eq!(card.left(), 650.0);
        // 1280: tetap 620 tengah. 800: 620 tengah margin 90.
        for width in [1280.0, 800.0] {
            let area = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 700.0));
            let card = download_dialog_rect(area);
            assert_eq!(card.width(), 620.0);
            assert_eq!(card.center().x, width / 2.0);
        }
        // Sempit 480: kartu 448 margin 16+16, tidak terpotong.
        let area = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(480.0, 700.0));
        let card = download_dialog_rect(area);
        assert_eq!(card.width(), 448.0);
        assert_eq!(card.left(), 16.0);
    }

    #[test]
    fn download_notification_card_compact_strip_minimal() {
        // Kartu maks 400 (bukan 460), strip 1 kartu 92
        // (bukan 106); maks tampil 2 kartu = 178.
        assert_eq!(download_notification_geometry(1920.0, 1), (400.0, 92.0));
        assert_eq!(download_notification_geometry(1280.0, 1), (400.0, 92.0));
        assert_eq!(download_notification_geometry(800.0, 2), (400.0, 178.0));
        // Sempit: kartu menyusut dengan margin, lantai 260.
        assert_eq!(download_notification_geometry(360.0, 1).0, 336.0);
        assert_eq!(download_notification_geometry(280.0, 1).0, 260.0);
    }

    #[test]
    fn download_notification_finished_replaces_started() {
        let note = |id: u64, download_id: u64, title: &str| DownloadNotification {
            id,
            download_id,
            title: title.to_string(),
            body: String::new(),
            target_path: String::new(),
            finished: title.contains("selesai"),
            expires: std::time::Instant::now(),
        };
        let mut list = Vec::new();
        upsert_download_notification(&mut list, note(1, 10, "Unduhan dimulai"));
        upsert_download_notification(&mut list, note(2, 11, "Unduhan dimulai"));
        // Selesai unduhan 10 menggantikan kartu mulainya.
        upsert_download_notification(&mut list, note(3, 10, "Unduhan selesai"));
        assert_eq!(list.len(), 2);
        assert_eq!(list.iter().filter(|n| n.download_id == 10).count(), 1);
        assert!(list.iter().any(|n| n.title == "Unduhan selesai"));
        // Banjir dibatasi 4 antre.
        for i in 0..6 {
            upsert_download_notification(&mut list, note(10 + i, 20 + i, "Unduhan dimulai"));
        }
        assert_eq!(list.len(), 4);
    }

    #[test]
    fn settings_sidebar_wide_window_content_uses_full_width() {
        // Fullscreen pengguna ±1300: sidebar + celah + isi +
        // padding = lebar jendela, tidak ada separuh kosong.
        let (sidebar, content, compact) = settings_layout(1300.0);
        assert!(!compact);
        // Napas 3.1.4: padding halaman 24+24, sidebar 224,
        // celah 16; total tetap persis lebar jendela.
        assert_eq!(sidebar, SETTINGS_SIDEBAR_WIDTH);
        assert!(
            (sidebar + SETTINGS_GAP + content + SETTINGS_PAGE_PADDING * 2.0 - 1300.0).abs() < 0.5
        );
        assert!(content > 1000.0);
    }

    #[test]
    fn settings_sidebar_narrow_window_compact_top_bar() {
        let (sidebar, content, compact) = settings_layout(800.0);
        assert!(compact && sidebar == 0.0);
        assert!((content + SETTINGS_PAGE_PADDING * 2.0 - 800.0).abs() < 0.5);
        let (_, content, compact) = settings_layout(320.0);
        assert!(compact && content >= 280.0);
    }

    #[test]
    fn filter_table_columns_locked_and_name_gets_remainder() {
        let (name, status, count, date) = filter_table_columns(1028.0).unwrap();
        // toggle 28 + nama + status + jumlah + tanggal + 4 celah 10
        assert!((28.0 + name + status + count + date + 40.0 - 1028.0).abs() < 0.5);
        assert!(name > 400.0, "nama AdGuard panjang tidak kepotong");
        assert!(filter_table_columns(620.0).is_some());
        assert!(filter_table_columns(520.0).is_none());
        assert!(filter_table_columns(300.0).is_none());
    }

    #[test]
    fn settings_body_fills_available_height() {
        // Jendela 720: area tengah ±644 setelah toolbar; badan
        // Pengaturan + chrome (14+40+14) = tinggi tersedia persis,
        // tidak ada kekosongan di bawah panel.
        let body = settings_body_height(644.0, false);
        assert!((body + 68.0 - 644.0).abs() < 0.5);
        // Jendela 1080: area tengah ±1004.
        let body = settings_body_height(1004.0, false);
        assert!((body + 68.0 - 1004.0).abs() < 0.5);
        // Ringkas menambah baris kategori 44.
        let body = settings_body_height(644.0, true);
        assert!((body + 68.0 + 44.0 - 644.0).abs() < 0.5);
        // Jendela sangat pendek: lantai 200, isi scroll internal.
        assert_eq!(settings_body_height(240.0, false), 200.0);
    }

    #[test]
    fn settings_two_columns_fill_width_or_stack() {
        // Umum/Pembaruan di isi fullscreen 1012 (1300 - padding
        // 48 - sidebar 224 - celah 16): kolom kiri 45% mendekati
        // seimbang dengan log kanan 55%, total = lebar penuh.
        let (left, right) = split_columns(1012.0, 0.45, 320.0).unwrap();
        assert!((left + SETTINGS_GAP + right - 1012.0).abs() < 0.5);
        assert!(left > 440.0 && right > left && right > 540.0);
        assert!(split_columns(1012.0, 0.45, 300.0).is_some());
        assert!(split_columns(1012.0, 0.5, 280.0).is_some());
        // Isi sempit bertumpuk satu kolom.
        assert!(split_columns(640.0, 0.45, 320.0).is_none());
        assert!(split_columns(768.0, 0.45, 300.0).is_some());
    }

    #[test]
    fn daily_panel_drawer_right_full_height() {
        // Fullscreen pemilik 1920x1080 (area konten ±1920x990):
        // drawer 520 menempel kanan (jarak kiri 1384 + 520 +
        // napas 16 = 1920), tinggi penuh - napas 28; bukan
        // kartu 820 di tengah dengan kiri kosong.
        let (width, height, left) = daily_panel_layout(egui::vec2(1920.0, 990.0));
        assert_eq!(width, 520.0);
        assert!((left + width + 16.0 - 1920.0).abs() < 0.5);
        assert!((height + 28.0 - 990.0).abs() < 0.5);
        // 1280: tetap 520, kanan menempel.
        let (width, _, left) = daily_panel_layout(egui::vec2(1280.0, 700.0));
        assert_eq!(width, 520.0);
        assert!((left + width + 16.0 - 1280.0).abs() < 0.5);
        // 800: maks 92% = 736 dibatasi 520, tetap muat.
        let (width, _, left) = daily_panel_layout(egui::vec2(800.0, 600.0));
        assert_eq!(width, 520.0);
        assert!(left >= 8.0 && left + width <= 800.0);
        // 480 sempit: 92% = 441,6, tidak keluar jendela;
        // kolom cari = lebar panel - padding kartu 32.
        let (width, height, left) = daily_panel_layout(egui::vec2(480.0, 500.0));
        assert!((width - 441.6).abs() < 0.5);
        assert!(left + width <= 480.0);
        assert!(width - 32.0 > 400.0, "cari lebar penuh terbaca");
        assert!((height + 28.0 - 500.0).abs() < 0.5);
        // Sangat sempit/pendek: lantai wajar, tidak negatif.
        let (width, height, _) = daily_panel_layout(egui::vec2(320.0, 300.0));
        assert!((240.0..=320.0).contains(&width));
        assert!(height >= 200.0);
    }

    #[test]
    fn tab_width_uniform_for_all_tabs() {
        // 2 tab area lebar (screenshot pemilik): keduanya
        // 220 persis, judul panjang tidak melebarkan tab.
        assert_eq!(uniform_tab_width(880.0, 2), TAB_WIDTH_MAX);
        // 8 tab: menyusut seragam membagi area rata setelah
        // celah antar tab.
        assert!((uniform_tab_width(1280.0, 8) - 154.75).abs() < 0.5);
        // Jendela sempit/banyak tab: lantai 92 (5.1.2,
        // turun dari 110), strip scroll.
        assert_eq!(uniform_tab_width(480.0, 8), TAB_WIDTH_MIN);
        assert_eq!(uniform_tab_width(160.0, 1), 160.0);
        // Judul = sisa persis: tab 220 biasa (favicon+judul+
        // tutup, 2 celah) dan tab privat (gembok+label,
        // 4 celah) total isi sama-sama 220-14 margin.
        let plain = tab_title_width(220.0, 0.0, 3);
        assert!((14.0 + 15.0 + plain + 16.0 + 12.0 - 220.0).abs() < 0.5);
        let private = tab_title_width(220.0, 47.0, 5);
        assert!((14.0 + 15.0 + 47.0 + private + 16.0 + 24.0 - 220.0).abs() < 0.5);
        assert!(private < plain, "indikator mengurangi judul, bukan tab");
        // Tab lantai 92: judul biasa 35, audio 17, privat
        // (gembok saja, label disembunyikan) 16 — semua
        // positif dan total isi tidak meluber dari 92.
        assert!((tab_title_width(92.0, 0.0, 3) - 35.0).abs() < 0.5);
        assert!((tab_title_width(92.0, 12.0, 4) - 17.0).abs() < 0.5);
        assert!((tab_title_width(92.0, 13.0, 4) - 16.0).abs() < 0.5);
    }

    #[test]
    fn tab_strip_plan_many_tabs_overflow_and_plus_visible() {
        // Kasus screenshot pemilik: 5 tab, jendela 1920,
        // mini player + tombol kanan terukur ±920. Tab
        // seragam ±184, tidak overflow, isi = area persis.
        let (area, width, overflow) = tab_strip_plan(1920.0, 920.0, 5);
        assert!(!overflow);
        assert!((width - 184.4).abs() < 0.5, "lebar tab {width}");
        assert!((tab_strip_content_width(width, 5) - area).abs() < 0.5);
        // 12 tab: lantai 92, overflow, area dikurangi tombol
        // daftar; tombol + dan daftar tetap di dalam jendela:
        // snowflake+celah 24 + area + celah+plus 30 +
        // celah+daftar 30 + kanan 920 = 1920 persis.
        let (area, width, overflow) = tab_strip_plan(1920.0, 920.0, 12);
        assert!(overflow && width == TAB_WIDTH_MIN);
        assert!((24.0 + area + 30.0 + 30.0 + 920.0 - 1920.0).abs() < 0.5);
        assert!(tab_strip_content_width(width, 12) > area);
        // 20 tab sama: lantai, overflow, + tetap terlihat.
        let (area20, width20, overflow20) = tab_strip_plan(1920.0, 920.0, 20);
        assert!(overflow20 && width20 == TAB_WIDTH_MIN && area20 == area);
        // Jendela 800 + mini player kompak (judul mini
        // disembunyikan, kanan terukur ±538): overflow tapi
        // +/daftar/kanan muat persis, tidak terpotong kanan.
        let (area, width, overflow) = tab_strip_plan(800.0, 538.0, 5);
        assert!(overflow && width == TAB_WIDTH_MIN);
        assert!((24.0 + area + 30.0 + 30.0 + 538.0 - 800.0).abs() < 0.5);
        // Sedikit tab jendela sempit tanpa mini: tidak
        // overflow, tab maks 220.
        let (_, width, overflow) = tab_strip_plan(800.0, 420.0, 1);
        assert!(!overflow && width == TAB_WIDTH_MAX);
    }

    #[test]
    fn tab_scroll_offset_keeps_active_visible() {
        // 12 tab lantai 92 di area 916: tab terakhir (11)
        // dari offset 0 digeser sampai tepi kanannya masuk.
        let offset = tab_scroll_offset(11, 92.0, 916.0, 0.0, 12);
        let left = 11.0 * (92.0 + TAB_GAP);
        assert!(left >= offset && left + 92.0 <= offset + 916.0);
        assert!((offset - 254.0).abs() < 0.5);
        // Sudah terlihat: tidak bergerak (roda mouse
        // pengguna tidak dilawan).
        assert_eq!(tab_scroll_offset(11, 92.0, 916.0, offset, 12), offset);
        assert_eq!(tab_scroll_offset(5, 92.0, 916.0, 0.0, 12), 0.0);
        // Kembali ke tab pertama dari offset jauh: geser ke 0.
        assert_eq!(tab_scroll_offset(0, 92.0, 916.0, offset, 12), 0.0);
        // Tidak overflow: offset selalu 0.
        assert_eq!(tab_scroll_offset(4, 184.4, 946.0, 100.0, 5), 0.0);
    }

    #[test]
    fn settings_categories_cover_all_sections() {
        let labels: Vec<&str> = SettingsCategory::ALL.iter().map(|c| c.label()).collect();
        assert_eq!(
            labels,
            [
                "Umum",
                "Adblock",
                "Mode Beku",
                "Unduhan",
                "Izin situs",
                "Pembaruan",
                "Data"
            ]
        );
    }
    #[test]
    fn scriptlet_empty_reason_membedakan_sebab() {
        assert!(scriptlet_empty_reason(false, 0, false, false).contains("whitelist"));
        assert!(scriptlet_empty_reason(false, 273, false, true).contains("belum siap"));
        assert!(scriptlet_empty_reason(true, 0, false, true).contains("sumber daya"));
        assert!(scriptlet_empty_reason(true, 273, true, true).contains("sedang berjalan"));
        assert!(scriptlet_empty_reason(true, 273, false, true).contains("tidak ada aturan"));
    }
}
