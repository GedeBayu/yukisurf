//! Lapisan mesin web.
//!
//! Windows: WebView2 asli lewat `webview2-com` (API COM penuh, dibutuhkan
//! adblock milestone 2 untuk cegat request dan injeksi scriptlet).
//! Platform lain: stub dengan API yang sama supaya logika shell dan tes
//! tetap bisa dikompilasi/dijalankan di Linux. Stub TIDAK merender web;
//! UI menampilkan pemberitahuan jujur soal itu.

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::Arc;

use crate::adblock::AdblockShared;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    NewTab,
    CloseTab,
    FocusAddress,
    Reload,
    NextTab,
    PrevTab,
    TabIndex(usize),
    /// Ctrl+Shift+H: kunci toolbar tampil / kembali otomatis
    /// (milestone 4.1). Harus bekerja juga saat toolbar sembunyi
    /// dan fokus di halaman.
    ToggleToolbarLock,
    /// Ctrl+D: bookmark halaman aktif (milestone 5).
    Bookmark,
    /// Ctrl+H: panel history (milestone 5).
    History,
    /// Ctrl+J: panel unduhan (milestone 5).
    Downloads,
    /// Ctrl+F: cari di halaman (milestone 5).
    Find,
    /// Ctrl+Plus: zoom naik satu langkah (milestone 5).
    ZoomIn,
    /// Ctrl+Minus: zoom turun satu langkah.
    ZoomOut,
    /// Ctrl+0: zoom kembali 100%.
    ZoomReset,
    /// Ctrl+Shift+N: tab privat baru (milestone 5).
    PrivateTab,
}

#[derive(Debug)]
#[allow(dead_code)]
pub enum WebEvent {
    Title {
        id: u64,
        title: String,
    },
    Source {
        id: u64,
        url: String,
    },
    NavStarting {
        id: u64,
        url: String,
        /// Navigasi dipicu klik/aksi pengguna di halaman
        /// (IsUserInitiated WebView2); false = skrip/redirect.
        /// Dipakai penjaga tab asal-popup 6.1.
        user_initiated: bool,
    },
    NavCompleted {
        id: u64,
        success: bool,
        error: Option<String>,
    },
    History {
        id: u64,
        can_back: bool,
        can_forward: bool,
    },
    /// Jendela baru dari tab `id`: tab baru mewarisi sifat
    /// privat tab sumbernya (milestone 5).
    NewWindow {
        id: u64,
        url: String,
    },
    PermissionDenied {
        id: u64,
        kind: String,
        uri: String,
    },
    /// Situs meminta izin yang belum ada keputusan tersimpannya;
    /// shell menampilkan panel pilihan, deferral WebView2 menunggu
    /// (timeout aman di shell = tolak).
    PermissionRequest {
        id: u64,
        req_id: u64,
        kind_code: i32,
        kind: String,
        host: String,
        uri: String,
    },
    /// Element picker: pengguna mengklik elemen (pratinjau sudah
    /// disembunyikan di halaman, menunggu Simpan/Batal di shell).
    PickerPicked {
        id: u64,
        host: String,
        node: crate::adblock::PickerNode,
        ancestors: Vec<crate::adblock::PickerNode>,
    },
    PickerCancelled {
        id: u64,
    },
    /// Unduhan dimulai (milestone 5 download manager). Untuk
    /// tab privat, shell tidak mencatat alamat sumber ke berkas
    /// persisten/log.
    DownloadStarted {
        download_id: u64,
        tab_id: u64,
        file_name: String,
        source_url: String,
        target_path: String,
        total_bytes: Option<u64>,
        private: bool,
        /// Kategori gaya IDM hasil keputusan shell (5.2).
        category: String,
        /// true = antrean "Nanti" (dijeda segera).
        queued: bool,
    },
    /// Unduhan menunggu keputusan dialog gaya IDM (5.2):
    /// deferral DownloadStarting ditahan di lapisan web
    /// sampai shell menjawab resolve_download. Shell yang
    /// menentukan kategori/folder dari config pengguna.
    DownloadPrompt {
        req_id: u64,
        download_id: u64,
        tab_id: u64,
        file_name: String,
        source_url: String,
        total_bytes: Option<u64>,
        private: bool,
    },
    /// Progres/keadaan unduhan berubah (diredam di lapisan web
    /// agar tidak membanjiri shell).
    DownloadProgress {
        download_id: u64,
        received_bytes: u64,
        total_bytes: Option<u64>,
        status: crate::daily::DownloadStatus,
        interrupt_reason: String,
    },
    /// Unduhan gagal dimulai; `private` agar log tidak menyebut
    /// alamat privat.
    DownloadError {
        tab_id: u64,
        message: String,
        private: bool,
    },
    /// Hasil find-in-page: indeks aktif (mulai 0) dan jumlah
    /// hasil; indeks None pada jalur JS cadangan.
    FindResult {
        id: u64,
        active: Option<i32>,
        count: i32,
        error: Option<String>,
    },
    /// Zoom tab berubah (termasuk Ctrl+roda di halaman).
    ZoomChanged {
        id: u64,
        percent: u32,
    },
    Favicon {
        id: u64,
        png: Vec<u8>,
    },
    ProcessFailed {
        id: u64,
        kind: String,
    },
    Shortcut(Shortcut),
    /// Keadaan audio dokumen berubah (Mode Beku: tab audio tidak
    /// pernah dibekukan, dari web mana pun).
    AudioChanged {
        id: u64,
        playing: bool,
    },
    /// Hasil TrySuspend asinkron. Gagal dicatat spesifik di shell,
    /// tidak diam-diam.
    SuspendResult {
        id: u64,
        success: bool,
        error: Option<String>,
    },
    /// Hasil mentah polling media mini player (JSON dari halaman).
    MediaInfo {
        id: u64,
        raw: Result<String, String>,
    },
    /// Hasil mentah aksi kontrol media mini player.
    MediaControl {
        id: u64,
        action: crate::freeze::MediaAction,
        raw: Result<String, String>,
    },
    /// Satu request diblokir adblock (untuk penghitung + log).
    Blocked {
        id: u64,
        source_host: String,
        url: String,
        kind: String,
    },
    /// Scriptlet adblock disuntik untuk dokumen ini (diagnostik
    /// log + panel perisai). `names` kosong berarti tidak ada.
    Scriptlets {
        id: u64,
        host: String,
        names: Vec<String>,
    },
    /// Hasil injeksi script auto-scroll Shorts (v0.1.1):
    /// error None = berhasil. Shell hanya mencatat kegagalan
    /// (sekali per tab sampai berhasil lagi), tanpa URL privat.
    ShortsInjectResult {
        id: u64,
        error: Option<String>,
    },
    /// Hasil "Hapus data situs ini" (v0.1.3): cookie host +
    /// domain induk terdekat dihapus satu per satu.
    SiteDataCleared {
        id: u64,
        host: String,
        deleted: usize,
        error: Option<String>,
    },
    Log(String),
}

pub type EventTx = Sender<WebEvent>;

#[cfg(windows)]
fn emit(tx: &EventTx, ctx: &egui::Context, event: WebEvent) {
    let _ = tx.send(event);
    ctx.request_repaint();
}

/// Domain cookie yang dibersihkan tombol "Hapus data situs
/// ini": host itu sendiri + domain induk terdekat (cookie
/// login YouTube hidup di .youtube.com, bukan hanya
/// www.youtube.com). Induk hanya bila sisa label masih
/// domain registrable sederhana; akhiran dua label umum
/// (co.id, co.uk, com.au, ...) tidak pernah dibersihkan
/// sebagai induk agar situs lain tidak ikut terhapus.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn cookie_domains_to_clear(host: &str) -> Vec<String> {
    let host = host.trim().trim_end_matches('.').to_lowercase();
    if host.is_empty() || !host.contains('.') {
        return if host.is_empty() {
            Vec::new()
        } else {
            vec![host]
        };
    }
    let labels: Vec<&str> = host.split('.').collect();
    let mut out = vec![host.clone()];
    const TWO_LABEL_SUFFIXES: &[&str] = &[
        "co.id", "or.id", "ac.id", "sch.id", "go.id", "co.uk", "org.uk", "com.au", "net.au",
        "co.jp", "com.br", "co.kr", "com.sg", "com.my",
    ];
    let min_labels = if TWO_LABEL_SUFFIXES
        .iter()
        .any(|s| host == *s || host.ends_with(&format!(".{s}")))
    {
        3
    } else {
        2
    };
    if labels.len() > min_labels {
        out.push(labels[1..].join("."));
    }
    out
}

/// Keputusan konfirmasi dua langkah hapus data situs:
/// klik pertama mengarm host yang sama, klik kedua pada
/// host yang sama mengeksekusi; host beda/private tidak
/// pernah mengeksekusi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearSiteAction {
    Arm,
    Execute,
    Blocked,
}

pub fn clear_site_action(armed_host: Option<&str>, host: &str, private: bool) -> ClearSiteAction {
    if private || host.is_empty() {
        ClearSiteAction::Blocked
    } else if armed_host == Some(host) {
        ClearSiteAction::Execute
    } else {
        ClearSiteAction::Arm
    }
}

/// Buka URL di browser bawaan sistem (untuk halaman unduh runtime).
pub fn open_external(url: &str) -> Result<(), String> {
    imp::open_external(url)
}

pub struct Engine {
    inner: imp::Engine,
}

impl Engine {
    /// Versi runtime WebView2 terpasang, atau alasan tidak tersedia.
    /// Di Windows LTSC runtime belum tentu ada; pemanggil menampilkan
    /// halaman bantuan, tidak menginstal apa pun otomatis.
    pub fn runtime_version() -> Result<String, String> {
        imp::runtime_version()
    }

    pub fn new(
        hwnd: isize,
        profile_dir: PathBuf,
        tx: EventTx,
        ctx: egui::Context,
        adblock: Arc<AdblockShared>,
    ) -> Result<Engine, String> {
        Ok(Engine {
            inner: imp::Engine::new(hwnd, profile_dir, tx, ctx, adblock)?,
        })
    }

    /// Buat tab; `private` memakai profil InPrivate resmi
    /// WebView2 yang terpisah dari profil biasa (milestone 5).
    /// Bila runtime tidak mendukung InPrivate, tab privat gagal
    /// dibuat dengan alasan jelas — tidak diam-diam jadi tab
    /// biasa.
    pub fn create_tab(&self, id: u64, url: &str, private: bool) -> Result<TabView, String> {
        Ok(TabView {
            inner: self.inner.create_tab(id, url, private)?,
        })
    }

    /// Jeda/lanjut/batal unduhan berjalan (ICoreWebView2
    /// DownloadOperation). Kegagalan dikembalikan untuk dicatat
    /// dan ditampilkan, tidak diam-diam.
    pub fn download_pause(&self, download_id: u64) -> Result<(), String> {
        self.inner.download_pause(download_id)
    }

    pub fn download_resume(&self, download_id: u64) -> Result<(), String> {
        self.inner.download_resume(download_id)
    }

    pub fn download_cancel(&self, download_id: u64) -> Result<(), String> {
        self.inner.download_cancel(download_id)
    }

    /// Jawab dialog unduhan yang menunggu (5.2): Some =
    /// unduh/antre ke tujuan keputusan shell, None = batal.
    /// False bila permintaan sudah tidak menunggu.
    pub fn resolve_download(
        &self,
        req_id: u64,
        decision: Option<crate::daily::DownloadDecision>,
    ) -> bool {
        self.inner.resolve_download(req_id, decision)
    }

    /// Dialog pilih folder Windows untuk tujuan unduhan
    /// (5.2). None = pengguna membatalkan dialog.
    pub fn pick_download_folder(&self, title: &str) -> Result<Option<String>, String> {
        self.inner.pick_download_folder(title)
    }

    /// Tracking prevention ketat WebView2 (profil bersama).
    pub fn set_tracking_prevention(&self, strict: bool) -> Result<(), String> {
        self.inner.set_tracking_prevention(strict)
    }

    /// Jawab permintaan izin yang menunggu (deferral). False bila
    /// permintaan sudah tidak ada (mis. kedaluwarsa).
    pub fn resolve_permission(&self, req_id: u64, allow: bool) -> bool {
        self.inner.resolve_permission(req_id, allow)
    }
}

pub struct TabView {
    inner: imp::TabView,
}

