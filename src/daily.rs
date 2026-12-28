//! Fitur harian milestone 5: bookmark, history, unduhan, zoom,
//! saran alamat, find-in-page, dan keputusan pencatatan tab
//! privat. Logika murni di sini supaya teruji di Linux; shell
//! (app.rs) dan lapisan WebView2 (web.rs) hanya memakai hasilnya.
//!
//! Aturan privasi tab privat (disetujui pemilik, profil privat
//! sekalian di milestone 5): kunjungan privat tidak masuk
//! history, tidak jadi saran alamat, tidak dipulihkan sesi,
//! zoom per-host privat tidak disimpan, izin "selalu" privat
//! hanya berlaku sesi privat, dan riwayat unduhan privat tidak
//! persisten. Bookmark dari tab privat hanya bila pengguna
//! eksplisit menekan Ctrl+D/bintang (tindakan sadar).

use serde::{Deserialize, Serialize};

/// Batas history tersimpan; tertua dibuang. Cukup untuk pemakaian
/// harian bertahun-tahun tanpa berkas membengkak.
pub const HISTORY_LIMIT: usize = 5000;
/// Kunjungan URL sama dalam rentang ini dianggap satu kunjungan
/// (redirect berantai / SourceChanged + NavigationCompleted
/// dobel), tidak menambah hitungan.
pub const HISTORY_DEDUPE_SECS: i64 = 30;
/// Batas riwayat unduhan tersimpan.
pub const DOWNLOAD_LIMIT: usize = 200;
/// Jumlah saran alamat maksimum.
pub const SUGGESTION_LIMIT: usize = 8;

// ----------------------------------------------------------------
// Bookmark
// ----------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    pub created_unix: i64,
}

/// Hasil menambah bookmark: baru, atau sudah ada (tidak dobel).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookmarkAdd {
    Added,
    AlreadyExists,
}

/// Tambah bookmark bila URL belum ada. URL dibandingkan persis
/// setelah trim (query berbeda = halaman berbeda, disengaja).
pub fn bookmark_add(
    bookmarks: &mut Vec<Bookmark>,
    url: &str,
    title: &str,
    now_unix: i64,
) -> BookmarkAdd {
    let url = url.trim();
    if bookmarks.iter().any(|b| b.url == url) {
        return BookmarkAdd::AlreadyExists;
    }
    let title = if title.trim().is_empty() {
        url.to_string()
    } else {
        title.trim().to_string()
    };
    bookmarks.push(Bookmark {
        url: url.to_string(),
        title,
        created_unix: now_unix,
    });
    BookmarkAdd::Added
}

pub fn bookmark_find<'a>(bookmarks: &'a [Bookmark], url: &str) -> Option<&'a Bookmark> {
    bookmarks.iter().find(|b| b.url == url.trim())
}

/// Ubah nama bookmark; false bila URL tidak ditemukan atau nama
/// kosong (nama kosong ditolak, bukan diam-diam dikosongkan).
pub fn bookmark_rename(bookmarks: &mut [Bookmark], url: &str, new_title: &str) -> bool {
    let new_title = new_title.trim();
    if new_title.is_empty() {
        return false;
    }
    match bookmarks.iter_mut().find(|b| b.url == url.trim()) {
        Some(bookmark) => {
            bookmark.title = new_title.to_string();
            true
        }
        None => false,
    }
}

pub fn bookmark_remove(bookmarks: &mut Vec<Bookmark>, url: &str) -> bool {
    let before = bookmarks.len();
    bookmarks.retain(|b| b.url != url.trim());
    bookmarks.len() != before
}

/// Cari bookmark: cocok judul/alamat, tidak peka huruf besar.
/// Urutan: yang judulnya cocok lebih dulu, lalu terbaru.
pub fn bookmark_search<'a>(bookmarks: &'a [Bookmark], query: &str) -> Vec<&'a Bookmark> {
    let query = query.trim().to_lowercase();
    let mut hits: Vec<&Bookmark> = bookmarks
        .iter()
        .filter(|b| {
            query.is_empty()
                || b.title.to_lowercase().contains(&query)
                || b.url.to_lowercase().contains(&query)
        })
        .collect();
    hits.sort_by(|a, b| {
        let a_title = !query.is_empty() && a.title.to_lowercase().contains(&query);
        let b_title = !query.is_empty() && b.title.to_lowercase().contains(&query);
        b_title
            .cmp(&a_title)
            .then_with(|| b.created_unix.cmp(&a.created_unix))
    });
    hits
}

// ----------------------------------------------------------------
// History
// ----------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub last_unix: i64,
    pub visits: u64,
}

/// URL layak dicatat history? Hanya http/https; halaman tab baru,
/// about:blank, dan skema internal tidak dicatat.
pub fn history_recordable(url: &str) -> bool {
    let url = url.trim();
    (url.starts_with("http://") || url.starts_with("https://")) && url.len() > 10
}

/// Keputusan mencatat kunjungan: tab privat dan toggle "jangan
/// simpan history" sama-sama melarang.
pub fn should_record_history(private: bool, no_history: bool, url: &str) -> bool {
    !private && !no_history && history_recordable(url)
}