impl TabView {
    pub fn navigate(&self, url: &str, tx: &EventTx, ctx: &egui::Context) -> Result<(), String> {
        self.inner.navigate(url, tx, ctx)
    }
    pub fn back(&self) {
        self.inner.back()
    }
    pub fn forward(&self) {
        self.inner.forward()
    }
    pub fn reload(&self) {
        self.inner.reload()
    }
    /// Hapus cookie situs ini + storage lokal origin aktif
    /// (v0.1.3). Hasil datang sebagai SiteDataCleared.
    pub fn clear_site_data(&self, host: &str, tx: &EventTx, ctx: &egui::Context) {
        self.inner.clear_site_data(host, tx, ctx)
    }
    pub fn stop(&self) {
        self.inner.stop()
    }
    /// Bounds dalam piksel fisik relatif jendela utama.
    pub fn set_bounds(&self, x: i32, y: i32, width: i32, height: i32) {
        self.inner.set_bounds(x, y, width, height)
    }
    pub fn set_visible(&self, visible: bool) {
        self.inner.set_visible(visible)
    }
    pub fn focus(&self) {
        self.inner.focus()
    }
    /// Mulai element picker di halaman tab ini.
    pub fn start_picker(&self) {
        self.inner.start_picker()
    }
    /// Bersihkan overlay picker; `restore` menampilkan lagi elemen
    /// pratinjau (Batal), tanpa restore elemen tetap tersembunyi
    /// sampai aturan tersimpan berlaku (Simpan).
    pub fn picker_cleanup(&self, restore: bool) {
        self.inner.picker_cleanup(restore)
    }
    /// Bekukan tab (TrySuspend). Controller harus tidak terlihat
    /// dulu; pemanggil menyembunyikannya. Hasil datang sebagai
    /// WebEvent::SuspendResult.
    pub fn try_suspend(&self, tx: &EventTx, ctx: &egui::Context) {
        self.inner.try_suspend(tx, ctx)
    }
    /// Bangunkan tab beku.
    pub fn resume(&self) -> Result<(), String> {
        self.inner.resume()
    }
    /// Apakah dokumen sedang memutar audio (deteksi sungguhan
    /// WebView2, bukan tebakan domain).
    pub fn is_playing_audio(&self) -> Result<bool, String> {
        self.inner.is_playing_audio()
    }
    /// Target pemakaian memori rendah untuk tab beku/latar.
    pub fn set_memory_low(&self, low: bool) -> Result<(), String> {
        self.inner.set_memory_low(low)
    }
    /// Polling keadaan media untuk mini player.
    pub fn poll_media(&self, tx: &EventTx, ctx: &egui::Context) {
        self.inner.poll_media(tx, ctx)
    }
    /// Aksi mini player / tombol media keyboard di halaman.
    pub fn media_control(
        &self,
        action: crate::freeze::MediaAction,
        tx: &EventTx,
        ctx: &egui::Context,
    ) {
        self.inner.media_control(action, tx, ctx)
    }
    /// Zoom halaman dalam persen (100 = normal) lewat
    /// ZoomFactor controller WebView2.
    pub fn set_zoom(&self, percent: u32) -> Result<(), String> {
        self.inner.set_zoom(percent)
    }
    /// Mulai find-in-page; hasil datang sebagai FindResult.
    pub fn find_start(&self, term: &str, tx: &EventTx, ctx: &egui::Context) {
        self.inner.find_start(term, tx, ctx)
    }
    pub fn find_next(&self, tx: &EventTx, ctx: &egui::Context) {
        self.inner.find_next(tx, ctx)
    }
    pub fn find_previous(&self, tx: &EventTx, ctx: &egui::Context) {
        self.inner.find_previous(tx, ctx)
    }
    pub fn find_stop(&self) {
        self.inner.find_stop()
    }
    /// Suntik/ubah flag auto-scroll YouTube Shorts di halaman
    /// tab ini (script idempotent dari crate::shorts). Hasil
    /// datang sebagai WebEvent::ShortsInjectResult.
    pub fn set_shorts_auto_scroll(&self, script: &str, tx: &EventTx, ctx: &egui::Context) {
        self.inner.set_shorts_auto_scroll(script, tx, ctx)
    }
    /// Terapkan ulang kosmetik + scriptlet ke dokumen yang
    /// sudah terbuka (mesin adblock baru siap / baru diperbarui
    /// saat tab sudah navigasi): tanpa ini tab yang dipulihkan
    /// sebelum mesin siap tidak pernah dapat scriptlet sampai
    /// dimuat ulang manual (v0.1.1, dinding anti-adblock
    /// YouTube dengan perisai "tidak ada yang cocok").
    pub fn reapply_cosmetic(&self, tx: &EventTx, ctx: &egui::Context) {
        self.inner.reapply_cosmetic(tx, ctx)
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn runtime_version() -> Result<String, String> {
        Err("Mesin web hanya tersedia di Windows.".to_string())
    }

    pub fn open_external(_url: &str) -> Result<(), String> {
        Err("Tidak didukung di platform ini.".to_string())
    }

    pub struct Engine;

    impl Engine {
        pub fn new(
            _hwnd: isize,
            _profile_dir: PathBuf,
            _tx: EventTx,
            _ctx: egui::Context,
            _adblock: Arc<AdblockShared>,
        ) -> Result<Engine, String> {
            Err("Mesin web hanya tersedia di Windows.".to_string())
        }

        pub fn create_tab(&self, id: u64, _url: &str, _private: bool) -> Result<TabView, String> {
            let _ = id;
            Err("Mesin web hanya tersedia di Windows.".to_string())
        }

        pub fn download_pause(&self, _download_id: u64) -> Result<(), String> {
            Err("Unduhan hanya tersedia di Windows.".to_string())
        }

        pub fn download_resume(&self, _download_id: u64) -> Result<(), String> {
            Err("Unduhan hanya tersedia di Windows.".to_string())
        }

        pub fn download_cancel(&self, _download_id: u64) -> Result<(), String> {
            Err("Unduhan hanya tersedia di Windows.".to_string())
        }

        pub fn resolve_download(
            &self,
            _req_id: u64,
            _decision: Option<crate::daily::DownloadDecision>,
        ) -> bool {
            false
        }

        pub fn pick_download_folder(&self, _title: &str) -> Result<Option<String>, String> {
            Err("Dialog folder hanya tersedia di Windows; edit kolom folder manual.".to_string())
        }

        pub fn set_tracking_prevention(&self, _strict: bool) -> Result<(), String> {
            Err("Mesin web hanya tersedia di Windows.".to_string())
        }

        pub fn resolve_permission(&self, _req_id: u64, _allow: bool) -> bool {
            false
        }
    }

    pub struct TabView;

    impl TabView {
        pub fn navigate(
            &self,
            _url: &str,
            _tx: &EventTx,
            _ctx: &egui::Context,
        ) -> Result<(), String> {
            Ok(())
        }
        pub fn back(&self) {}
        pub fn forward(&self) {}
        pub fn reload(&self) {}
        pub fn clear_site_data(&self, host: &str, tx: &EventTx, ctx: &egui::Context) {
            let _ = tx.send(WebEvent::SiteDataCleared {
                id: 0,
                host: host.to_string(),
                deleted: 0,
                error: Some("hapus data situs hanya tersedia di Windows".to_string()),
            });
            ctx.request_repaint();
        }
        pub fn stop(&self) {}
        pub fn set_bounds(&self, _x: i32, _y: i32, _w: i32, _h: i32) {}
        pub fn set_visible(&self, _visible: bool) {}
        pub fn focus(&self) {}
        pub fn start_picker(&self) {}
        pub fn picker_cleanup(&self, _restore: bool) {}
        pub fn try_suspend(&self, tx: &EventTx, ctx: &egui::Context) {
            let _ = tx.send(WebEvent::SuspendResult {
                id: 0,
                success: false,
                error: Some("TrySuspend hanya tersedia di Windows".to_string()),
            });
            ctx.request_repaint();
        }
        pub fn resume(&self) -> Result<(), String> {
            Err("Resume hanya tersedia di Windows".to_string())
        }
        pub fn is_playing_audio(&self) -> Result<bool, String> {
            Err("deteksi audio hanya tersedia di Windows".to_string())
        }
        pub fn set_memory_low(&self, _low: bool) -> Result<(), String> {
            Err("target memori hanya tersedia di Windows".to_string())
        }
        pub fn poll_media(&self, tx: &EventTx, ctx: &egui::Context) {
            let _ = tx.send(WebEvent::MediaInfo {
                id: 0,
                raw: Err("mini player hanya tersedia di Windows".to_string()),
            });
            ctx.request_repaint();
        }
        pub fn media_control(
            &self,
            action: crate::freeze::MediaAction,
            tx: &EventTx,
            ctx: &egui::Context,
        ) {
            let _ = tx.send(WebEvent::MediaControl {
                id: 0,
                action,
                raw: Err("mini player hanya tersedia di Windows".to_string()),
            });
            ctx.request_repaint();
        }
        pub fn set_zoom(&self, _percent: u32) -> Result<(), String> {
            Err("Zoom hanya tersedia di Windows.".to_string())
        }
        pub fn find_start(&self, _term: &str, tx: &EventTx, ctx: &egui::Context) {
            let _ = tx.send(WebEvent::FindResult {
                id: 0,
                active: None,
                count: 0,
                error: Some("find hanya tersedia di Windows".to_string()),
            });
            ctx.request_repaint();
        }
        pub fn find_next(&self, tx: &EventTx, ctx: &egui::Context) {
            self.find_start("", tx, ctx)
        }
        pub fn find_previous(&self, tx: &EventTx, ctx: &egui::Context) {
            self.find_start("", tx, ctx)
        }
        pub fn find_stop(&self) {}
        pub fn set_shorts_auto_scroll(&self, _script: &str, _tx: &EventTx, _ctx: &egui::Context) {}
        pub fn reapply_cosmetic(&self, _tx: &EventTx, _ctx: &egui::Context) {}
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::HashSet;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::rc::Rc;
    use std::sync::mpsc;

    use crate::adblock::{host_of, Decision};

    use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
    use windows::core::{Interface, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{E_POINTER, HWND, RECT};
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::System::Com::IStream;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::LibraryLoader::LoadLibraryW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_SHIFT};
    use windows::Win32::UI::Shell::{
        SHBrowseForFolderW, SHCreateMemStream, SHGetPathFromIDListW, ShellExecuteW,
        BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    fn wide(text: &str) -> Vec<u16> {
        OsStr::new(text)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn err_text(context: &str, e: impl std::fmt::Display) -> String {
        format!("{context}: {e}")
    }

    pub fn runtime_version() -> std::result::Result<String, String> {
        // webview2loader.dll dimuat dinamis oleh binding; kalau DLL-nya
        // saja tidak ada, jangan panggil fungsi loader sama sekali.
        let dll = wide("WebView2Loader.dll");
        unsafe {
            LoadLibraryW(PCWSTR::from_raw(dll.as_ptr()))
                .map_err(|e| format!("WebView2Loader.dll tidak ditemukan ({e})"))?;
            let mut version = PWSTR::null();
            GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut version)
                .map_err(|e| format!("runtime WebView2 tidak terdeteksi ({e})"))?;
            let version = take_pwstr(version);
            if version.trim().is_empty() {
                Err("runtime WebView2 tidak terdeteksi (versi kosong)".to_string())
            } else {
                Ok(version)
            }
        }
    }

    pub fn open_external(url: &str) -> std::result::Result<(), String> {
        let verb = wide("open");
        let target = wide(url);
        let result = unsafe {
            ShellExecuteW(
                None,
                PCWSTR::from_raw(verb.as_ptr()),
                PCWSTR::from_raw(target.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        // ShellExecuteW mengembalikan nilai > 32 bila berhasil.
        if (result.0 as isize) > 32 {
            Ok(())
        } else {
            Err(format!("ShellExecute gagal (kode {})", result.0 as isize))
        }
    }

    pub struct Engine {
        env: ICoreWebView2Environment,
        hwnd: HWND,
        tx: EventTx,
        ctx: egui::Context,
        adblock: Arc<AdblockShared>,
        /// Webview pertama yang dibuat, untuk akses profil bersama
        /// (tracking prevention). Keinginan terakhir disimpan agar
        /// bisa diterapkan begitu tab pertama ada.
        profile_webview: std::cell::RefCell<Option<ICoreWebView2>>,
        tracking_strict: std::cell::Cell<Option<bool>>,
    }

    impl Engine {
        pub fn new(
            hwnd: isize,
            profile_dir: PathBuf,
            tx: EventTx,
            ctx: egui::Context,
            adblock: Arc<AdblockShared>,
        ) -> std::result::Result<Engine, String> {
            unsafe {
                // WebView2 butuh COM single-threaded apartment. S_FALSE
                // (sudah terinisialisasi STA oleh winit) itu wajar.
                let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                if hr.is_err() && hr != windows::Win32::Foundation::RPC_E_CHANGED_MODE {
                    return Err(format!("CoInitializeEx gagal: {hr:?}"));
                }
            }
            let profile = wide(&profile_dir.to_string_lossy());
            let (send, recv) = mpsc::channel();
            CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
                Box::new(move |handler| unsafe {
                    let options: ICoreWebView2EnvironmentOptions =
                        CoreWebView2EnvironmentOptions::default().into();
                    let lang = wide("id-ID");
                    let _ = options.SetLanguage(PCWSTR::from_raw(lang.as_ptr()));
                    CreateCoreWebView2EnvironmentWithOptions(
                        PCWSTR::null(),
                        PCWSTR::from_raw(profile.as_ptr()),
                        &options,
                        &handler,
                    )
                    .map_err(webview2_com::Error::WindowsError)
                }),
                Box::new(move |error_code, environment| {
                    error_code?;
                    let env = environment.ok_or_else(|| windows::core::Error::from(E_POINTER))?;
                    let _ = send.send(env);
                    Ok(())
                }),
            )
            .map_err(|e| err_text("membuat environment WebView2", e))?;
            let env = recv
                .recv()
                .map_err(|_| "environment WebView2 tidak merespons".to_string())?;
            Ok(Engine {
                env,
                hwnd: HWND(hwnd as *mut core::ffi::c_void),
                tx,
                ctx,
                adblock,
                profile_webview: std::cell::RefCell::new(None),
                tracking_strict: std::cell::Cell::new(None),
            })
        }

        pub fn create_tab(
            &self,
            id: u64,
            url: &str,
            private: bool,
        ) -> std::result::Result<TabView, String> {
            let env = self.env.clone();
            let hwnd = self.hwnd;
            let (send, recv) = mpsc::channel();
            CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
                Box::new(move |handler| unsafe {
                    if private {
                        // Profil privat resmi WebView2 (milestone
                        // 5): controller options IsInPrivateMode
                        // Enabled + nama profil bersama supaya
                        // semua tab privat satu sesi berbagi
                        // cookie/storage yang sama, terpisah dari
                        // profil biasa, dan dibersihkan WebView2
                        // saat controller privat terakhir ditutup.
                        // Runtime lama tanpa API ini: gagal jelas,
                        // tidak diam-diam jadi tab biasa.
                        let env10 = env
                            .cast::<ICoreWebView2Environment10>()
                            .map_err(webview2_com::Error::WindowsError)?;
                        let options = env10.CreateCoreWebView2ControllerOptions()?;
                        let profile_name = wide("yukisurf-private");
                        options.SetProfileName(PCWSTR::from_raw(profile_name.as_ptr()))?;
                        options.SetIsInPrivateModeEnabled(true)?;
                        env10
                            .CreateCoreWebView2ControllerWithOptions(hwnd, &options, &handler)
                            .map_err(webview2_com::Error::WindowsError)
                    } else {
                        env.CreateCoreWebView2Controller(hwnd, &handler)
                            .map_err(webview2_com::Error::WindowsError)
                    }
                }),
                Box::new(move |error_code, controller| {
                    error_code?;
                    let controller =
                        controller.ok_or_else(|| windows::core::Error::from(E_POINTER))?;
                    let _ = send.send(controller);
                    Ok(())
                }),
            )
            .map_err(|e| {
                err_text(
                    if private {
                        "membuat tab privat"
                    } else {
                        "membuat controller tab"
                    },
                    e,
                )
            })?;
            let controller = recv
                .recv()
                .map_err(|_| "controller tab tidak merespons".to_string())?;
            let webview = unsafe { controller.CoreWebView2() }
                .map_err(|e| err_text("mengambil CoreWebView2", e))?;
            if private {
                // Tracking prevention berlaku juga di profil
                // privat (profil terpisah, pengaturan sama).
                if let Some(strict) = self.tracking_strict.get() {
                    if let Err(e) = apply_tracking_prevention(&webview, strict) {
                        emit(
                            &self.tx,
                            &self.ctx,
                            WebEvent::Log(format!(
                                "Tracking prevention tab privat gagal diterapkan: {e}"
                            )),
                        );
                    }
                }
            } else if self.profile_webview.borrow().is_none() {
                *self.profile_webview.borrow_mut() = Some(webview.clone());
                if let Some(strict) = self.tracking_strict.get() {
                    if let Err(e) = self.set_tracking_prevention(strict) {
                        emit(
                            &self.tx,
                            &self.ctx,
                            WebEvent::Log(format!("Tracking prevention gagal diterapkan: {e}")),
                        );
                    }
                }
            }

            unsafe {
                if let Ok(settings) = webview.Settings() {
                    let _ = settings.SetIsStatusBarEnabled(false);
                    let _ = settings.SetAreDefaultContextMenusEnabled(true);
                    let _ = settings.SetAreDevToolsEnabled(true);
                    let _ = settings.SetIsZoomControlEnabled(true);
                    if let Ok(settings3) = settings.cast::<ICoreWebView2Settings3>() {
                        let _ = settings3.SetAreBrowserAcceleratorKeysEnabled(true);
                    }
                }
                let _ = controller.SetBounds(RECT {
                    left: 0,
                    top: 0,
                    right: 800,
                    bottom: 600,
                });
                let _ = controller.SetIsVisible(false);
            }

            let cosmetic = Rc::new(RefCell::new(CosmeticState::default()));
            register_handlers(
                id,
                &controller,
                &webview,
                &self.env,
                &self.tx,
                &self.ctx,
                &self.adblock,
                private,
                &cosmetic,
            );

            let tab = TabView {
                controller,
                webview,
                env: self.env.clone(),
                id,
                adblock: self.adblock.clone(),
                cosmetic,
                find: RefCell::new(None),
                find_term: RefCell::new(String::new()),
            };
            if !url.is_empty() {
                tab.navigate(url, &self.tx, &self.ctx)?;
            }
            Ok(tab)
        }

        /// Tracking prevention WebView2 lewat profil bersama
        /// (ICoreWebView2Profile3). Ketat = STRICT, mati = BALANCED
        /// (bawaan peramban, bukan NONE, supaya tidak lebih longgar
        /// dari bawaan).
        pub fn set_tracking_prevention(&self, strict: bool) -> std::result::Result<(), String> {
            self.tracking_strict.set(Some(strict));
            let webview = self.profile_webview.borrow().clone();
            let Some(webview) = webview else {
                // Belum ada tab; diterapkan saat tab pertama dibuat.
                return Ok(());
            };
            apply_tracking_prevention(&webview, strict)
        }

        pub fn resolve_permission(&self, req_id: u64, allow: bool) -> bool {
            resolve_pending_permission(req_id, allow)
        }

        pub fn download_pause(&self, download_id: u64) -> std::result::Result<(), String> {
            download_operation(download_id, "jeda", |operation| unsafe {
                operation.Pause()
            })
        }

        pub fn download_resume(&self, download_id: u64) -> std::result::Result<(), String> {
            // Mulai antrean "Nanti" = lanjut dari jeda; tanda
            // antre dibuang dulu supaya progres tidak dijeda lagi.
            QUEUED_DOWNLOADS.with(|queued| {
                queued.borrow_mut().remove(&download_id);
            });
            download_operation(download_id, "lanjut", |operation| unsafe {
                operation.Resume()
            })
        }

        pub fn download_cancel(&self, download_id: u64) -> std::result::Result<(), String> {
            QUEUED_DOWNLOADS.with(|queued| {
                queued.borrow_mut().remove(&download_id);
            });
            download_operation(download_id, "batal", |operation| unsafe {
                operation.Cancel()
            })
        }

        pub fn resolve_download(
            &self,
            req_id: u64,
            decision: Option<crate::daily::DownloadDecision>,
        ) -> bool {
            resolve_pending_download(req_id, decision)
        }

        /// Dialog pilih folder bawaan Windows (SHBrowseForFolder).
        /// Modal di thread UI; deferral unduhan tetap ditahan
        /// selama dialog folder terbuka.
        pub fn pick_download_folder(
            &self,
            title: &str,
        ) -> std::result::Result<Option<String>, String> {
            unsafe {
                let title_wide = wide(title);
                let mut display = [0u16; 260];
                let info = BROWSEINFOW {
                    hwndOwner: self.hwnd,
                    pidlRoot: std::ptr::null_mut(),
                    pszDisplayName: PWSTR::from_raw(display.as_mut_ptr()),
                    lpszTitle: PCWSTR::from_raw(title_wide.as_ptr()),
                    ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
                    lpfn: None,
                    lParam: windows::Win32::Foundation::LPARAM(0),
                    iImage: 0,
                };
                let pidl = SHBrowseForFolderW(&info);
                if pidl.is_null() {
                    return Ok(None);
                }
                let mut path = [0u16; 260];
                let ok = SHGetPathFromIDListW(pidl, &mut path).as_bool();
                CoTaskMemFree(Some(pidl as *const core::ffi::c_void));
                if !ok {
                    return Err("folder terpilih tidak terbaca jalurnya".to_string());
                }
                let len = path.iter().position(|c| *c == 0).unwrap_or(path.len());
                Ok(Some(String::from_utf16_lossy(&path[..len])))
            }
        }
    }

    /// Terapkan tracking prevention ke profil webview ini
    /// (profil biasa maupun privat sama-sama dihormati).
    fn apply_tracking_prevention(
        webview: &ICoreWebView2,
        strict: bool,
    ) -> std::result::Result<(), String> {
        unsafe {
            let webview13 = webview
                .cast::<ICoreWebView2_13>()
                .map_err(|e| err_text("profil WebView2 tidak tersedia", e))?;
            let profile = webview13
                .Profile()
                .map_err(|e| err_text("mengambil profil WebView2", e))?;
            let profile3 = profile
                .cast::<ICoreWebView2Profile3>()
                .map_err(|e| err_text("tracking prevention tidak didukung runtime ini", e))?;
            let level = if strict {
                COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT
            } else {
                COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED
            };
            profile3
                .SetPreferredTrackingPreventionLevel(level)
                .map_err(|e| err_text("mengatur tracking prevention", e))
        }
    }

    pub struct TabView {
        controller: ICoreWebView2Controller,
        webview: ICoreWebView2,
        env: ICoreWebView2Environment,
        id: u64,
        adblock: Arc<AdblockShared>,
        /// State kosmetik/scriptlet bersama handler navigasi,
        /// supaya shell bisa menerapkan ulang setelah mesin
        /// adblock siap/diperbarui.
        cosmetic: Rc<RefCell<CosmeticState>>,
        /// Objek Find WebView2 tab ini (dibuat malas saat
        /// Ctrl+F pertama; handler hitungan dipasang sekali).
        find: RefCell<Option<ICoreWebView2Find>>,
        /// Term find terakhir, untuk jalur JS cadangan.
        find_term: RefCell<String>,
    }

    impl Drop for TabView {
        fn drop(&mut self) {
            self.adblock.forget_tab(self.id);
            unsafe {
                let _ = self.controller.Close();
            }
        }
    }

    impl TabView {
        pub fn navigate(
            &self,
            url: &str,
            tx: &EventTx,
            ctx: &egui::Context,
        ) -> std::result::Result<(), String> {
            // Scriptlet WAJIB terdaftar SEBELUM navigasi dimulai:
            // AddScriptToExecuteOnDocumentCreated bersifat
            // asinkron dan Microsoft hanya menjaminnya untuk
            // navigasi berikutnya setelah handler selesai.
            // Mendaftarkannya di NavigationStarting (cara lama)
            // berlomba dengan pembuatan dokumen tujuan, sehingga
            // scriptlet anti-adblock YouTube bisa kalah cepat
            // dari script halaman (dinding 2026-12-31 walau
            // perisai menyebut scriptlet cocok). Di sini
            // registrasi ditunggu selesai dulu, baru Navigate.
            prepare_cosmetic(
                self.id,
                &self.webview,
                &self.adblock,
                &self.cosmetic,
                url,
                tx,
                ctx,
                true,
            );
            let target = wide(url);
            unsafe { self.webview.Navigate(PCWSTR::from_raw(target.as_ptr())) }
                .map_err(|e| err_text("navigasi halaman", e))
        }
        pub fn back(&self) {
            unsafe {
                let _ = self.webview.GoBack();
            }
        }
        pub fn forward(&self) {
            unsafe {
                let _ = self.webview.GoForward();
            }
        }
        pub fn reload(&self) {
            unsafe {
                let _ = self.webview.Reload();
            }
        }
        /// Hapus cookie host + domain induk terdekat satu per
        /// satu (nama cookie wajib untuk DeleteCookies*, jadi
        /// enumerasi GetCookies per domain lalu DeleteCookie;
        /// situs lain tidak disentuh) + storage lokal origin
        /// aktif. Hasil SiteDataCleared, gagal tidak diam-diam.
        pub fn clear_site_data(&self, host: &str, tx: &EventTx, ctx: &egui::Context) {
            let id = self.id;
            let host_owned = host.to_string();
            let fail = |tx: &EventTx, ctx: &egui::Context, msg: String| {
                emit(
                    tx,
                    ctx,
                    WebEvent::SiteDataCleared {
                        id,
                        host: host_owned.clone(),
                        deleted: 0,
                        error: Some(msg),
                    },
                );
            };
            let manager = unsafe {
                let profile = match self
                    .webview
                    .cast::<ICoreWebView2_13>()
                    .and_then(|w| w.Profile())
                {
                    Ok(p) => p,
                    Err(e) => {
                        fail(tx, ctx, err_text("mengambil profil WebView2", e));
                        return;
                    }
                };
                match profile
                    .cast::<ICoreWebView2Profile5>()
                    .and_then(|p| p.CookieManager())
                {
                    Ok(m) => m,
                    Err(e) => {
                        fail(
                            tx,
                            ctx,
                            err_text("cookie manager tidak didukung runtime ini", e),
                        );
                        return;
                    }
                }
            };
            // Storage lokal origin aktif (best effort; cookie
            // adalah jalur utama logout).
            execute_script(
                &self.webview,
                "try{localStorage.clear()}catch(e){}try{sessionStorage.clear()}catch(e){}",
            );
            let domains = super::cookie_domains_to_clear(host);
            if domains.is_empty() {
                fail(tx, ctx, "host situs kosong".to_string());
                return;
            }
            let pending = Rc::new(Cell::new(domains.len()));
            let deleted = Rc::new(Cell::new(0usize));
            let errors: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
            for domain in domains {
                let (pending_h, deleted_h, errors_h) =
                    (pending.clone(), deleted.clone(), errors.clone());
                let (tx2, ctx2, host2, manager2) =
                    (tx.clone(), ctx.clone(), host_owned.clone(), manager.clone());
                let handler = GetCookiesCompletedHandler::create(Box::new(
                    move |error_code, list: Option<ICoreWebView2CookieList>| {
                        if error_code.is_err() {
                            errors_h
                                .borrow_mut()
                                .push(format!("GetCookies gagal: {error_code:?}"));
                        } else if let Some(list) = list {
                            unsafe {
                                let mut count = 0u32;
                                if list.Count(&mut count).is_ok() {
                                    for i in 0..count {
                                        match list.GetValueAtIndex(i) {
                                            Ok(cookie) => {
                                                if manager2.DeleteCookie(&cookie).is_ok() {
                                                    deleted_h.set(deleted_h.get() + 1);
                                                } else {
                                                    errors_h
                                                        .borrow_mut()
                                                        .push("DeleteCookie gagal".to_string());
                                                }
                                            }
                                            Err(e) => errors_h
                                                .borrow_mut()
                                                .push(err_text("membaca cookie", e)),
                                        }
                                    }
                                }
                            }
                        }
                        pending_h.set(pending_h.get().saturating_sub(1));
                        if pending_h.get() == 0 {
                            let errs = errors_h.borrow();
                            emit(
                                &tx2,
                                &ctx2,
                                WebEvent::SiteDataCleared {
                                    id,
                                    host: host2.clone(),
                                    deleted: deleted_h.get(),
                                    error: if errs.is_empty() {
                                        None
                                    } else {
                                        Some(errs.join("; "))
                                    },
                                },
                            );
                        }
                        Ok(())
                    },
                ));
                let uri = wide(&format!("https://{domain}/"));
                if let Err(e) = unsafe { manager.GetCookies(PCWSTR(uri.as_ptr()), &handler) } {
                    errors
                        .borrow_mut()
                        .push(err_text("meminta daftar cookie", e));
                    pending.set(pending.get().saturating_sub(1));
                    if pending.get() == 0 {
                        emit(
                            tx,
                            ctx,
                            WebEvent::SiteDataCleared {
                                id,
                                host: host_owned.clone(),
                                deleted: deleted.get(),
                                error: Some(errors.borrow().join("; ")),
                            },
                        );
                    }
                }
            }
        }
        pub fn stop(&self) {
            unsafe {
                let _ = self.webview.Stop();
            }
        }
        pub fn set_bounds(&self, x: i32, y: i32, width: i32, height: i32) {
            unsafe {
                let _ = self.controller.SetBounds(RECT {
                    left: x,
                    top: y,
                    right: x + width.max(0),
                    bottom: y + height.max(0),
                });
            }
        }
        pub fn set_visible(&self, visible: bool) {
            unsafe {
                let _ = self.controller.SetIsVisible(visible);
            }
        }
        pub fn focus(&self) {
            unsafe {
                let _ = self
                    .controller
                    .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
        }
        pub fn start_picker(&self) {
            execute_script(&self.webview, PICKER_SCRIPT);
        }
        pub fn picker_cleanup(&self, restore: bool) {
            let script = if restore {
                "if(window.__yukisurfPickerCleanup)window.__yukisurfPickerCleanup(true);"
            } else {
                "if(window.__yukisurfPickerCleanup)window.__yukisurfPickerCleanup(false);"
            };
            execute_script(&self.webview, script);
        }

        /// Auto-scroll Shorts (v0.1.1): ExecuteScript dengan
        /// laporan hasil, kegagalan tidak diam-diam hilang.
        pub fn set_shorts_auto_scroll(&self, script: &str, tx: &EventTx, ctx: &egui::Context) {
            let id = self.id;
            let (handler_tx, handler_ctx) = (tx.clone(), ctx.clone());
            let handler =
                ExecuteScriptCompletedHandler::create(Box::new(move |error_code, _result| {
                    let error = if error_code.is_err() {
                        Some(format!("injeksi auto-scroll Shorts gagal: {error_code:?}"))
                    } else {
                        None
                    };
                    emit(
                        &handler_tx,
                        &handler_ctx,
                        WebEvent::ShortsInjectResult { id, error },
                    );
                    Ok(())
                }));
            let wide_script = wide(script);
            if let Err(e) = unsafe {
                self.webview
                    .ExecuteScript(PCWSTR::from_raw(wide_script.as_ptr()), &handler)
            } {
                emit(
                    tx,
                    ctx,
                    WebEvent::ShortsInjectResult {
                        id,
                        error: Some(format!("injeksi auto-scroll Shorts gagal dimulai: {e}")),
                    },
                );
            }
        }

        /// Terapkan ulang kosmetik + scriptlet jaminan ke
        /// dokumen saat ini dan laporkan nama scriptlet yang
        /// cocok supaya panel perisai jujur.
        pub fn reapply_cosmetic(&self, tx: &EventTx, ctx: &egui::Context) {
            let url = self.adblock.doc_url(self.id);
            if url.is_empty() || url == "about:blank" {
                return;
            }
            // Daftarkan ulang script document-created untuk
            // navigasi berikutnya (mesin/daftar baru), lalu
            // suntik jaminan ke dokumen yang sudah terbuka.
            // prepare_cosmetic melaporkan nama scriptlet ke
            // perisai; kunci isi yang sama = registrasi lama
            // dipertahankan, tidak dicabut-dipasang ulang.
            prepare_cosmetic(
                self.id,
                &self.webview,
                &self.adblock,
                &self.cosmetic,
                &url,
                tx,
                ctx,
                true,
            );
            apply_cosmetic(
                self.id,
                &self.webview,
                &self.adblock,
                &self.cosmetic,
                &url,
                tx,
                ctx,
            );
        }

        /// TrySuspend (ICoreWebView2_3): timer/animasi berhenti,
        /// CPU minimum, memori boleh dipakai ulang OS. Syarat
        /// WebView2: controller tidak terlihat — pemanggil
        /// menyembunyikannya dulu. Hasil asinkron dilaporkan
        /// sebagai SuspendResult, termasuk kegagalannya.
        pub fn try_suspend(&self, tx: &EventTx, ctx: &egui::Context) {
            let id = self.id;
            let fail = |tx: &EventTx, ctx: &egui::Context, error: String| {
                emit(
                    tx,
                    ctx,
                    WebEvent::SuspendResult {
                        id,
                        success: false,
                        error: Some(error),
                    },
                );
            };
            let webview3 = match self.webview.cast::<ICoreWebView2_3>() {
                Ok(webview3) => webview3,
                Err(e) => {
                    fail(
                        tx,
                        ctx,
                        format!("TrySuspend tidak didukung runtime ini: {e}"),
                    );
                    return;
                }
            };
            let (handler_tx, handler_ctx) = (tx.clone(), ctx.clone());
            let handler = TrySuspendCompletedHandler::create(Box::new(
                move |error_code, success| {
                    let (success, error) = if error_code.is_err() {
                        (false, Some(format!("TrySuspend gagal: {error_code:?}")))
                    } else if success {
                        (true, None)
                    } else {
                        (
                            false,
                            Some(
                                "TrySuspend ditolak WebView2 (halaman mungkin masih terlihat atau memutar media)"
                                    .to_string(),
                            ),
                        )
                    };
                    emit(
                        &handler_tx,
                        &handler_ctx,
                        WebEvent::SuspendResult { id, success, error },
                    );
                    Ok(())
                },
            ));
            if let Err(e) = unsafe { webview3.TrySuspend(&handler) } {
                fail(tx, ctx, format!("TrySuspend gagal dimulai: {e}"));
            }
        }

        pub fn resume(&self) -> std::result::Result<(), String> {
            let webview3 = self
                .webview
                .cast::<ICoreWebView2_3>()
                .map_err(|e| err_text("Resume tidak didukung runtime ini", e))?;
            unsafe { webview3.Resume() }.map_err(|e| err_text("Resume tab beku gagal", e))
        }

        pub fn is_playing_audio(&self) -> std::result::Result<bool, String> {
            let webview8 = self
                .webview
                .cast::<ICoreWebView2_8>()
                .map_err(|e| err_text("deteksi audio tidak didukung runtime ini", e))?;
            let mut playing = windows::core::BOOL::default();
            unsafe { webview8.IsDocumentPlayingAudio(&mut playing) }
                .map_err(|e| err_text("IsDocumentPlayingAudio gagal", e))?;
            Ok(playing.as_bool())
        }

        /// MemoryUsageTargetLevel LOW untuk tab beku supaya OS
        /// boleh mengambil memorinya; NORMAL saat bangun.
        pub fn set_memory_low(&self, low: bool) -> std::result::Result<(), String> {
            let webview19 = self
                .webview
                .cast::<ICoreWebView2_19>()
                .map_err(|e| err_text("target memori tidak didukung runtime ini", e))?;
            let level = if low {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            };
            unsafe { webview19.SetMemoryUsageTargetLevel(level) }
                .map_err(|e| err_text("mengatur target memori tab", e))
        }

        pub fn poll_media(&self, tx: &EventTx, ctx: &egui::Context) {
            let id = self.id;
            let (handler_tx, handler_ctx) = (tx.clone(), ctx.clone());
            let script = wide(crate::freeze::media_poll_script());
            let handler =
                ExecuteScriptCompletedHandler::create(Box::new(move |error_code, result| {
                    let raw = if error_code.is_err() {
                        Err(format!("polling media gagal: {error_code:?}"))
                    } else {
                        Ok(result)
                    };
                    emit(&handler_tx, &handler_ctx, WebEvent::MediaInfo { id, raw });
                    Ok(())
                }));
            if let Err(e) = unsafe {
                self.webview
                    .ExecuteScript(PCWSTR::from_raw(script.as_ptr()), &handler)
            } {
                emit(
                    tx,
                    ctx,
                    WebEvent::MediaInfo {
                        id,
                        raw: Err(format!("polling media gagal dimulai: {e}")),
                    },
                );
            }
        }

        pub fn media_control(
            &self,
            action: crate::freeze::MediaAction,
            tx: &EventTx,
            ctx: &egui::Context,
        ) {
            let id = self.id;
            let (handler_tx, handler_ctx) = (tx.clone(), ctx.clone());
            let script = wide(&crate::freeze::media_control_script(action));
            let handler =
                ExecuteScriptCompletedHandler::create(Box::new(move |error_code, result| {
                    let raw = if error_code.is_err() {
                        Err(format!("kontrol media gagal: {error_code:?}"))
                    } else {
                        Ok(result)
                    };
                    emit(
                        &handler_tx,
                        &handler_ctx,
                        WebEvent::MediaControl { id, action, raw },
                    );
                    Ok(())
                }));
            if let Err(e) = unsafe {
                self.webview
                    .ExecuteScript(PCWSTR::from_raw(script.as_ptr()), &handler)
            } {
                emit(
                    tx,
                    ctx,
                    WebEvent::MediaControl {
                        id,
                        action,
                        raw: Err(format!("kontrol media gagal dimulai: {e}")),
                    },
                );
            }
        }

        pub fn set_zoom(&self, percent: u32) -> std::result::Result<(), String> {
            unsafe { self.controller.SetZoomFactor(percent as f64 / 100.0) }
                .map_err(|e| err_text("mengatur zoom halaman", e))
        }

        /// Objek Find tab ini; dibuat + handler hitungan dipasang
        /// sekali. Err bila runtime tidak mendukung API Find
        /// (pemanggil jatuh ke jalur JS cadangan).
        fn find_object(
            &self,
            tx: &EventTx,
            ctx: &egui::Context,
        ) -> std::result::Result<ICoreWebView2Find, String> {
            if let Some(find) = self.find.borrow().as_ref() {
                return Ok(find.clone());
            }
            let webview28 = self
                .webview
                .cast::<ICoreWebView2_28>()
                .map_err(|e| err_text("API Find tidak didukung runtime ini", e))?;
            let find =
                unsafe { webview28.Find() }.map_err(|e| err_text("mengambil objek Find", e))?;
            let id = self.id;
            let mut token: i64 = 0;
            unsafe {
                let (tx2, ctx2) = (tx.clone(), ctx.clone());
                let handler =
                    FindActiveMatchIndexChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(sender) = sender {
                            emit_find_counts(id, &sender, &tx2, &ctx2);
                        }
                        Ok(())
                    }));
                let _ = find.add_ActiveMatchIndexChanged(&handler, &mut token);
                let (tx2, ctx2) = (tx.clone(), ctx.clone());
                let handler =
                    FindMatchCountChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(sender) = sender {
                            emit_find_counts(id, &sender, &tx2, &ctx2);
                        }
                        Ok(())
                    }));
                let _ = find.add_MatchCountChanged(&handler, &mut token);
            }
            *self.find.borrow_mut() = Some(find.clone());
            Ok(find)
        }