/// Catat kunjungan. URL sama yang sudah ada: waktu diperbarui,
/// hitungan naik hanya bila kunjungan terakhir di luar jendela
/// dedupe (redirect/dobel event tidak menggelembungkan hitungan).
/// Mengembalikan true bila ada perubahan yang perlu disimpan.
pub fn history_record(
    history: &mut Vec<HistoryEntry>,
    url: &str,
    title: &str,
    now_unix: i64,
) -> bool {
    let url = url.trim();
    if !history_recordable(url) {
        return false;
    }
    if let Some(entry) = history.iter_mut().find(|e| e.url == url) {
        let mut changed = false;
        if now_unix - entry.last_unix >= HISTORY_DEDUPE_SECS {
            entry.visits += 1;
            changed = true;
        }
        if now_unix > entry.last_unix {
            entry.last_unix = now_unix;
            changed = true;
        }
        if !title.trim().is_empty() && entry.title != title.trim() {
            entry.title = title.trim().to_string();
            changed = true;
        }
        return changed;
    }
    history.push(HistoryEntry {
        url: url.to_string(),
        title: if title.trim().is_empty() {
            url.to_string()
        } else {
            title.trim().to_string()
        },
        last_unix: now_unix,
        visits: 1,
    });
    // Batas jumlah: buang yang paling lama tidak dikunjungi.
    if history.len() > HISTORY_LIMIT {
        history.sort_by_key(|e| e.last_unix);
        let excess = history.len() - HISTORY_LIMIT;
        history.drain(..excess);
    }
    true
}

/// Perbarui judul entri history yang sudah ada (judul dokumen
/// sering datang setelah navigasi selesai). Tidak membuat entri
/// baru: kunjungan yang tidak tercatat (privat/toggle mati)
/// tidak boleh muncul hanya karena judulnya tiba.
pub fn history_update_title(history: &mut [HistoryEntry], url: &str, title: &str) -> bool {
    if title.trim().is_empty() {
        return false;
    }
    match history.iter_mut().find(|e| e.url == url.trim()) {
        Some(entry) if entry.title != title.trim() => {
            entry.title = title.trim().to_string();
            true
        }
        _ => false,
    }
}

/// Cari history: cocok judul/alamat, terbaru lebih dulu.
pub fn history_search<'a>(history: &'a [HistoryEntry], query: &str) -> Vec<&'a HistoryEntry> {
    let query = query.trim().to_lowercase();
    let mut hits: Vec<&HistoryEntry> = history
        .iter()
        .filter(|e| {
            query.is_empty()
                || e.title.to_lowercase().contains(&query)
                || e.url.to_lowercase().contains(&query)
        })
        .collect();
    hits.sort_by(|a, b| {
        b.last_unix
            .cmp(&a.last_unix)
            .then_with(|| b.visits.cmp(&a.visits))
    });
    hits
}

// ----------------------------------------------------------------
// Saran alamat
// ----------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub url: String,
    pub title: String,
    /// true = bookmark (ditandai bintang), false = history.
    pub bookmark: bool,
}

/// Saran alamat saat mengetik: bookmark yang cocok lebih dulu,
/// lalu history (sering + baru), URL dobel hanya muncul sekali
/// (versi bookmark menang). Query kosong tidak memberi saran.
/// History tidak disertakan bila toggle "jangan simpan history"
/// menyala — pemanggil mengosongkan daftar history-nya.
pub fn address_suggestions(
    bookmarks: &[Bookmark],
    history: &[HistoryEntry],
    query: &str,
    limit: usize,
) -> Vec<Suggestion> {
    let query = query.trim().to_lowercase();
    if query.is_empty() || limit == 0 {
        return Vec::new();
    }
    let matches = |title: &str, url: &str| {
        title.to_lowercase().contains(&query) || url.to_lowercase().contains(&query)
    };
    let mut out: Vec<Suggestion> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut bookmark_hits: Vec<&Bookmark> = bookmarks
        .iter()
        .filter(|b| matches(&b.title, &b.url))
        .collect();
    bookmark_hits.sort_by_key(|b| std::cmp::Reverse(b.created_unix));
    for bookmark in bookmark_hits {
        if seen.contains(&bookmark.url) {
            continue;
        }
        seen.push(bookmark.url.clone());
        out.push(Suggestion {
            url: bookmark.url.clone(),
            title: bookmark.title.clone(),
            bookmark: true,
        });
        if out.len() >= limit {
            return out;
        }
    }
    let mut history_hits: Vec<&HistoryEntry> = history
        .iter()
        .filter(|e| matches(&e.title, &e.url))
        .collect();
    // Sering dikunjungi dan baru lebih dulu.
    history_hits.sort_by(|a, b| {
        b.visits
            .cmp(&a.visits)
            .then_with(|| b.last_unix.cmp(&a.last_unix))
    });
    for entry in history_hits {
        if seen.contains(&entry.url) {
            continue;
        }
        seen.push(entry.url.clone());
        out.push(Suggestion {
            url: entry.url.clone(),
            title: entry.title.clone(),
            bookmark: false,
        });
        if out.len() >= limit {
            break;
        }
    }
    out
}

// ----------------------------------------------------------------
// Zoom
// ----------------------------------------------------------------

/// Langkah zoom standar persen (seperti peramban umum).
pub const ZOOM_STEPS: [u32; 17] = [
    25, 33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500,
];

/// Langkah berikutnya yang lebih besar dari persen sekarang
/// (nilai di luar langkah, mis. dari Ctrl+roda, dibulatkan ke
/// langkah terdekat berikutnya). Mentok di langkah terbesar.
pub fn zoom_in(percent: u32) -> u32 {
    ZOOM_STEPS
        .iter()
        .copied()
        .find(|step| *step > percent)
        .unwrap_or(*ZOOM_STEPS.last().unwrap())
}

pub fn zoom_out(percent: u32) -> u32 {
    ZOOM_STEPS
        .iter()
        .rev()
        .copied()
        .find(|step| *step < percent)
        .unwrap_or(ZOOM_STEPS[0])
}