        pub fn find_start(&self, term: &str, tx: &EventTx, ctx: &egui::Context) {
            *self.find_term.borrow_mut() = term.to_string();
            let id = self.id;
            if term.is_empty() {
                self.find_stop();
                emit(
                    tx,
                    ctx,
                    WebEvent::FindResult {
                        id,
                        active: None,
                        count: 0,
                        error: None,
                    },
                );
                return;
            }
            let started = (|| -> std::result::Result<(), String> {
                let find = self.find_object(tx, ctx)?;
                let env15 = self
                    .env
                    .cast::<ICoreWebView2Environment15>()
                    .map_err(|e| err_text("opsi Find tidak didukung runtime ini", e))?;
                let options = unsafe { env15.CreateFindOptions() }
                    .map_err(|e| err_text("membuat opsi Find", e))?;
                unsafe {
                    let wide_term = wide(term);
                    options
                        .SetFindTerm(PCWSTR::from_raw(wide_term.as_ptr()))
                        .map_err(|e| err_text("mengatur kata Find", e))?;
                    let _ = options.SetIsCaseSensitive(false);
                    let _ = options.SetShouldHighlightAllMatches(true);
                    let _ = options.SetShouldMatchWord(false);
                    let _ = options.SetSuppressDefaultFindDialog(true);
                }
                let (handler_tx, handler_ctx) = (tx.clone(), ctx.clone());
                let find_clone = find.clone();
                let handler = FindStartCompletedHandler::create(Box::new(move |error_code| {
                    if error_code.is_err() {
                        emit(
                            &handler_tx,
                            &handler_ctx,
                            WebEvent::FindResult {
                                id,
                                active: None,
                                count: 0,
                                error: Some(format!("Find gagal: {error_code:?}")),
                            },
                        );
                    } else {
                        emit_find_counts(id, &find_clone, &handler_tx, &handler_ctx);
                    }
                    Ok(())
                }));
                unsafe { find.Start(&options, &handler) }.map_err(|e| err_text("memulai Find", e))
            })();
            if let Err(error) = started {
                // Jalur cadangan JS: window.find + hitungan teks
                // dokumen utama (iframe tidak ikut, dinyatakan di
                // docs). Kegagalan API native tetap dicatat.
                emit(
                    tx,
                    ctx,
                    WebEvent::Log(format!(
                        "Find native tidak tersedia ({error}); memakai pencarian cadangan halaman."
                    )),
                );
                self.find_js(false, tx, ctx);
            }
        }