/// Persen dari faktor WebView2 (1.0 = 100%), dibatasi wajar.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn zoom_percent_from_factor(factor: f64) -> u32 {
    if !factor.is_finite() || factor <= 0.0 {
        return 100;
    }
    ((factor * 100.0).round() as i64).clamp(25, 500) as u32
}

/// Zoom per-host disimpan hanya untuk tab biasa; tab privat
/// memakai zoom sesi yang tidak persisten.
pub fn should_persist_zoom(private: bool) -> bool {
    !private
}

// ----------------------------------------------------------------
// Unduhan
// ----------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Running,
    /// Antrean "Nanti" dialog unduhan (5.2): operasi WebView2
    /// sudah dimulai lalu dijeda segera, menunggu Mulai.
    Queued,
    Paused,
    Completed,
    Interrupted,
    Canceled,
}

impl DownloadStatus {
    pub fn label(self) -> &'static str {
        match self {
            DownloadStatus::Running => "mengunduh",
            DownloadStatus::Queued => "antre (dijeda)",
            DownloadStatus::Paused => "dijeda",
            DownloadStatus::Completed => "selesai",
            DownloadStatus::Interrupted => "terputus",
            DownloadStatus::Canceled => "dibatalkan",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(
            self,
            DownloadStatus::Running | DownloadStatus::Queued | DownloadStatus::Paused
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DownloadRecord {
    /// ID operasi unduhan sesi ini (0 untuk riwayat lama).
    #[serde(skip)]
    pub id: u64,
    pub file_name: String,
    /// Alamat sumber. Untuk unduhan privat TIDAK pernah masuk
    /// berkas persisten (catatan privat hanya hidup di memori).
    pub source_url: String,
    pub target_path: String,
    pub total_bytes: Option<u64>,
    pub received_bytes: u64,
    pub status: DownloadStatus,
    pub started_unix: i64,
    /// Tab privat: hanya tampil selama sesi berjalan, dibuang
    /// dari penyimpanan persisten.
    #[serde(skip)]
    pub private: bool,
    /// Alasan terputus dari WebView2, bila ada.
    pub interrupt_reason: String,
    /// Kategori unduhan gaya IDM (5.2): Compressed/Documents/
    /// Music/Programs/Video/General atau kustom pengguna.
    /// Riwayat lama tanpa field ini terbaca kosong.
    #[serde(default)]
    pub category: String,
}

impl Default for DownloadRecord {
    fn default() -> Self {
        DownloadRecord {
            id: 0,
            file_name: String::new(),
            source_url: String::new(),
            target_path: String::new(),
            total_bytes: None,
            received_bytes: 0,
            status: DownloadStatus::Interrupted,
            started_unix: 0,
            private: false,
            interrupt_reason: String::new(),
            category: String::new(),
        }
    }
}

/// Catatan yang boleh ditulis ke berkas riwayat: bukan privat,
/// dibatasi jumlah terbaru. Unduhan privat tidak meninggalkan
/// jejak alamat sumber di disk.
pub fn downloads_to_persist(downloads: &[DownloadRecord]) -> Vec<DownloadRecord> {
    let mut kept: Vec<DownloadRecord> = downloads.iter().filter(|d| !d.private).cloned().collect();
    if kept.len() > DOWNLOAD_LIMIT {
        kept.sort_by_key(|d| d.started_unix);
        let excess = kept.len() - DOWNLOAD_LIMIT;
        kept.drain(..excess);
    }
    kept
}

/// Persen progres 0..=100; None bila total tidak diketahui.
pub fn download_percent(received: u64, total: Option<u64>) -> Option<u32> {
    match total {
        Some(total) if total > 0 => {
            Some(((received.min(total) as u128 * 100) / total as u128) as u32)
        }
        _ => None,
    }
}

/// Ukuran terbaca: B/KB/MB/GB satu desimal (basis 1024).
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Kecepatan dari selisih byte dan waktu; None bila belum bisa
/// dihitung (baru mulai / waktu nol).
pub fn download_speed_bps(previous_received: u64, received: u64, elapsed_secs: f64) -> Option<f64> {
    if elapsed_secs < 0.2 || received <= previous_received {
        return None;
    }
    Some((received - previous_received) as f64 / elapsed_secs)
}

/// Sisa waktu perkiraan detik dari kecepatan saat ini.
pub fn download_eta_secs(received: u64, total: Option<u64>, speed_bps: Option<f64>) -> Option<u64> {
    let total = total?;
    let speed = speed_bps?;
    if speed <= 0.0 || received >= total {
        return None;
    }
    Some(((total - received) as f64 / speed).ceil() as u64)
}

/// Durasi ringkas "45 dtk" / "3 mnt 5 dtk" / "1 jam 2 mnt".
pub fn format_duration(secs: u64) -> String {
    if secs < 60 {
        format!("{secs} dtk")
    } else if secs < 3600 {
        format!("{} mnt {} dtk", secs / 60, secs % 60)
    } else {
        format!("{} jam {} mnt", secs / 3600, (secs % 3600) / 60)
    }
}

/// Baris progres jujur untuk panel unduhan, mis.
/// "45% — 12,0 MB dari 26,7 MB — 1,2 MB/dtk — sisa ±12 dtk
/// (perkiraan)". Total tidak diketahui dinyatakan apa adanya.
pub fn download_progress_text(received: u64, total: Option<u64>, speed_bps: Option<f64>) -> String {
    let mut parts: Vec<String> = Vec::new();
    match (download_percent(received, total), total) {
        (Some(percent), Some(total)) => parts.push(format!(
            "{percent}% — {} dari {}",
            format_bytes(received),
            format_bytes(total)
        )),
        _ => parts.push(format!(
            "{} (total tidak diketahui)",
            format_bytes(received)
        )),
    }
    if let Some(speed) = speed_bps {
        if speed > 0.0 {
            parts.push(format!("{}/dtk", format_bytes(speed.round() as u64)));
        }
    }
    if let Some(eta) = download_eta_secs(received, total, speed_bps) {
        parts.push(format!("sisa ±{} (perkiraan)", format_duration(eta)));
    }
    parts.join(" — ")
}

// ----------------------------------------------------------------
// Kategori unduhan gaya IDM (milestone 5.2)
// ----------------------------------------------------------------

/// Satu kategori unduhan: nama tampil, daftar ekstensi (tanpa
/// titik, huruf kecil; akhiran `*` = awalan, mis. `r0*` cocok
/// r00/r01 seperti IDM), dan subfolder di dalam Downloads
/// (kosong = langsung di Downloads, seperti General).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DownloadCategory {
    pub name: String,
    pub extensions: Vec<String>,
    pub subfolder: String,
}

/// Kategori bawaan persis konfigurasi IDM pemilik (screenshot
/// 2026-12-28): Compressed/Documents/Music/Programs/Video di
/// subfolder senama, General (sisanya) langsung di Downloads.
pub fn default_download_categories() -> Vec<DownloadCategory> {
    let cat = |name: &str, extensions: &str, subfolder: &str| DownloadCategory {
        name: name.to_string(),
        extensions: extensions.split_whitespace().map(str::to_string).collect(),
        subfolder: subfolder.to_string(),
    };
    vec![
        cat(
            "Compressed",
            "zip rar r0* r1* arj gz sit sitx sea ace bz2 7z",
            "Compressed",
        ),
        cat("Documents", "doc pdf ppt xls docx pptx", "Documents"),
        cat("Music", "mp3 wav wma mpa ra aac aif m4a tsa", "Music"),
        cat("Programs", "exe msi", "Programs"),
        cat(
            "Video",
            "avi mpg mpeg asf wmv mov qt rm mp4 flv m4v webm ogv ogg mkv ts",
            "Video",
        ),
        cat("General", "", ""),
    ]
}

/// Normalisasi satu entri ekstensi dari kolom edit: buang titik
/// depan, huruf kecil, trim. Kosong = tidak sah.
pub fn normalize_extension(raw: &str) -> Option<String> {
    let ext = raw.trim().trim_start_matches('.').to_lowercase();
    if ext.is_empty() {
        None
    } else {
        Some(ext)
    }
}

/// Parse kolom ekstensi edit (pisah spasi/koma/titik koma)
/// jadi daftar ternormalisasi tanpa dobel, urutan dipertahankan.
pub fn parse_extensions(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in text.split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
        if let Some(ext) = normalize_extension(part) {
            if !out.contains(&ext) {
                out.push(ext);
            }
        }
    }
    out
}

/// Ekstensi kandidat dari nama berkas akhir: huruf kecil,
/// tanpa query/fragment URL. `.tar.gz` memberi kandidat
/// majemuk "tar.gz" lebih dulu lalu "gz". Berkas tanpa
/// ekstensi / nama titik di depan saja = kosong.
pub fn file_extensions(file_name: &str) -> Vec<String> {
    let name = file_name
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim()
        .to_lowercase();
    let mut parts: Vec<&str> = name.split('.').collect();
    if parts.len() < 2 {
        return Vec::new();
    }
    let last = parts.pop().unwrap_or("");
    if last.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    if parts.last().map(|p| *p == "tar").unwrap_or(false) && parts.len() >= 2 {
        out.push(format!("tar.{last}"));
    }
    out.push(last.to_string());
    out
}

/// Satu entri ekstensi kategori cocok dengan ekstensi berkas?
/// Entri `r0*` = awalan; selain itu cocok persis.
fn extension_matches(entry: &str, ext: &str) -> bool {
    match entry.strip_suffix('*') {
        Some(prefix) => !prefix.is_empty() && ext.starts_with(prefix),
        None => entry == ext,
    }
}

/// Indeks kategori untuk nama berkas: kategori pertama yang
/// ekstensinya cocok; tidak ada yang cocok = kategori
/// ber-ekstensi kosong terakhir (General), atau kategori
/// terakhir bila semua punya ekstensi. Daftar kosong = None.
pub fn category_index_for(categories: &[DownloadCategory], file_name: &str) -> Option<usize> {
    if categories.is_empty() {
        return None;
    }
    let exts = file_extensions(file_name);
    for ext in &exts {
        for (index, category) in categories.iter().enumerate() {
            if category
                .extensions
                .iter()
                .any(|entry| extension_matches(entry, ext))
            {
                return Some(index);
            }
        }
    }
    // Majemuk tar.gz: bila gz sudah dihapus pengguna dari
    // Compressed, arsip tar tetap Compressed bila kategori itu
    // masih ada (keputusan 5.2, dinyatakan di docs).
    if exts.iter().any(|e| e.starts_with("tar.")) {
        if let Some(index) = categories
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case("Compressed"))
        {
            return Some(index);
        }
    }
    categories
        .iter()
        .rposition(|c| c.extensions.is_empty())
        .or(Some(categories.len() - 1))
}