        pub fn find_next(&self, tx: &EventTx, ctx: &egui::Context) {
            match self.find.borrow().as_ref() {
                Some(find) => {
                    if let Err(e) = unsafe { find.FindNext() } {
                        emit(
                            tx,
                            ctx,
                            WebEvent::FindResult {
                                id: self.id,
                                active: None,
                                count: 0,
                                error: Some(format!("Find berikutnya gagal: {e}")),
                            },
                        );
                    }
                    // Hitungan diperbarui handler perubahan indeks.
                }
                None => self.find_js(false, tx, ctx),
            }
        }

        pub fn find_previous(&self, tx: &EventTx, ctx: &egui::Context) {
            match self.find.borrow().as_ref() {
                Some(find) => {
                    if let Err(e) = unsafe { find.FindPrevious() } {
                        emit(
                            tx,
                            ctx,
                            WebEvent::FindResult {
                                id: self.id,
                                active: None,
                                count: 0,
                                error: Some(format!("Find sebelumnya gagal: {e}")),
                            },
                        );
                    }
                }
                None => self.find_js(true, tx, ctx),
            }
        }

        pub fn find_stop(&self) {
            if let Some(find) = self.find.borrow().as_ref() {
                unsafe {
                    let _ = find.Stop();
                }
            }
        }