/// Subfolder kategori sah? Relatif di dalam Downloads:
/// tanpa path absolut/drive, tanpa `..`, tanpa karakter
/// terlarang Windows. Kosong sah (= Downloads langsung).
/// Subfolder bersarang "Video/Anime" sah.
pub fn validate_subfolder(subfolder: &str) -> Result<(), String> {
    let sub = subfolder.trim();
    if sub.is_empty() {
        return Ok(());
    }
    if sub.starts_with(['/', '\\']) || sub.contains(':') {
        return Err(format!(
            "subfolder \"{sub}\" harus relatif di dalam Downloads, bukan path absolut"
        ));
    }
    for part in sub.split(['/', '\\']) {
        if part.is_empty() || part == "." || part == ".." {
            return Err(format!(
                "subfolder \"{sub}\" mengandung bagian path tidak sah"
            ));
        }
        if part
            .chars()
            .any(|c| matches!(c, '<' | '>' | '"' | '|' | '?' | '*') || (c as u32) < 0x20)
        {
            return Err(format!(
                "subfolder \"{sub}\" mengandung karakter terlarang Windows"
            ));
        }
        if part.ends_with([' ', '.']) {
            return Err(format!(
                "subfolder \"{sub}\" tidak boleh berakhir spasi/titik"
            ));
        }
    }
    Ok(())
}

/// Validasi seluruh daftar kategori; mengembalikan semua
/// masalah (kosong = sah): nama kosong/dobel, ekstensi
/// dobel antar kategori / pola tidak sah, subfolder tidak
/// sah. Penolakan tidak diam-diam: UI menampilkan daftar ini.
pub fn validate_categories(categories: &[DownloadCategory]) -> Vec<String> {
    let mut errors = Vec::new();
    if categories.is_empty() {
        errors.push("daftar kategori kosong".to_string());
        return errors;
    }
    let mut names: Vec<String> = Vec::new();
    let mut seen_ext: Vec<(String, String)> = Vec::new();
    for category in categories {
        let name = category.name.trim();
        if name.is_empty() {
            errors.push("ada kategori tanpa nama".to_string());
        } else if names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            errors.push(format!("nama kategori \"{name}\" dobel"));
        } else {
            names.push(name.to_string());
        }
        if let Err(e) = validate_subfolder(&category.subfolder) {
            errors.push(format!("kategori \"{name}\": {e}"));
        }
        for entry in &category.extensions {
            let entry = entry.trim().to_lowercase();
            let core = entry.strip_suffix('*').unwrap_or(&entry);
            if core.is_empty()
                || !core
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
                || entry.matches('*').count() > 1
            {
                errors.push(format!(
                    "kategori \"{name}\": ekstensi \"{entry}\" tidak sah"
                ));
                continue;
            }
            if let Some((_, owner)) = seen_ext.iter().find(|(e, _)| *e == entry) {
                errors.push(format!(
                    "ekstensi \"{entry}\" dobel di kategori \"{owner}\" dan \"{name}\""
                ));
            } else {
                seen_ext.push((entry, name.to_string()));
            }
        }
    }
    errors
}

/// Nama berkas aman untuk Windows: buang pemisah path dan
/// karakter terlarang, titik/spasi akhir, nama cadangan
/// (CON/PRN/AUX/NUL/COM1../LPT1..) diberi awalan `_`.
/// Kosong setelah dibersihkan = "unduhan".
pub fn sanitize_file_name(raw: &str) -> String {
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim()
        .trim_end_matches([' ', '.']);
    let cleaned: String = base
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') || (c as u32) < 0x20 {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches([' ', '.']).to_string();
    if cleaned.is_empty() {
        return "unduhan".to_string();
    }
    let stem = cleaned.split('.').next().unwrap_or("").to_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem[3..].chars().all(|c| c.is_ascii_digit()));
    if reserved {
        format!("_{cleaned}")
    } else {
        cleaned
    }
}

/// Nama berkas edit pengguna sah? Kosong / mengandung pemisah
/// path / karakter terlarang ditolak dengan alasan (dialog
/// menampilkan, tombol unduh nonaktif) — tidak diam-diam
/// diubah.
pub fn validate_file_name(name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("nama berkas kosong".to_string());
    }
    if name.contains(['/', '\\']) {
        return Err("nama berkas tidak boleh mengandung pemisah folder".to_string());
    }
    if name
        .chars()
        .any(|c| matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') || (c as u32) < 0x20)
    {
        return Err("nama berkas mengandung karakter terlarang Windows".to_string());
    }
    if name.ends_with([' ', '.']) {
        return Err("nama berkas tidak boleh berakhir spasi/titik".to_string());
    }
    Ok(())
}

/// Nama unik di folder tujuan: "nama.ext", "nama (1).ext",
/// dst. `.tar.gz` dipertahankan utuh: "nama (1).tar.gz".
/// `exists` memeriksa keberadaan di folder tujuan.
pub fn unique_file_name(file_name: &str, exists: impl Fn(&str) -> bool) -> String {
    if !exists(file_name) {
        return file_name.to_string();
    }
    let lower = file_name.to_lowercase();
    let (stem, ext) = if lower.ends_with(".tar.gz")
        || lower.ends_with(".tar.bz2")
        || lower.ends_with(".tar.xz")
    {
        let cut = file_name.len() - 7;
        (&file_name[..cut], &file_name[cut..])
    } else {
        match file_name.rfind('.') {
            Some(dot) if dot > 0 => (&file_name[..dot], &file_name[dot..]),
            _ => (file_name, ""),
        }
    };
    for n in 1..1000 {
        let candidate = format!("{stem} ({n}){ext}");
        if !exists(&candidate) {
            return candidate;
        }
    }
    file_name.to_string()
}

/// Keputusan shell atas dialog unduhan (5.2) yang diteruskan
/// ke lapisan WebView2: tujuan akhir + kategori + antre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadDecision {
    pub target_path: String,
    pub file_name: String,
    pub category: String,
    /// true = "Nanti": mulai lalu jeda segera (antre).
    pub queued: bool,
}