        /// Find cadangan lewat JS (daily::find_js_script).
        fn find_js(&self, backwards: bool, tx: &EventTx, ctx: &egui::Context) {
            let id = self.id;
            let term = self.find_term.borrow().clone();
            let script = wide(&crate::daily::find_js_script(&term, backwards));
            let (handler_tx, handler_ctx) = (tx.clone(), ctx.clone());
            let handler =
                ExecuteScriptCompletedHandler::create(Box::new(move |error_code, result| {
                    let event = if error_code.is_err() {
                        WebEvent::FindResult {
                            id,
                            active: None,
                            count: 0,
                            error: Some(format!("find cadangan gagal: {error_code:?}")),
                        }
                    } else {
                        match crate::daily::parse_find_js_result(&result) {
                            Ok((count, _found)) => WebEvent::FindResult {
                                id,
                                active: None,
                                count,
                                error: None,
                            },
                            Err(error) => WebEvent::FindResult {
                                id,
                                active: None,
                                count: 0,
                                error: Some(error),
                            },
                        }
                    };
                    emit(&handler_tx, &handler_ctx, event);
                    Ok(())
                }));
            if let Err(e) = unsafe {
                self.webview
                    .ExecuteScript(PCWSTR::from_raw(script.as_ptr()), &handler)
            } {
                emit(
                    tx,
                    ctx,
                    WebEvent::FindResult {
                        id,
                        active: None,
                        count: 0,
                        error: Some(format!("find cadangan gagal dimulai: {e}")),
                    },
                );
            }
        }
    }

    fn emit_find_counts(id: u64, find: &ICoreWebView2Find, tx: &EventTx, ctx: &egui::Context) {
        let (mut active, mut count) = (-1i32, 0i32);
        unsafe {
            let _ = find.ActiveMatchIndex(&mut active);
            let _ = find.MatchCount(&mut count);
        }
        emit(
            tx,
            ctx,
            WebEvent::FindResult {
                id,
                active: if active >= 0 { Some(active) } else { None },
                count,
                error: None,
            },
        );
    }

    fn history_event(id: u64, webview: &ICoreWebView2) -> WebEvent {
        unsafe {
            let mut can_back = windows::core::BOOL::default();
            let mut can_forward = windows::core::BOOL::default();
            let _ = webview.CanGoBack(&mut can_back);
            let _ = webview.CanGoForward(&mut can_forward);
            WebEvent::History {
                id,
                can_back: can_back.as_bool(),
                can_forward: can_forward.as_bool(),
            }
        }
    }

    fn permission_kind_name(kind: COREWEBVIEW2_PERMISSION_KIND) -> String {
        let name = match kind.0 {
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
            _ => "tidak dikenal",
        };
        format!("{name} ({})", kind.0)
    }

    /// Keadaan cosmetic filtering per tab: id script document-created
    /// yang terpasang (untuk dicabut sebelum navigasi berikutnya),
    /// pengecualian generik, dan URL terakhir yang CSS-nya disuntik.
    #[derive(Default)]
    struct CosmeticState {
        script_ids: Vec<String>,
        /// Hash isi (host+CSS+scriptlet+prosedural) registrasi
        /// document-created yang sedang terpasang. Sama =
        /// pertahankan registrasi persistennya; mencabut lalu
        /// memasang ulang di NavigationStarting membuat tiap
        /// muat ulang/navigasi sehost berlomba lagi dengan
        /// pembuatan dokumen.
        prepared_key: u64,
        /// Jumlah script registrasi prepared_key; registrasi
        /// asinkron yang belum selesai tidak boleh dianggap
        /// menjamin navigasi berikutnya.
        prepared_count: usize,
        exceptions: HashSet<String>,
        generichide: bool,
        last_url: String,
    }

    #[allow(clippy::too_many_arguments)]
    fn register_handlers(
        id: u64,
        controller: &ICoreWebView2Controller,
        webview: &ICoreWebView2,
        env: &ICoreWebView2Environment,
        tx: &EventTx,
        ctx: &egui::Context,
        adblock: &Arc<AdblockShared>,
        private: bool,
        cosmetic: &Rc<RefCell<CosmeticState>>,
    ) {
        let cosmetic = cosmetic.clone();
        let mut token: i64 = 0;
        unsafe {
            // --- Navigasi ---
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let adblock = adblock.clone();
                let cosmetic = cosmetic.clone();
                let webview_clone = webview.clone();
                let handler = NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut uri = PWSTR::null();
                        if args.Uri(&mut uri).is_ok() {
                            let url = take_pwstr(uri);
                            adblock.set_doc_url(id, &url);
                            // URUTAN EVENT PENTING (bug perisai
                            // 2026-12-31): NavStarting HARUS
                            // diantrekan SEBELUM prepare_cosmetic
                            // mengantrekan Scriptlets. Shell
                            // mengosongkan nama scriptlet tab di
                            // NavStarting; urutan lama
                            // (prepare lalu NavStarting) membuat
                            // nama cocok yang baru dilaporkan
                            // langsung terhapus, perisai selalu
                            // "tidak ada yang cocok" walau
                            // scriptlet terdaftar/terinjeksi.
                            let mut initiated = windows::core::BOOL::default();
                            let user_initiated =
                                args.IsUserInitiated(&mut initiated).is_ok() && initiated.as_bool();
                            emit(
                                &tx,
                                &ctx,
                                WebEvent::NavStarting {
                                    id,
                                    url: url.clone(),
                                    user_initiated,
                                },
                            );
                            // CSS kosmetik + scriptlet sedini
                            // mungkin: pasang script document-created
                            // untuk dokumen tujuan (dijaga cek host
                            // di dalam script), cabut yang lama.
                            // Scriptlet WAJIB di sini, sebelum
                            // pemutar halaman membaca responsnya;
                            // NavigationCompleted hanya menyuntik
                            // ulang CSS lewat ExecuteScript.
                            // Navigasi dari halaman (klik tautan):
                            // registrasi persisten sehost dari
                            // dokumen sebelumnya sudah menjamin
                            // document_start; pindah host masih
                            // berlomba (tidak ada deferral di
                            // NavigationStarting), jaminan
                            // ExecuteScript menyusul di
                            // NavigationCompleted.
                            prepare_cosmetic(
                                id,
                                &webview_clone,
                                &adblock,
                                &cosmetic,
                                &url,
                                &tx,
                                &ctx,
                                false,
                            );
                        }
                    }
                    Ok(())
                }));
                let _ = webview.add_NavigationStarting(&handler, &mut token);
            }
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let adblock = adblock.clone();
                let cosmetic = cosmetic.clone();
                let handler =
                    NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                        let (mut success, mut error) = (true, None);
                        if let Some(args) = args {
                            let mut ok = windows::core::BOOL::default();
                            if args.IsSuccess(&mut ok).is_ok() {
                                success = ok.as_bool();
                            }
                            if !success {
                                let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                                if args.WebErrorStatus(&mut status).is_ok() {
                                    error = Some(format!("kode status web {}", status.0));
                                }
                            }
                        }
                        emit(&tx, &ctx, WebEvent::NavCompleted { id, success, error });
                        if let Some(sender) = sender {
                            // Pastikan CSS kosmetik terpasang di
                            // dokumen ini + selector generik untuk
                            // class/id yang ada di halaman.
                            apply_cosmetic(
                                id,
                                &sender,
                                &adblock,
                                &cosmetic,
                                &adblock.doc_url(id),
                                &tx,
                                &ctx,
                            );
                            emit(&tx, &ctx, history_event(id, &sender));
                        }
                        Ok(())
                    }));
                let _ = webview.add_NavigationCompleted(&handler, &mut token);
            }
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let adblock = adblock.clone();
                let cosmetic = cosmetic.clone();
                let handler = SourceChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(sender) = sender {
                        let mut uri = PWSTR::null();
                        if sender.Source(&mut uri).is_ok() {
                            let url = take_pwstr(uri);
                            let changed = adblock.doc_url(id) != url;
                            adblock.set_doc_url(id, &url);
                            if changed {
                                // SPA pindah rute tanpa navigasi
                                // penuh: suntik ulang kosmetik untuk
                                // URL baru.
                                apply_cosmetic(id, &sender, &adblock, &cosmetic, &url, &tx, &ctx);
                            }
                            emit(&tx, &ctx, WebEvent::Source { id, url });
                        }
                        emit(&tx, &ctx, history_event(id, &sender));
                    }
                    Ok(())
                }));
                let _ = webview.add_SourceChanged(&handler, &mut token);
            }
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let handler = HistoryChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(sender) = sender {
                        emit(&tx, &ctx, history_event(id, &sender));
                    }
                    Ok(())
                }));
                let _ = webview.add_HistoryChanged(&handler, &mut token);
            }
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let handler =
                    DocumentTitleChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(sender) = sender {
                            let mut title = PWSTR::null();
                            if sender.DocumentTitle(&mut title).is_ok() {
                                emit(
                                    &tx,
                                    &ctx,
                                    WebEvent::Title {
                                        id,
                                        title: take_pwstr(title),
                                    },
                                );
                            }
                        }
                        Ok(())
                    }));
                let _ = webview.add_DocumentTitleChanged(&handler, &mut token);
            }
            // --- Audio dokumen (Mode Beku): tab yang memutar
            // audio dari web mana pun tidak pernah dibekukan.
            // Kegagalan memasang handler dicatat, bukan diam-diam;
            // shell juga mempolling IsDocumentPlayingAudio. ---
            match webview.cast::<ICoreWebView2_8>() {
                Ok(webview8) => {
                    let (error_tx, error_ctx) = (tx.clone(), ctx.clone());
                    let (tx, ctx) = (tx.clone(), ctx.clone());
                    let handler = IsDocumentPlayingAudioChangedEventHandler::create(Box::new(
                        move |sender, _| {
                            if let Some(sender) = sender {
                                if let Ok(sender8) = sender.cast::<ICoreWebView2_8>() {
                                    let mut playing = windows::core::BOOL::default();
                                    if sender8.IsDocumentPlayingAudio(&mut playing).is_ok() {
                                        emit(
                                            &tx,
                                            &ctx,
                                            WebEvent::AudioChanged {
                                                id,
                                                playing: playing.as_bool(),
                                            },
                                        );
                                    }
                                }
                            }
                            Ok(())
                        },
                    ));
                    if let Err(e) = webview8.add_IsDocumentPlayingAudioChanged(&handler, &mut token)
                    {
                        emit(
                            &error_tx,
                            &error_ctx,
                            WebEvent::Log(format!(
                                "Handler deteksi audio gagal dipasang untuk satu tab: {e}; polling audio tetap jalan."
                            )),
                        );
                    }
                }
                Err(e) => {
                    emit(
                        tx,
                        ctx,
                        WebEvent::Log(format!(
                            "Deteksi audio WebView2 tidak tersedia di runtime ini: {e}; tab tidak akan dibekukan atas dasar audio yang tidak terbaca."
                        )),
                    );
                }
            }
            // --- Adblock: cegat semua request jaringan ---
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let adblock = adblock.clone();
                let env = env.clone();
                let handler = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        handle_resource_request(id, &env, &adblock, &args, &tx, &ctx);
                    }
                    Ok(())
                }));
                let _ = webview.add_WebResourceRequested(&handler, &mut token);
                let all = wide("*");
                let _ = webview.AddWebResourceRequestedFilter(
                    PCWSTR::from_raw(all.as_ptr()),
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                );
            }
            // --- Jendela baru: kebijakan popup 6.1 ---
            // Popunder iklan membuka about:blank lalu mengarah
            // ke situs afiliasi (mis. Shopee), atau popup tanpa
            // klik. Yang diblokir tidak pernah jadi tab; yang
            // lolos (klik pengguna, http/https, bukan aturan
            // $popup) jadi tab baru mewarisi sifat privat.
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let adblock = adblock.clone();
                let handler = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        // Selalu ditangani shell: tidak pernah
                        // jendela WebView2 bawaan yang lepas.
                        let _ = args.SetHandled(true);
                        let mut uri = PWSTR::null();
                        if args.Uri(&mut uri).is_ok() {
                            let url = take_pwstr(uri);
                            let mut initiated = windows::core::BOOL::default();
                            let user_initiated =
                                args.IsUserInitiated(&mut initiated).is_ok() && initiated.as_bool();
                            let source_url = adblock.doc_url(id);
                            match adblock.check_popup(&url, &source_url, user_initiated) {
                                Some(reason) => {
                                    // Dihitung perisai + log diblokir
                                    // ter-dedupe (xN) di shell; tab
                                    // privat hanya dihitung.
                                    emit(
                                        &tx,
                                        &ctx,
                                        WebEvent::Blocked {
                                            id,
                                            source_host: crate::adblock::host_of(&source_url),
                                            url,
                                            kind: format!("popup: {reason}"),
                                        },
                                    );
                                }
                                None => {
                                    emit(&tx, &ctx, WebEvent::NewWindow { id, url });
                                }
                            }
                        } else {
                            emit(
                                &tx,
                                &ctx,
                                WebEvent::Log(
                                    "Popup tanpa alamat yang terbaca diblokir.".to_string(),
                                ),
                            );
                        }
                    }
                    Ok(())
                }));
                let _ = webview.add_NewWindowRequested(&handler, &mut token);
            }
            // --- Izin situs (milestone 3.1): keputusan tersimpan
            // dipakai langsung; yang belum ada ditanyakan ke
            // pengguna lewat panel shell dengan deferral WebView2.
            // Shell memberi timeout aman (tolak) bila panel diabaikan,
            // jadi halaman tidak pernah menggantung selamanya.
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let adblock = adblock.clone();
                let handler = PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut uri = PWSTR::null();
                        let uri = if args.Uri(&mut uri).is_ok() {
                            take_pwstr(uri)
                        } else {
                            String::new()
                        };
                        let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                        let _ = args.PermissionKind(&mut kind);
                        let host = host_of(&uri);
                        // Tab privat tidak memakai keputusan
                        // tersimpan profil biasa; hanya keputusan
                        // sesi privat (memori, dibuang saat sesi
                        // privat berakhir).
                        let decision = if private {
                            adblock.private_permission_decision(&host, kind.0)
                        } else {
                            adblock.permission_decision(&host, kind.0)
                        };
                        match decision {
                            Some(allow) => {
                                let _ = args.SetState(if allow {
                                    COREWEBVIEW2_PERMISSION_STATE_ALLOW
                                } else {
                                    COREWEBVIEW2_PERMISSION_STATE_DENY
                                });
                                emit(
                                    &tx,
                                    &ctx,
                                    WebEvent::Log(format!(
                                        "Izin {} untuk {}: {} ({}).",
                                        permission_kind_name(kind),
                                        if private {
                                            "situs di tab privat".to_string()
                                        } else {
                                            host.clone()
                                        },
                                        if allow { "diizinkan" } else { "ditolak" },
                                        if private {
                                            "keputusan sesi privat"
                                        } else {
                                            "keputusan tersimpan"
                                        }
                                    )),
                                );
                            }
                            None => match args.GetDeferral() {
                                Ok(deferral) => {
                                    let req_id = next_permission_id();
                                    PENDING_PERMISSIONS.with(|pending| {
                                        pending
                                            .borrow_mut()
                                            .insert(req_id, (args.clone(), deferral));
                                    });
                                    emit(
                                        &tx,
                                        &ctx,
                                        WebEvent::PermissionRequest {
                                            id,
                                            req_id,
                                            kind_code: kind.0,
                                            kind: permission_kind_name(kind),
                                            host,
                                            uri,
                                        },
                                    );
                                }
                                Err(e) => {
                                    // Tanpa deferral tidak bisa menunggu
                                    // jawaban: tolak aman + catat.
                                    let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                                    emit(
                                        &tx,
                                        &ctx,
                                        WebEvent::PermissionDenied {
                                            id,
                                            kind: format!(
                                                "{} (deferral gagal: {e})",
                                                permission_kind_name(kind)
                                            ),
                                            uri,
                                        },
                                    );
                                }
                            },
                        }
                    }
                    Ok(())
                }));
                let _ = webview.add_PermissionRequested(&handler, &mut token);
            }
            // --- Pesan dari halaman: hasil element picker ---
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let handler = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut message = PWSTR::null();
                        if args.TryGetWebMessageAsString(&mut message).is_ok() {
                            handle_picker_message(id, &take_pwstr(message), &tx, &ctx);
                        }
                    }
                    Ok(())
                }));
                let _ = webview.add_WebMessageReceived(&handler, &mut token);
                if let Ok(settings) = webview.Settings() {
                    let _ = settings.SetIsWebMessageEnabled(true);
                }
            }
            // --- Proses renderer gagal ---
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
                    let mut kind = String::from("tidak dikenal");
                    if let Some(args) = args {
                        let mut k = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                        if args.ProcessFailedKind(&mut k).is_ok() {
                            kind = format!("kode {}", k.0);
                        }
                    }
                    emit(&tx, &ctx, WebEvent::ProcessFailed { id, kind });
                    Ok(())
                }));
                let _ = webview.add_ProcessFailed(&handler, &mut token);
            }
            // --- Unduhan ke folder Downloads + download manager
            // (milestone 5): progres, jeda/lanjut/batal. ---
            if let Ok(webview4) = webview.cast::<ICoreWebView2_4>() {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let handler = DownloadStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        match handle_download_start(id, private, &args, &tx, &ctx) {
                            Ok(()) => {}
                            Err(message) => {
                                emit(
                                    &tx,
                                    &ctx,
                                    WebEvent::DownloadError {
                                        tab_id: id,
                                        message,
                                        private,
                                    },
                                );
                            }
                        }
                    }
                    Ok(())
                }));
                let _ = webview4.add_DownloadStarting(&handler, &mut token);
            }
            // --- Zoom berubah (Ctrl+roda di halaman / shell) ---
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let controller_clone = controller.clone();
                let handler = ZoomFactorChangedEventHandler::create(Box::new(move |_, _| {
                    let mut factor = 1.0f64;
                    if controller_clone.ZoomFactor(&mut factor).is_ok() {
                        emit(
                            &tx,
                            &ctx,
                            WebEvent::ZoomChanged {
                                id,
                                percent: crate::daily::zoom_percent_from_factor(factor),
                            },
                        );
                    }
                    Ok(())
                }));
                let _ = controller.add_ZoomFactorChanged(&handler, &mut token);
            }
            // --- Favicon ---
            if let Ok(webview15) = webview.cast::<ICoreWebView2_15>() {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let webview15_clone = webview15.clone();
                let handler = FaviconChangedEventHandler::create(Box::new(move |_, _| {
                    let (tx2, ctx2) = (tx.clone(), ctx.clone());
                    let completed =
                        GetFaviconCompletedHandler::create(Box::new(move |error_code, stream| {
                            if error_code.is_ok() {
                                if let Some(stream) = stream {
                                    if let Some(png) = read_stream(&stream) {
                                        if !png.is_empty() {
                                            emit(&tx2, &ctx2, WebEvent::Favicon { id, png });
                                        }
                                    }
                                }
                            }
                            Ok(())
                        }));
                    let _ = webview15_clone
                        .GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &completed);
                    Ok(())
                }));
                let _ = webview15.add_FaviconChanged(&handler, &mut token);
            }
            // --- Shortcut keyboard saat fokus di halaman web ---
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let handler =
                    AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            if let Some(shortcut) = shortcut_from_args(&args) {
                                let _ = args.SetHandled(true);
                                emit(&tx, &ctx, WebEvent::Shortcut(shortcut));
                            }
                        }
                        Ok(())
                    }));
                let _ = controller.add_AcceleratorKeyPressed(&handler, &mut token);
            }
        }
    }

    fn shortcut_from_args(args: &ICoreWebView2AcceleratorKeyPressedEventArgs) -> Option<Shortcut> {
        unsafe {
            let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
            args.KeyEventKind(&mut kind).ok()?;
            // 0 = KEY_DOWN, 2 = SYSTEM_KEY_DOWN; abaikan key-up.
            if kind.0 != 0 && kind.0 != 2 {
                return None;
            }
            let mut vk: u32 = 0;
            args.VirtualKey(&mut vk).ok()?;
            let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
            let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
            const VK_T: u32 = 0x54;
            const VK_W: u32 = 0x57;
            const VK_L: u32 = 0x4C;
            const VK_R: u32 = 0x52;
            const VK_H: u32 = 0x48;
            const VK_D: u32 = 0x44;
            const VK_F: u32 = 0x46;
            const VK_J: u32 = 0x4A;
            const VK_N: u32 = 0x4E;
            const VK_F5: u32 = 0x74;
            const VK_TAB: u32 = 0x09;
            // Tombol =/+ dan -/_ pada layout umum; Ctrl+Plus
            // sering tiba sebagai VK_OEM_PLUS dengan Shift.
            const VK_OEM_PLUS: u32 = 0xBB;
            const VK_OEM_MINUS: u32 = 0xBD;
            const VK_ADD: u32 = 0x6B;
            const VK_SUBTRACT: u32 = 0x6D;
            match (ctrl, shift, vk) {
                (true, true, VK_H) => Some(Shortcut::ToggleToolbarLock),
                (true, true, VK_N) => Some(Shortcut::PrivateTab),
                (true, _, VK_T) => Some(Shortcut::NewTab),
                (true, _, VK_W) => Some(Shortcut::CloseTab),
                (true, _, VK_L) => Some(Shortcut::FocusAddress),
                (true, _, VK_R) | (false, _, VK_F5) => Some(Shortcut::Reload),
                (true, false, VK_TAB) => Some(Shortcut::NextTab),
                (true, true, VK_TAB) => Some(Shortcut::PrevTab),
                (true, false, VK_D) => Some(Shortcut::Bookmark),
                (true, false, VK_H) => Some(Shortcut::History),
                (true, false, VK_J) => Some(Shortcut::Downloads),
                (true, false, VK_F) => Some(Shortcut::Find),
                (true, _, VK_OEM_PLUS) | (true, _, VK_ADD) => Some(Shortcut::ZoomIn),
                (true, _, VK_OEM_MINUS) | (true, _, VK_SUBTRACT) => Some(Shortcut::ZoomOut),
                (true, _, 0x30) => Some(Shortcut::ZoomReset),
                (true, _, 0x31..=0x39) => Some(Shortcut::TabIndex((vk - 0x31) as usize)),
                _ => None,
            }
        }
    }

    fn read_stream(stream: &windows::Win32::System::Com::IStream) -> Option<Vec<u8>> {
        let mut data = Vec::new();
        let mut buffer = [0u8; 8192];
        loop {
            let mut read: u32 = 0;
            let hr = unsafe {
                stream.Read(
                    buffer.as_mut_ptr() as *mut _,
                    buffer.len() as u32,
                    Some(&mut read),
                )
            };
            if hr.is_err() || read == 0 {
                break;
            }
            data.extend_from_slice(&buffer[..read as usize]);
            if data.len() > 1024 * 1024 {
                break;
            }
        }
        if data.is_empty() {
            None
        } else {
            Some(data)
        }
    }

    fn downloads_dir() -> PathBuf {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            if !profile.trim().is_empty() {
                return PathBuf::from(profile).join("Downloads");
            }
        }
        std::env::temp_dir()
    }

    fn unique_path(dir: &std::path::Path, file_name: &str) -> PathBuf {
        let candidate = dir.join(file_name);
        if !candidate.exists() {
            return candidate;
        }
        let path = std::path::Path::new(file_name);
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "unduhan".to_string());
        let ext = path
            .extension()
            .map(|s| format!(".{}", s.to_string_lossy()))
            .unwrap_or_default();
        for n in 1..1000 {
            let candidate = dir.join(format!("{stem} ({n}){ext}"));
            if !candidate.exists() {
                return candidate;
            }
        }
        dir.join(file_name)
    }

    // --- Operasi unduhan berjalan (milestone 5) ---
    // Objek COM hanya hidup di thread UI; shell memerintah
    // jeda/lanjut/batal lewat download_pause/resume/cancel.
    thread_local! {
        static DOWNLOAD_OPERATIONS: RefCell<
            std::collections::HashMap<u64, ICoreWebView2DownloadOperation>,
        > = RefCell::new(std::collections::HashMap::new());
        /// Unduhan antrean "Nanti" (5.2) yang harus tetap
        /// dijeda sampai pengguna menekan Mulai di panel.
        static QUEUED_DOWNLOADS: RefCell<std::collections::HashSet<u64>> =
            RefCell::new(std::collections::HashSet::new());
        /// Antrean yang jeda-segeranya terbukti belum menahan
        /// byte (peringatan log sekali, tidak banjir).
        static QUEUED_PAUSE_WARNED: RefCell<std::collections::HashSet<u64>> =
            RefCell::new(std::collections::HashSet::new());
        /// Dialog unduhan menunggu keputusan shell (5.2):
        /// args + deferral DownloadStarting ditahan di sini.
        static PENDING_DOWNLOADS: RefCell<
            std::collections::HashMap<u64, PendingDownload>,
        > = RefCell::new(std::collections::HashMap::new());
    }

    struct PendingDownload {
        args: ICoreWebView2DownloadStartingEventArgs,
        deferral: ICoreWebView2Deferral,
        operation: ICoreWebView2DownloadOperation,
        download_id: u64,
        tab_id: u64,
        source_url: String,
        total_bytes: Option<u64>,
        private: bool,
        tx: EventTx,
        ctx: egui::Context,
    }

    fn next_download_id() -> u64 {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }

    fn download_operation(
        download_id: u64,
        action: &str,
        apply: impl FnOnce(&ICoreWebView2DownloadOperation) -> windows::core::Result<()>,
    ) -> std::result::Result<(), String> {
        let operation =
            DOWNLOAD_OPERATIONS.with(|operations| operations.borrow().get(&download_id).cloned());
        match operation {
            Some(operation) => {
                apply(&operation).map_err(|e| format!("{action} unduhan gagal: {e}"))
            }
            None => Err(format!(
                "{action} unduhan gagal: operasi unduhan sudah tidak ada (selesai/dibatalkan)"
            )),
        }
    }

    /// Nama alasan terputus unduhan yang terbaca manusia
    /// (COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON).
    fn interrupt_reason_name(code: i32) -> String {
        let name = match code {
            0 => return String::new(),
            1 => "berkas gagal ditulis",
            2 => "akses berkas ditolak",
            3 => "ruang penyimpanan tidak cukup",
            4 => "nama berkas terlalu panjang",
            5 => "berkas terlalu besar",
            6 => "berkas terdeteksi berbahaya",
            7 => "kesalahan sementara berkas",
            8 => "berkas diblokir kebijakan",
            9 => "pemeriksaan keamanan berkas gagal",
            10 => "berkas terlalu pendek",
            11 => "hash berkas tidak cocok",
            12 => "kegagalan jaringan",
            13 => "jaringan timeout",
            14 => "jaringan terputus",
            15 => "server tidak terjangkau",
            16 => "permintaan jaringan tidak sah",
            17 => "server gagal",
            18 => "server tidak mendukung lanjut unduhan",
            19 => "konten server tidak sah",
            20 => "server meminta otorisasi (401)",
            21 => "sertifikat server bermasalah",
            22 => "akses server ditolak (403)",
            23 => "respons server tidak terduga",
            24 => "ukuran konten server tidak cocok",
            25 => "pengalihan lintas asal ditolak",
            26 => "dibatalkan pengguna",
            27 => "aplikasi ditutup",
            28 => "dijeda pengguna",
            29 => "proses unduhan crash",
            _ => "penyebab tidak dikenal",
        };
        format!("{name} (kode {code})")
    }

    /// Baca keadaan operasi unduhan jadi event progres shell.
    fn emit_download_progress(
        download_id: u64,
        operation: &ICoreWebView2DownloadOperation,
        tx: &EventTx,
        ctx: &egui::Context,
    ) {
        unsafe {
            let mut received: i64 = 0;
            let _ = operation.BytesReceived(&mut received);
            let mut total: i64 = -1;
            let _ = operation.TotalBytesToReceive(&mut total);
            let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
            let _ = operation.State(&mut state);
            let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
            let _ = operation.InterruptReason(&mut reason);
            // COREWEBVIEW2_DOWNLOAD_STATE: 0 berjalan,
            // 1 terputus, 2 selesai. Terputus karena dijeda
            // pengguna (alasan 28) tampil sebagai dijeda;
            // dibatalkan pengguna (26) sebagai dibatalkan.
            let mut status = match (state.0, reason.0) {
                (2, _) => crate::daily::DownloadStatus::Completed,
                (1, 26) => crate::daily::DownloadStatus::Canceled,
                (1, 28) => crate::daily::DownloadStatus::Paused,
                (1, _) => crate::daily::DownloadStatus::Interrupted,
                _ => crate::daily::DownloadStatus::Running,
            };
            // Antrean "Nanti": jeda segera dan tahan. Pause
            // dicoba lagi tiap progres sampai keadaan dijeda
            // teramati (Pause bisa gagal bila operasi belum
            // benar-benar berjalan sesaat setelah deferral).
            let queued = QUEUED_DOWNLOADS.with(|q| q.borrow().contains(&download_id));
            if queued {
                match status {
                    crate::daily::DownloadStatus::Running => {
                        let _ = operation.Pause();
                        if received > 1_048_576 {
                            let first =
                                QUEUED_PAUSE_WARNED.with(|w| w.borrow_mut().insert(download_id));
                            if first {
                                emit(
                                    tx,
                                    ctx,
                                    WebEvent::Log(
                                        "Antrean unduhan belum berhasil dijeda WebView2; byte masih masuk, Pause dicoba lagi tiap progres."
                                            .to_string(),
                                    ),
                                );
                            }
                        }
                        status = crate::daily::DownloadStatus::Queued;
                    }
                    crate::daily::DownloadStatus::Paused => {
                        status = crate::daily::DownloadStatus::Queued;
                    }
                    crate::daily::DownloadStatus::Completed
                    | crate::daily::DownloadStatus::Canceled => {
                        QUEUED_DOWNLOADS.with(|q| {
                            q.borrow_mut().remove(&download_id);
                        });
                    }
                    _ => {}
                }
            }
            if matches!(
                status,
                crate::daily::DownloadStatus::Completed | crate::daily::DownloadStatus::Canceled
            ) {
                // Operasi selesai tidak perlu disimpan; yang
                // dijeda/terputus tetap disimpan agar bisa
                // dilanjutkan dari panel.
                DOWNLOAD_OPERATIONS.with(|operations| {
                    operations.borrow_mut().remove(&download_id);
                });
            }
            emit(
                tx,
                ctx,
                WebEvent::DownloadProgress {
                    download_id,
                    received_bytes: received.max(0) as u64,
                    total_bytes: if total > 0 { Some(total as u64) } else { None },
                    status,
                    interrupt_reason: interrupt_reason_name(reason.0),
                },
            );
        }
    }

    /// Pasang handler progres + daftarkan operasi unduhan
    /// yang sudah diputuskan shell (langsung/antre).
    fn begin_download(
        pending: PendingDownload,
        decision: crate::daily::DownloadDecision,
    ) -> std::result::Result<(), String> {
        unsafe {
            let target_wide = wide(&decision.target_path);
            pending
                .args
                .SetResultFilePath(PCWSTR::from_raw(target_wide.as_ptr()))
                .map_err(|e| format!("gagal menentukan tujuan unduhan: {e}"))?;
            // Sembunyikan dialog unduhan bawaan; dialog/panel
            // YukiSurf yang menampilkan progresnya.
            let _ = pending.args.SetHandled(true);
            let _ = pending.args.SetCancel(false);
            let _ = pending.deferral.Complete();
            let download_id = pending.download_id;
            DOWNLOAD_OPERATIONS.with(|operations| {
                operations
                    .borrow_mut()
                    .insert(download_id, pending.operation.clone());
            });
            if decision.queued {
                QUEUED_DOWNLOADS.with(|queued| {
                    queued.borrow_mut().insert(download_id);
                });
                // Jeda segera; bila operasi belum berjalan,
                // emit_download_progress mencoba lagi.
                let _ = pending.operation.Pause();
            }
            emit(
                &pending.tx,
                &pending.ctx,
                WebEvent::DownloadStarted {
                    download_id,
                    tab_id: pending.tab_id,
                    file_name: decision.file_name.clone(),
                    source_url: pending.source_url.clone(),
                    target_path: decision.target_path.clone(),
                    total_bytes: pending.total_bytes,
                    private: pending.private,
                    category: decision.category.clone(),
                    queued: decision.queued,
                },
            );
            attach_download_handlers(download_id, &pending.operation, &pending.tx, &pending.ctx);
            Ok(())
        }
    }

    fn attach_download_handlers(
        download_id: u64,
        operation: &ICoreWebView2DownloadOperation,
        tx: &EventTx,
        ctx: &egui::Context,
    ) {
        unsafe {
            // Progres byte diredam 250ms; perubahan keadaan
            // selalu diteruskan seketika.
            let last_emit = Rc::new(std::cell::Cell::new(
                std::time::Instant::now() - std::time::Duration::from_secs(1),
            ));
            {
                let (tx2, ctx2) = (tx.clone(), ctx.clone());
                let last_emit = last_emit.clone();
                let handler =
                    BytesReceivedChangedEventHandler::create(Box::new(move |operation, _| {
                        if last_emit.get().elapsed() >= std::time::Duration::from_millis(250) {
                            last_emit.set(std::time::Instant::now());
                            if let Some(operation) = operation {
                                emit_download_progress(download_id, &operation, &tx2, &ctx2);
                            }
                        }
                        Ok(())
                    }));
                let mut token: i64 = 0;
                let _ = operation.add_BytesReceivedChanged(&handler, &mut token);
            }
            {
                let (tx2, ctx2) = (tx.clone(), ctx.clone());
                let handler = StateChangedEventHandler::create(Box::new(move |operation, _| {
                    if let Some(operation) = operation {
                        emit_download_progress(download_id, &operation, &tx2, &ctx2);
                    }
                    Ok(())
                }));
                let mut token: i64 = 0;
                let _ = operation.add_StateChanged(&handler, &mut token);
            }
        }
    }

    /// Jawab dialog unduhan: Some = mulai/antre, None = batal
    /// (SetCancel, unduhan tidak jalan). False bila sudah
    /// tidak menunggu (timeout/sudah dijawab).
    fn resolve_pending_download(
        req_id: u64,
        decision: Option<crate::daily::DownloadDecision>,
    ) -> bool {
        let pending = PENDING_DOWNLOADS.with(|pending| pending.borrow_mut().remove(&req_id));
        let Some(pending) = pending else {
            return false;
        };
        match decision {
            Some(decision) => {
                let (tx, ctx, private, tab_id) = (
                    pending.tx.clone(),
                    pending.ctx.clone(),
                    pending.private,
                    pending.tab_id,
                );
                if let Err(message) = begin_download(pending, decision) {
                    emit(
                        &tx,
                        &ctx,
                        WebEvent::DownloadError {
                            tab_id,
                            message,
                            private,
                        },
                    );
                }
                true
            }
            None => unsafe {
                let _ = pending.args.SetCancel(true);
                let _ = pending.args.SetHandled(true);
                let _ = pending.deferral.Complete();
                true
            },
        }
    }

    fn handle_download_start(
        id: u64,
        private: bool,
        args: &ICoreWebView2DownloadStartingEventArgs,
        tx: &EventTx,
        ctx: &egui::Context,
    ) -> std::result::Result<(), String> {
        unsafe {
            let operation = args
                .DownloadOperation()
                .map_err(|e| format!("unduhan gagal dimulai: {e}"))?;
            let mut uri = PWSTR::null();
            let uri = if operation.Uri(&mut uri).is_ok() {
                take_pwstr(uri)
            } else {
                String::new()
            };
            let mut default_path = PWSTR::null();
            let default_path = if args.ResultFilePath(&mut default_path).is_ok() {
                take_pwstr(default_path)
            } else {
                String::new()
            };
            let raw_name = std::path::Path::new(&default_path)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            // Nama dari server dibersihkan dari karakter
            // terlarang Windows sebelum ditampilkan di dialog.
            let file_name = crate::daily::sanitize_file_name(&raw_name);
            let mut total: i64 = -1;
            let _ = operation.TotalBytesToReceive(&mut total);
            let total_bytes = if total > 0 { Some(total as u64) } else { None };
            let download_id = next_download_id();
            // Tahan DownloadStarting dengan deferral: shell
            // menampilkan dialog gaya IDM (atau langsung
            // memutuskan bila toggle tanya mati) lalu menjawab
            // resolve_download. Tab lain tetap bisa dipakai
            // selama dialog menunggu.
            match args.GetDeferral() {
                Ok(deferral) => {
                    let req_id = next_download_id();
                    PENDING_DOWNLOADS.with(|pending| {
                        pending.borrow_mut().insert(
                            req_id,
                            PendingDownload {
                                args: args.clone(),
                                deferral,
                                operation,
                                download_id,
                                tab_id: id,
                                source_url: uri.clone(),
                                total_bytes,
                                private,
                                tx: tx.clone(),
                                ctx: ctx.clone(),
                            },
                        );
                    });
                    emit(
                        tx,
                        ctx,
                        WebEvent::DownloadPrompt {
                            req_id,
                            download_id,
                            tab_id: id,
                            file_name,
                            source_url: uri,
                            total_bytes,
                            private,
                        },
                    );
                    Ok(())
                }
                Err(e) => {
                    // Tanpa deferral tidak bisa menunggu dialog:
                    // unduh langsung ke Downloads (perilaku lama)
                    // dan catat alasannya, tidak diam-diam.
                    emit(
                        tx,
                        ctx,
                        WebEvent::Log(format!(
                            "Dialog unduhan tidak bisa ditahan (deferral gagal: {e}); unduhan langsung ke folder Downloads."
                        )),
                    );
                    let dir = downloads_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    let target = unique_path(&dir, &file_name);
                    let final_name = target
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| file_name.clone());
                    let target_wide = wide(&target.to_string_lossy());
                    args.SetResultFilePath(PCWSTR::from_raw(target_wide.as_ptr()))
                        .map_err(|e| format!("gagal menentukan tujuan unduhan: {e}"))?;
                    let _ = args.SetHandled(true);
                    DOWNLOAD_OPERATIONS.with(|operations| {
                        operations
                            .borrow_mut()
                            .insert(download_id, operation.clone());
                    });
                    emit(
                        tx,
                        ctx,
                        WebEvent::DownloadStarted {
                            download_id,
                            tab_id: id,
                            file_name: final_name,
                            source_url: uri,
                            target_path: target.display().to_string(),
                            total_bytes,
                            private,
                            category: "General".to_string(),
                            queued: false,
                        },
                    );
                    attach_download_handlers(download_id, &operation, tx, ctx);
                    Ok(())
                }
            }
        }
    }

    /// Petakan konteks WebView2 ke tipe request adblock-rust.
    /// Fetch dipetakan ke xmlhttprequest (seperti uBlock Origin:
    /// aturan $xhr memang dimaksudkan untuk API fetch juga).
    fn request_type_name(context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
        match context.0 {
            1 => "document",
            2 => "stylesheet",
            3 => "image",
            4 => "media",
            5 => "font",
            6 => "script",
            7 | 8 => "xmlhttprequest",
            11 => "websocket",
            14 => "ping",
            15 => "csp_report",
            _ => "other",
        }
    }

    fn handle_resource_request(
        id: u64,
        env: &ICoreWebView2Environment,
        adblock: &Arc<AdblockShared>,
        args: &ICoreWebView2WebResourceRequestedEventArgs,
        tx: &EventTx,
        ctx: &egui::Context,
    ) {
        unsafe {
            let Ok(request) = args.Request() else {
                return;
            };
            let mut uri = PWSTR::null();
            if request.Uri(&mut uri).is_err() {
                return;
            }
            let url = take_pwstr(uri);
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return;
            }
            let mut method = PWSTR::null();
            let method = if request.Method(&mut method).is_ok() {
                take_pwstr(method)
            } else {
                "GET".to_string()
            };
            let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
            let _ = args.ResourceContext(&mut context);
            let request_type = request_type_name(context);
            let source_url = adblock.doc_url(id);
            // Lapisan privasi: cookie pihak ketiga tidak dikirim
            // (WebView2 tidak punya API blokir cookie pihak ketiga;
            // header Cookie dibuang di sini, jujur di Pengaturan).
            if adblock.should_strip_cookies(&url, &source_url) {
                if let Ok(headers) = request.Headers() {
                    let cookie = wide("Cookie");
                    let _ = headers.RemoveHeader(PCWSTR::from_raw(cookie.as_ptr()));
                }
            }
            match adblock.check(&url, &source_url, request_type, &method) {
                Decision::Allow => {}
                Decision::Redirect { content_type, body } => {
                    if let Some(response) = body_response(env, &content_type, &body) {
                        let _ = args.SetResponse(&response);
                    }
                    emit(
                        tx,
                        ctx,
                        WebEvent::Blocked {
                            id,
                            source_host: host_of(&source_url),
                            url,
                            kind: format!("{request_type} (redirect jinak)"),
                        },
                    );
                }
                Decision::Rewrite(rewritten) => {
                    // $removeparam: parameter pelacak dibuang.
                    let wide_url = wide(&rewritten);
                    let _ = request.SetUri(PCWSTR::from_raw(wide_url.as_ptr()));
                }
                Decision::Block => {
                    if let Some(response) = blocked_response(env, request_type) {
                        let _ = args.SetResponse(&response);
                    }
                    emit(
                        tx,
                        ctx,
                        WebEvent::Blocked {
                            id,
                            source_host: host_of(&source_url),
                            url,
                            kind: request_type.to_string(),
                        },
                    );
                }
            }
        }
    }

    /// Respons kosong yang tidak merusak halaman: script/style
    /// kosong valid, gambar 1x1 transparan, frame dokumen kosong,
    /// sisanya 204 No Content.
    fn blocked_response(
        env: &ICoreWebView2Environment,
        request_type: &str,
    ) -> Option<ICoreWebView2WebResourceResponse> {
        // GIF transparan 1x1.
        const GIF_1X1: &[u8] = &[
            0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x21, 0xf9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2c,
            0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00,
            0x3b,
        ];
        let (status, content_type, body): (i32, &str, &[u8]) = match request_type {
            "script" => (200, "application/javascript", b""),
            "stylesheet" => (200, "text/css", b""),
            "image" => (200, "image/gif", GIF_1X1),
            "subdocument" => (
                200,
                "text/html",
                b"<!doctype html><html><body></body></html>",
            ),
            _ => (204, "text/plain", b""),
        };
        let stream: Option<IStream> = if body.is_empty() {
            None
        } else {
            unsafe { SHCreateMemStream(Some(body)) }
        };
        let reason = wide("Blocked by YukiSurf");
        let headers = wide(&format!(
            "Content-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store",
            body.len()
        ));
        unsafe {
            env.CreateWebResourceResponse(
                stream.as_ref(),
                status,
                PCWSTR::from_raw(reason.as_ptr()),
                PCWSTR::from_raw(headers.as_ptr()),
            )
            .ok()
        }
    }

    /// Respons $redirect: isi sumber daya jinak apa adanya.
    fn body_response(
        env: &ICoreWebView2Environment,
        content_type: &str,
        body: &[u8],
    ) -> Option<ICoreWebView2WebResourceResponse> {
        let stream: Option<IStream> = if body.is_empty() {
            None
        } else {
            unsafe { SHCreateMemStream(Some(body)) }
        };
        let reason = wide("OK");
        let headers = wide(&format!(
            "Content-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store",
            body.len()
        ));
        unsafe {
            env.CreateWebResourceResponse(
                stream.as_ref(),
                200,
                PCWSTR::from_raw(reason.as_ptr()),
                PCWSTR::from_raw(headers.as_ptr()),
            )
            .ok()
        }
    }

    /// Script penyuntik CSS kosmetik. Dijaga cek host supaya script
    /// untuk satu situs tidak pernah menyembunyikan elemen di situs
    /// lain; MutationObserver memasang ulang style bila halaman
    /// (SPA) membuangnya. Ini bukan scriptlet filter list.
    fn cosmetic_script(host: &str, element_id: &str, css: &str) -> String {
        let host_json = serde_json::to_string(host).unwrap_or_else(|_| "\"\"".to_string());
        let css_json = serde_json::to_string(css).unwrap_or_else(|_| "\"\"".to_string());
        let id_json = serde_json::to_string(element_id).unwrap_or_else(|_| "\"\"".to_string());
        format!(
            "(function(){{try{{var h={host_json};var loc=location.hostname.toLowerCase();\
             if(loc!==h&&!loc.endsWith('.'+h))return;\
             var css={css_json};if(!css)return;\
             var apply=function(){{var el=document.getElementById({id_json});\
             if(!el){{el=document.createElement('style');el.id={id_json};\
             (document.head||document.documentElement).appendChild(el);}}\
             if(el.textContent!==css)el.textContent=css;}};\
             apply();\
             if(document.documentElement&&window.MutationObserver){{\
             new MutationObserver(function(){{apply();}}).observe(\
             document.documentElement,{{childList:true,subtree:false}});}}\
             }}catch(e){{}}}})();"
        )
    }

    fn execute_script(webview: &ICoreWebView2, script: &str) {
        let wide_script = wide(script);
        let handler = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
        unsafe {
            let _ = webview.ExecuteScript(PCWSTR::from_raw(wide_script.as_ptr()), &handler);
        }
    }

    /// Pasang script kosmetik document-created untuk URL tujuan dan
    /// cabut script navigasi sebelumnya.
    /// Pasang script document-created (CSS kosmetik + scriptlet)
    /// untuk URL tujuan dan cabut script navigasi sebelumnya, agar
    /// tidak menumpuk dan tidak bocor ke situs lain. Scriptlet hanya
    /// lewat jalur ini (sejak dokumen dibuat, konteks halaman
    /// utama); SPA yang pindah rute tidak disuntik ulang karena
    /// proxy scriptlet tetap hidup di dokumen yang sama.
    #[allow(clippy::too_many_arguments)]
    fn prepare_cosmetic(
        id: u64,
        webview: &ICoreWebView2,
        adblock: &Arc<AdblockShared>,
        cosmetic: &Rc<RefCell<CosmeticState>>,
        url: &str,
        tx: &EventTx,
        ctx: &egui::Context,
        wait: bool,
    ) {
        let host = host_of(url);
        // Adblock mati / situs di-whitelist / mesin belum siap:
        // tidak ada CSS, tidak ada scriptlet; cabut registrasi lama.
        let Some(resources) = adblock.cosmetic(url) else {
            let mut state = cosmetic.borrow_mut();
            for script_id in state.script_ids.drain(..) {
                let wide_id = wide(&script_id);
                unsafe {
                    let _ = webview
                        .RemoveScriptToExecuteOnDocumentCreated(PCWSTR::from_raw(wide_id.as_ptr()));
                }
            }
            state.prepared_key = 0;
            state.prepared_count = 0;
            state.last_url = url.to_string();
            drop(state);
            emit(
                tx,
                ctx,
                WebEvent::Scriptlets {
                    id,
                    host,
                    names: Vec::new(),
                },
            );
            return;
        };
        // Kunci isi registrasi: sama dengan yang terpasang =
        // pertahankan (persisten antar-navigasi sehost, termasuk
        // muat ulang dan kembali/maju). Berbeda (host/mesin/
        // daftar berubah) = cabut lama, pasang baru.
        let key = {
            use std::collections::hash_map::DefaultHasher;
            use std::hash::{Hash, Hasher};
            let mut hasher = DefaultHasher::new();
            host.hash(&mut hasher);
            resources.css.hash(&mut hasher);
            resources.script.hash(&mut hasher);
            resources.procedural.hash(&mut hasher);
            hasher.finish()
        };
        {
            let mut state = cosmetic.borrow_mut();
            state.exceptions = resources.exceptions.clone();
            state.generichide = resources.generichide;
            state.last_url = url.to_string();
            if state.prepared_key == key
                && key != 0
                && (!wait || state.script_ids.len() >= state.prepared_count)
            {
                drop(state);
                emit(
                    tx,
                    ctx,
                    WebEvent::Scriptlets {
                        id,
                        host,
                        names: resources.scriptlet_names,
                    },
                );
                return;
            }
            for script_id in state.script_ids.drain(..) {
                let wide_id = wide(&script_id);
                unsafe {
                    let _ = webview
                        .RemoveScriptToExecuteOnDocumentCreated(PCWSTR::from_raw(wide_id.as_ptr()));
                }
            }
            state.prepared_key = key;
            state.prepared_count = usize::MAX;
        }
        let mut scripts: Vec<String> = Vec::new();
        if !resources.css.is_empty() {
            scripts.push(cosmetic_script(&host, "yukisurf-cosmetic", &resources.css));
        }
        if !resources.script.trim().is_empty() {
            scripts.push(crate::scriptlets::wrap_scriptlet_script(
                &host,
                &resources.script,
            ));
        }
        if !resources.procedural.is_empty() {
            scripts.push(crate::adblock::procedural_script(
                &host,
                &resources.procedural,
            ));
        }
        cosmetic.borrow_mut().prepared_count = scripts.len();
        for script in &scripts {
            add_document_created_script(webview, cosmetic, script, tx, ctx, wait);
        }
        emit(
            tx,
            ctx,
            WebEvent::Scriptlets {
                id,
                host,
                names: resources.scriptlet_names,
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn add_document_created_script(
        webview: &ICoreWebView2,
        cosmetic: &Rc<RefCell<CosmeticState>>,
        script: &str,
        tx: &EventTx,
        ctx: &egui::Context,
        wait: bool,
    ) {
        if wait {
            // Tunggu handler registrasi selesai: hanya sesudah
            // itu Microsoft menjamin script jalan sebelum script
            // halaman pada navigasi berikutnya. Dipakai sebelum
            // Navigate dari shell dan saat mesin diperbarui;
            // tidak pernah dari dalam callback WebView2.
            let (send, recv) = mpsc::channel::<std::result::Result<String, String>>();
            let webview_clone = webview.clone();
            let script_owned = script.to_string();
            let result =
                AddScriptToExecuteOnDocumentCreatedCompletedHandler::wait_for_async_operation(
                    Box::new(move |handler| unsafe {
                        let wide_script = wide(&script_owned);
                        webview_clone
                            .AddScriptToExecuteOnDocumentCreated(
                                PCWSTR::from_raw(wide_script.as_ptr()),
                                &handler,
                            )
                            .map_err(webview2_com::Error::WindowsError)
                    }),
                    Box::new(move |error_code, script_id| {
                        let outcome = match error_code {
                            Ok(()) if !script_id.is_empty() => Ok(script_id),
                            Ok(()) => Err("id script kosong".to_string()),
                            Err(e) => Err(format!("{e:?}")),
                        };
                        let _ = send.send(outcome);
                        Ok(())
                    }),
                );
            match result.map_err(|e| e.to_string()).and_then(|_| {
                recv.recv()
                    .map_err(|_| "registrasi script tidak merespons".to_string())?
            }) {
                Ok(script_id) => cosmetic.borrow_mut().script_ids.push(script_id),
                Err(error) => {
                    // Kegagalan registrasi tidak diam-diam: tanpa
                    // ini scriptlet tidak jalan di document_start.
                    cosmetic.borrow_mut().prepared_key = 0;
                    emit(
                        tx,
                        ctx,
                        WebEvent::Log(format!(
                            "Registrasi scriptlet document-created gagal: {error}"
                        )),
                    );
                }
            }
            return;
        }
        let wide_script = wide(script);
        let cosmetic_clone = cosmetic.clone();
        let (handler_tx, handler_ctx) = (tx.clone(), ctx.clone());
        let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(
            move |error_code, script_id| {
                // webview2-com mengonversi PCWSTR callback jadi String.
                if error_code.is_ok() && !script_id.is_empty() {
                    cosmetic_clone.borrow_mut().script_ids.push(script_id);
                } else {
                    cosmetic_clone.borrow_mut().prepared_key = 0;
                    emit(
                        &handler_tx,
                        &handler_ctx,
                        WebEvent::Log(format!(
                            "Registrasi scriptlet document-created gagal: {error_code:?}"
                        )),
                    );
                }
                Ok(())
            },
        ));
        if let Err(e) = unsafe {
            webview.AddScriptToExecuteOnDocumentCreated(
                PCWSTR::from_raw(wide_script.as_ptr()),
                &handler,
            )
        } {
            cosmetic.borrow_mut().prepared_key = 0;
            emit(
                tx,
                ctx,
                WebEvent::Log(format!(
                    "Registrasi scriptlet document-created gagal dimulai: {e}"
                )),
            );
        }
    }

    /// Suntik CSS kosmetik ke dokumen yang sudah jalan (jaminan
    /// setelah navigasi selesai / SPA pindah rute), lalu minta
    /// class/id halaman untuk selector generik.
    #[allow(clippy::too_many_arguments)]
    fn apply_cosmetic(
        id: u64,
        webview: &ICoreWebView2,
        adblock: &Arc<AdblockShared>,
        cosmetic: &Rc<RefCell<CosmeticState>>,
        url: &str,
        tx: &EventTx,
        ctx: &egui::Context,
    ) {
        if url.is_empty() || url == "about:blank" {
            return;
        }
        let host = host_of(url);
        let Some(resources) = adblock.cosmetic(url) else {
            // Mesin belum siap / adblock mati / whitelist:
            // laporkan kosong supaya perisai tidak menampilkan
            // nama basi dari dokumen/host sebelumnya (SPA).
            emit(
                tx,
                ctx,
                WebEvent::Scriptlets {
                    id,
                    host,
                    names: Vec::new(),
                },
            );
            return;
        };
        // Laporkan nama cocok SEBENARNYA untuk URL ini sesudah
        // navigasi selesai/SPA pindah rute. Tanpa ini perisai
        // bergantung hanya pada event prepare_cosmetic yang
        // bisa terhapus NavStarting (bug 2026-12-31) atau basi
        // saat SPA pindah dari watch ke Shorts.
        emit(
            tx,
            ctx,
            WebEvent::Scriptlets {
                id,
                host: host.clone(),
                names: resources.scriptlet_names.clone(),
            },
        );
        {
            let mut state = cosmetic.borrow_mut();
            state.exceptions = resources.exceptions.clone();
            state.generichide = resources.generichide;
            state.last_url = url.to_string();
        }
        if !resources.css.is_empty() {
            execute_script(
                webview,
                &cosmetic_script(&host, "yukisurf-cosmetic", &resources.css),
            );
        }
        // Jaminan scriptlet (v0.1.1): bila script document-created
        // terlambat/tidak jalan untuk dokumen ini, suntik sekarang;
        // marker per host di wrapper mencegah injeksi dobel dan
        // SPA pindah host tetap dapat scriptlet host barunya.
        if !resources.script.trim().is_empty() {
            execute_script(
                webview,
                &crate::scriptlets::wrap_scriptlet_script(&host, &resources.script),
            );
        }
        if !resources.procedural.is_empty() {
            execute_script(
                webview,
                &crate::adblock::procedural_script(&host, &resources.procedural),
            );
        }
        if resources.generichide {
            return;
        }
        // Kumpulkan class/id yang benar-benar ada (dibatasi) untuk
        // selector generik; hasil JSON kembali lewat callback.
        let collect = "(function(){try{var c={},i={},n=0;\
            var els=document.querySelectorAll('[class],[id]');\
            for(var k=0;k<els.length&&n<4000;k++){var e=els[k];\
            if(e.id&&!i[e.id]){i[e.id]=1;n++;}\
            if(e.classList){for(var j=0;j<e.classList.length;j++){\
            var cl=e.classList[j];if(cl&&!c[cl]){c[cl]=1;n++;}}}}\
            return JSON.stringify({c:Object.keys(c).slice(0,2000),\
            i:Object.keys(i).slice(0,2000)});}catch(e){return '';}})()";
        let wide_script = wide(collect);
        let adblock_clone = adblock.clone();
        let cosmetic_clone = cosmetic.clone();
        let webview_clone = webview.clone();
        let host_clone = host.clone();
        let handler = ExecuteScriptCompletedHandler::create(Box::new(move |error_code, result| {
            if error_code.is_err() || result.is_empty() {
                return Ok(());
            }
            let result_text = result;
            // ExecuteScript mengembalikan hasil sebagai JSON string.
            let inner: String = serde_json::from_str(&result_text).unwrap_or_default();
            #[derive(serde::Deserialize)]
            struct Collected {
                c: Vec<String>,
                i: Vec<String>,
            }
            let Ok(collected) = serde_json::from_str::<Collected>(&inner) else {
                return Ok(());
            };
            let exceptions = cosmetic_clone.borrow().exceptions.clone();
            let css = adblock_clone.generic_css(&collected.c, &collected.i, &exceptions);
            if !css.is_empty() {
                // Elemen style terpisah dari CSS spesifik situs
                // supaya keduanya tidak saling menimpa.
                execute_script(
                    &webview_clone,
                    &cosmetic_script(&host_clone, "yukisurf-cosmetic-generic", &css),
                );
            }
            Ok(())
        }));
        unsafe {
            let _ = webview.ExecuteScript(PCWSTR::from_raw(wide_script.as_ptr()), &handler);
        }
    }
    // --- Permintaan izin yang menunggu jawaban pengguna ---
    // Args + deferral COM hanya hidup di thread UI, jadi disimpan
    // thread-local; shell menjawab lewat resolve_permission.
    thread_local! {
        static PENDING_PERMISSIONS: RefCell<
            std::collections::HashMap<
                u64,
                (
                    ICoreWebView2PermissionRequestedEventArgs,
                    ICoreWebView2Deferral,
                ),
            >,
        > = RefCell::new(std::collections::HashMap::new());
    }

    fn next_permission_id() -> u64 {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }

    fn resolve_pending_permission(req_id: u64, allow: bool) -> bool {
        let entry = PENDING_PERMISSIONS.with(|pending| pending.borrow_mut().remove(&req_id));
        match entry {
            Some((args, deferral)) => unsafe {
                let _ = args.SetState(if allow {
                    COREWEBVIEW2_PERMISSION_STATE_ALLOW
                } else {
                    COREWEBVIEW2_PERMISSION_STATE_DENY
                });
                let _ = deferral.Complete();
                true
            },
            None => false,
        }
    }

    /// Pesan element picker dari halaman (JSON lewat
    /// chrome.webview.postMessage). Pesan lain diabaikan.
    fn handle_picker_message(id: u64, message: &str, tx: &EventTx, ctx: &egui::Context) {
        #[derive(serde::Deserialize)]
        struct PickerMessage {
            #[serde(rename = "type")]
            kind: String,
            #[serde(default)]
            host: String,
            #[serde(default)]
            node: Option<crate::adblock::PickerNode>,
            #[serde(default)]
            ancestors: Vec<crate::adblock::PickerNode>,
        }
        let Ok(parsed) = serde_json::from_str::<PickerMessage>(message) else {
            return;
        };
        match parsed.kind.as_str() {
            "yukisurf-picker-picked" => {
                if let Some(node) = parsed.node {
                    emit(
                        tx,
                        ctx,
                        WebEvent::PickerPicked {
                            id,
                            host: parsed.host,
                            node,
                            ancestors: parsed.ancestors,
                        },
                    );
                }
            }
            "yukisurf-picker-cancelled" => {
                emit(tx, ctx, WebEvent::PickerCancelled { id });
            }
            _ => {}
        }
    }

    /// Element picker (milestone 3.1): sorot elemen di bawah
    /// kursor, klik memilih + menyembunyikan sebagai pratinjau,
    /// Esc membatalkan. Data elemen (tag/id/class/leluhur) dikirim
    /// ke shell; selector stabil dibangun di Rust (teruji unit).
    const PICKER_SCRIPT: &str = r#"
(function(){
  try{
    if(window.__yukisurfPickerCleanup)window.__yukisurfPickerCleanup(true);
    var overlay=document.createElement('div');
    overlay.id='yukisurf-picker-overlay';
    overlay.style.cssText='position:fixed;z-index:2147483647;pointer-events:none;'+
      'border:2px solid #7FD4FF;background:rgba(127,212,255,0.18);display:none;';
    var banner=document.createElement('div');
    banner.id='yukisurf-picker-banner';
    banner.textContent='Klik elemen yang mau disembunyikan — Esc untuk batal';
    banner.style.cssText='position:fixed;z-index:2147483647;left:50%;top:14px;'+
      'transform:translateX(-50%);background:#0B1220;color:#EAF4FF;'+
      'border:1px solid #7FD4FF;border-radius:12px;padding:8px 14px;'+
      'font:14px system-ui,sans-serif;pointer-events:none;';
    document.documentElement.appendChild(overlay);
    document.documentElement.appendChild(banner);
    var current=null, preview=null, previewDisplay='';
    function nodeData(el){
      var nth=1, sib=el;
      while((sib=sib.previousElementSibling)){if(sib.tagName===el.tagName)nth++;}
      return {tag:el.tagName||'',id:el.id||'',
        classes:el.classList?Array.prototype.slice.call(el.classList):[],nth:nth};
    }
    function onMove(e){
      var el=document.elementFromPoint(e.clientX,e.clientY);
      if(!el||el===overlay||el===banner)return;
      current=el;
      var r=el.getBoundingClientRect();
      overlay.style.display='block';
      overlay.style.left=r.left+'px';overlay.style.top=r.top+'px';
      overlay.style.width=r.width+'px';overlay.style.height=r.height+'px';
    }
    function cleanup(restore){
      document.removeEventListener('mousemove',onMove,true);
      document.removeEventListener('click',onClick,true);
      document.removeEventListener('keydown',onKey,true);
      if(overlay.parentNode)overlay.parentNode.removeChild(overlay);
      if(banner.parentNode)banner.parentNode.removeChild(banner);
      if(restore&&preview){preview.style.display=previewDisplay;}
      preview=null;current=null;
      window.__yukisurfPickerCleanup=null;
    }
    window.__yukisurfPickerCleanup=cleanup;
    function onClick(e){
      if(!current)return;
      e.preventDefault();e.stopPropagation();
      var el=current;
      var ancestors=[],p=el.parentElement;
      while(p&&ancestors.length<6){ancestors.push(nodeData(p));p=p.parentElement;}
      preview=el;previewDisplay=el.style.display||'';
      el.style.setProperty('display','none','important');
      overlay.style.display='none';
      banner.textContent='Elemen disembunyikan sebagai pratinjau — Simpan atau Batal di panel YukiSurf';
      document.removeEventListener('mousemove',onMove,true);
      document.removeEventListener('click',onClick,true);
      try{
        window.chrome.webview.postMessage(JSON.stringify({
          type:'yukisurf-picker-picked',host:location.hostname,
          node:nodeData(el),ancestors:ancestors}));
      }catch(err){}
    }
    function onKey(e){
      if(e.key==='Escape'){
        cleanup(true);
        try{window.chrome.webview.postMessage(JSON.stringify(
          {type:'yukisurf-picker-cancelled'}));}catch(err){}
      }
    }
    document.addEventListener('mousemove',onMove,true);
    document.addEventListener('click',onClick,true);
    document.addEventListener('keydown',onKey,true);
  }catch(err){}
})();
"#;
}

#[cfg(test)]
mod clear_site_tests {
    use super::{clear_site_action, cookie_domains_to_clear, ClearSiteAction};

    #[test]
    fn cookie_domains_host_plus_parent() {
        assert_eq!(
            cookie_domains_to_clear("www.youtube.com"),
            vec!["www.youtube.com", "youtube.com"]
        );
        assert_eq!(
            cookie_domains_to_clear("music.youtube.com"),
            vec!["music.youtube.com", "youtube.com"]
        );
        assert_eq!(cookie_domains_to_clear("youtube.com"), vec!["youtube.com"]);
        assert_eq!(
            cookie_domains_to_clear("WWW.YouTube.COM."),
            vec!["www.youtube.com", "youtube.com"]
        );
        // Akhiran dua label: co.id tidak pernah jadi induk.
        assert_eq!(
            cookie_domains_to_clear("www.example.co.id"),
            vec!["www.example.co.id", "example.co.id"]
        );
        assert_eq!(
            cookie_domains_to_clear("example.co.id"),
            vec!["example.co.id"]
        );
        assert!(cookie_domains_to_clear("").is_empty());
        assert_eq!(cookie_domains_to_clear("localhost"), vec!["localhost"]);
    }

    #[test]
    fn clear_site_two_step_confirmation() {
        assert_eq!(
            clear_site_action(None, "www.youtube.com", false),
            ClearSiteAction::Arm
        );
        assert_eq!(
            clear_site_action(Some("www.youtube.com"), "www.youtube.com", false),
            ClearSiteAction::Execute
        );
        // Host berubah sejak arm: arm ulang, tidak eksekusi.
        assert_eq!(
            clear_site_action(Some("www.youtube.com"), "example.com", false),
            ClearSiteAction::Arm
        );
        assert_eq!(
            clear_site_action(Some("www.youtube.com"), "www.youtube.com", true),
            ClearSiteAction::Blocked
        );
        assert_eq!(clear_site_action(None, "", false), ClearSiteAction::Blocked);
    }
}