/// Keadaan dialog unduhan yang menunggu jawaban: antre FIFO,
/// satu tampil, sisanya menunggu. Timeout 5 menit per dialog
/// yang tampil (dihitung sejak tampil, bukan sejak tiba)
/// lalu batal + log supaya deferral tidak menggantung.
pub const DOWNLOAD_DIALOG_TIMEOUT_SECS: u64 = 300;

// ----------------------------------------------------------------
// Keputusan privat lain
// ----------------------------------------------------------------

/// Tab privat tidak masuk session restore.
pub fn should_persist_session_tab(private: bool) -> bool {
    !private
}

/// Tab baru dari halaman mewarisi sifat privat tab sumbernya.
pub fn inherit_private(source_private: bool) -> bool {
    source_private
}

/// Izin "selalu" dari tab privat hanya berlaku sesi privat,
/// tidak ditulis ke config.
pub fn should_persist_permission(private: bool) -> bool {
    !private
}

/// Label aman untuk log: judul/URL tab privat disamarkan.
pub fn log_tab_label(private: bool, title: &str) -> String {
    if private {
        "tab privat".to_string()
    } else {
        title.to_string()
    }
}

/// Sesi privat berakhir saat tab privat terakhir ditutup:
/// profil InPrivate WebView2 dibersihkan dan keputusan izin
/// sesi privat dibuang.
pub fn private_session_ended(private_tabs_before: usize, private_tabs_after: usize) -> bool {
    private_tabs_before > 0 && private_tabs_after == 0
}

// ----------------------------------------------------------------
// Find in page
// ----------------------------------------------------------------

/// Label hitungan hasil find: "3/12", "tidak ditemukan", atau
/// "12 hasil" bila indeks aktif tidak diketahui (jalur JS).
pub fn find_count_label(active: Option<i32>, count: i32) -> String {
    if count <= 0 {
        "tidak ditemukan".to_string()
    } else {
        match active {
            // Indeks WebView2 mulai dari 0; tampilkan mulai 1.
            Some(index) if index >= 0 => format!("{}/{count}", index + 1),
            _ => format!("{count} hasil"),
        }
    }
}

/// Script find cadangan bila API Find WebView2 tidak tersedia:
/// hitung kemunculan di teks dokumen utama (iframe tidak ikut —
/// batas dinyatakan di docs) lalu lompat dengan window.find.
/// Mengembalikan JSON {"count":N,"found":bool}.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn find_js_script(term: &str, backwards: bool) -> String {
    let term_json = serde_json::to_string(term).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        "(function(){{var term={term_json};if(!term)return JSON.stringify({{count:0,found:false}});\
var text=(document.body?document.body.innerText:'')||'';\
var hay=text.toLowerCase(),needle=term.toLowerCase(),count=0,pos=0;\
while(true){{var at=hay.indexOf(needle,pos);if(at<0)break;count++;pos=at+Math.max(needle.length,1);}}\
var found=false;try{{found=window.find(term,false,{backwards},true,false,true,false);}}catch(e){{}}\
return JSON.stringify({{count:count,found:!!found}});}})()"
    )
}

/// Parse hasil script find cadangan.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_find_js_result(raw: &str) -> Result<(i32, bool), String> {
    // ExecuteScript mengembalikan JSON ter-encode ganda untuk
    // string: "\"{...}\"" — buka satu lapis bila perlu.
    let text: String = match serde_json::from_str::<String>(raw) {
        Ok(inner) => inner,
        Err(_) => raw.to_string(),
    };
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("hasil find tidak terbaca: {e}"))?;
    let count = value
        .get("count")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| "hasil find tanpa hitungan".to_string())? as i32;
    let found = value
        .get("found")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    Ok((count, found))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bookmark(url: &str, title: &str, created: i64) -> Bookmark {
        Bookmark {
            url: url.to_string(),
            title: title.to_string(),
            created_unix: created,
        }
    }

    fn history_entry(url: &str, title: &str, last: i64, visits: u64) -> HistoryEntry {
        HistoryEntry {
            url: url.to_string(),
            title: title.to_string(),
            last_unix: last,
            visits,
        }
    }

    #[test]
    fn bookmark_add_dedupe_edit_remove_search() {
        let mut bookmarks = Vec::new();
        assert_eq!(
            bookmark_add(&mut bookmarks, "https://youtube.com", "YouTube", 10),
            BookmarkAdd::Added
        );
        // URL sama tidak dobel, judul lama tidak ditimpa diam-diam.
        assert_eq!(
            bookmark_add(&mut bookmarks, "https://youtube.com", "Judul lain", 20),
            BookmarkAdd::AlreadyExists
        );
        assert_eq!(bookmarks.len(), 1);
        assert_eq!(bookmarks[0].title, "YouTube");
        bookmark_add(&mut bookmarks, "https://github.com", "GitHub", 30);
        assert!(bookmark_rename(
            &mut bookmarks,
            "https://youtube.com",
            "YT Musik"
        ));
        assert!(!bookmark_rename(
            &mut bookmarks,
            "https://youtube.com",
            "  "
        ));
        assert!(!bookmark_rename(
            &mut bookmarks,
            "https://tidak-ada.example",
            "X"
        ));
        assert_eq!(bookmark_search(&bookmarks, "yt").len(), 1);
        assert_eq!(bookmark_search(&bookmarks, "GIT").len(), 1);
        assert_eq!(bookmark_search(&bookmarks, "").len(), 2);
        assert!(bookmark_remove(&mut bookmarks, "https://youtube.com"));
        assert!(!bookmark_remove(&mut bookmarks, "https://youtube.com"));
        assert_eq!(bookmarks.len(), 1);
    }

    #[test]
    fn history_record_dedupe_revisit_and_cap() {
        let mut history = Vec::new();
        assert!(history_record(
            &mut history,
            "https://detik.com/",
            "Detik",
            1000
        ));
        // Event dobel dalam jendela dedupe: hitungan tidak naik.
        history_record(&mut history, "https://detik.com/", "Detik", 1005);
        assert_eq!(history[0].visits, 1);
        assert_eq!(history[0].last_unix, 1005);
        // Kunjungan ulang di luar jendela: hitungan naik, waktu baru.
        history_record(&mut history, "https://detik.com/", "Detikcom", 2000);
        assert_eq!(history[0].visits, 2);
        assert_eq!(history[0].title, "Detikcom");
        // Skema internal tidak dicatat.
        assert!(!history_record(&mut history, "about:blank", "", 2000));
        assert!(!history_record(&mut history, "", "", 2000));
        // Judul susulan hanya memperbarui entri yang sudah ada.
        assert!(history_update_title(
            &mut history,
            "https://detik.com/",
            "Detik Baru"
        ));
        assert!(!history_update_title(
            &mut history,
            "https://belum-ada.example/",
            "X"
        ));
        // Batas jumlah: tertua dibuang.
        let mut big: Vec<HistoryEntry> = (0..HISTORY_LIMIT)
            .map(|i| history_entry(&format!("https://situs-{i}.example/"), "Situs", i as i64, 1))
            .collect();
        history_record(&mut big, "https://baru.example/", "Baru", 999_999);
        assert_eq!(big.len(), HISTORY_LIMIT);
        assert!(big.iter().all(|e| e.url != "https://situs-0.example/"));
        assert!(big.iter().any(|e| e.url == "https://baru.example/"));
    }

    #[test]
    fn history_toggle_and_private_never_record() {
        assert!(should_record_history(false, false, "https://detik.com/"));
        assert!(!should_record_history(true, false, "https://detik.com/"));
        assert!(!should_record_history(false, true, "https://detik.com/"));
        assert!(!should_record_history(false, false, "about:blank"));
    }

    #[test]
    fn suggestions_bookmarks_before_history_deduped() {
        let bookmarks = vec![
            bookmark("https://youtube.com", "YouTube", 10),
            bookmark("https://music.youtube.com", "YouTube Music", 20),
        ];
        let history = vec![
            history_entry("https://youtube.com", "YouTube", 500, 99),
            history_entry("https://www.youtube.com/watch", "Video", 400, 5),
            history_entry("https://detik.com", "Detik", 600, 50),
        ];
        let suggestions = address_suggestions(&bookmarks, &history, "you", 8);
        // Bookmark dulu (terbaru di antara bookmark), URL dobel
        // history youtube.com tidak muncul dua kali.
        assert_eq!(suggestions.len(), 3);
        assert!(suggestions[0].bookmark);
        assert_eq!(suggestions[0].url, "https://music.youtube.com");
        assert!(suggestions[1].bookmark);
        assert!(!suggestions[2].bookmark);
        assert_eq!(suggestions[2].url, "https://www.youtube.com/watch");
        // Query kosong / tidak cocok: tanpa saran.
        assert!(address_suggestions(&bookmarks, &history, "", 8).is_empty());
        assert!(address_suggestions(&bookmarks, &history, "zzz", 8).is_empty());
        // Toggle history mati = pemanggil mengosongkan history,
        // saran bookmark tetap muncul.
        let only_bookmarks = address_suggestions(&bookmarks, &[], "you", 8);
        assert_eq!(only_bookmarks.len(), 2);
        assert!(only_bookmarks.iter().all(|s| s.bookmark));
    }

    #[test]
    fn zoom_steps_and_factor() {
        assert_eq!(zoom_in(100), 110);
        assert_eq!(zoom_in(90), 100);
        assert_eq!(zoom_in(500), 500);
        assert_eq!(zoom_in(105), 110);
        assert_eq!(zoom_out(100), 90);
        assert_eq!(zoom_out(25), 25);
        assert_eq!(zoom_out(105), 100);
        assert_eq!(zoom_percent_from_factor(1.0), 100);
        assert_eq!(zoom_percent_from_factor(1.25), 125);
        assert_eq!(zoom_percent_from_factor(0.0), 100);
        assert_eq!(zoom_percent_from_factor(f64::NAN), 100);
    }

    #[test]
    fn download_progress_speed_eta_format() {
        assert_eq!(download_percent(50, Some(200)), Some(25));
        assert_eq!(download_percent(300, Some(200)), Some(100));
        assert_eq!(download_percent(50, None), None);
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(26_700_000), "25.5 MB");
        assert_eq!(download_speed_bps(0, 1000, 0.1), None);
        assert_eq!(download_speed_bps(1000, 3000, 2.0), Some(1000.0));
        assert_eq!(download_eta_secs(0, Some(10_000), Some(1000.0)), Some(10));
        assert_eq!(download_eta_secs(10_000, Some(10_000), Some(1000.0)), None);
        assert_eq!(format_duration(45), "45 dtk");
        assert_eq!(format_duration(185), "3 mnt 5 dtk");
        let text = download_progress_text(12_000_000, Some(26_700_000), Some(1_200_000.0));
        assert!(text.contains("44%"), "{text}");
        assert!(text.contains("perkiraan"), "{text}");
        let unknown = download_progress_text(1000, None, None);
        assert!(unknown.contains("total tidak diketahui"), "{unknown}");
    }

    #[test]
    fn private_decisions_and_persistence_filters() {
        assert!(!should_persist_session_tab(true));
        assert!(should_persist_session_tab(false));
        assert!(inherit_private(true));
        assert!(!inherit_private(false));
        assert!(!should_persist_zoom(true));
        assert!(!should_persist_permission(true));
        assert_eq!(log_tab_label(true, "Judul Rahasia"), "tab privat");
        assert_eq!(log_tab_label(false, "Judul"), "Judul");
        assert!(private_session_ended(1, 0));
        assert!(!private_session_ended(2, 1));
        assert!(!private_session_ended(0, 0));
        // Unduhan privat tidak masuk berkas riwayat.
        let downloads = vec![
            DownloadRecord {
                file_name: "biasa.zip".into(),
                source_url: "https://example.com/biasa.zip".into(),
                private: false,
                ..DownloadRecord::default()
            },
            DownloadRecord {
                file_name: "privat.zip".into(),
                source_url: "https://rahasia.example/privat.zip".into(),
                private: true,
                ..DownloadRecord::default()
            },
        ];
        let persisted = downloads_to_persist(&downloads);
        assert_eq!(persisted.len(), 1);
        assert_eq!(persisted[0].file_name, "biasa.zip");
    }

    #[test]
    fn download_categories_idm_mapping() {
        let cats = default_download_categories();
        let name = |file: &str| cats[category_index_for(&cats, file).unwrap()].name.as_str();
        assert_eq!(name("kalkulator-v0.1.1-windows-x64.zip"), "Compressed");
        assert_eq!(name("arsip.RAR"), "Compressed");
        assert_eq!(name("bagian.r00"), "Compressed");
        assert_eq!(name("bagian.r15"), "Compressed");
        assert_eq!(name("sumber.tar.gz"), "Compressed");
        assert_eq!(name("laporan.PDF"), "Documents");
        assert_eq!(name("lagu.Mp3"), "Music");
        assert_eq!(name("setup.exe"), "Programs");
        assert_eq!(name("film.MKV"), "Video");
        assert_eq!(name("catatan.txt"), "General");
        assert_eq!(name("tanpa-ekstensi"), "General");
        assert_eq!(name("berkas."), "General");
        // Query URL tidak mengacaukan ekstensi nama akhir.
        assert_eq!(file_extensions("film.mp4?token=abc"), vec!["mp4"]);
        assert_eq!(file_extensions("sumber.tar.gz"), vec!["tar.gz", "gz"]);
        assert!(file_extensions("tanpa").is_empty());
        // Subfolder bawaan persis IDM, General langsung Downloads.
        assert_eq!(cats[0].subfolder, "Compressed");
        assert_eq!(cats[5].subfolder, "");
        assert!(validate_categories(&cats).is_empty());
    }

    #[test]
    fn download_category_validation() {
        assert!(validate_subfolder("").is_ok());
        assert!(validate_subfolder("Video/Anime").is_ok());
        assert!(validate_subfolder("../luar").is_err());
        assert!(validate_subfolder("/absolut").is_err());
        assert!(validate_subfolder("C:\\Downloads").is_err());
        assert!(validate_subfolder("Video//Anime").is_err());
        assert!(validate_subfolder("nama?").is_err());
        let mut cats = default_download_categories();
        cats.push(DownloadCategory {
            name: "Arsip".into(),
            extensions: vec!["zip".into()],
            subfolder: "../luar".into(),
        });
        let errors = validate_categories(&cats);
        assert!(errors.iter().any(|e| e.contains("dobel")), "{errors:?}");
        assert!(
            errors
                .iter()
                .any(|e| e.contains("relatif") || e.contains("tidak sah")),
            "{errors:?}"
        );
        assert_eq!(
            parse_extensions(" .ZIP, rar; zip 7z "),
            vec!["zip", "rar", "7z"]
        );
    }

    #[test]
    fn download_file_name_sanitize_unique() {
        assert_eq!(sanitize_file_name("a/b\\c:d?.zip"), "c_d_.zip");
        assert_eq!(sanitize_file_name("CON.txt"), "_CON.txt");
        assert_eq!(sanitize_file_name("  "), "unduhan");
        assert!(validate_file_name("nama.zip").is_ok());
        assert!(validate_file_name("").is_err());
        assert!(validate_file_name("a/b.zip").is_err());
        let existing = ["nama.zip", "nama (1).zip", "sumber.tar.gz"];
        assert_eq!(
            unique_file_name("nama.zip", |n| existing.contains(&n)),
            "nama (2).zip"
        );
        assert_eq!(
            unique_file_name("sumber.tar.gz", |n| existing.contains(&n)),
            "sumber (1).tar.gz"
        );
        assert_eq!(unique_file_name("baru.mp3", |_| false), "baru.mp3");
        assert_eq!(DownloadStatus::Queued.label(), "antre (dijeda)");
        assert!(DownloadStatus::Queued.is_active());
    }

    #[test]
    fn find_label_and_js_script() {
        assert_eq!(find_count_label(Some(2), 12), "3/12");
        assert_eq!(find_count_label(None, 12), "12 hasil");
        assert_eq!(find_count_label(Some(-1), 0), "tidak ditemukan");
        let script = find_js_script("a\"b\\c", true);
        // Term ter-escape JSON, arah mundur diteruskan.
        assert!(script.contains(r#""a\"b\\c""#), "{script}");
        assert!(script.contains("window.find(term,false,true"), "{script}");
        let (count, found) =
            parse_find_js_result("\"{\\\"count\\\":3,\\\"found\\\":true}\"").unwrap();
        assert_eq!((count, found), (3, true));
        assert!(parse_find_js_result("bukan json").is_err());
    }
}
