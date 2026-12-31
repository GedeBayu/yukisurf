//! Penyimpanan lokal YukiSurf: config.json, session.json, log, profil.
//!
//! Aturan: tulis atomik (tmp + rename), pengaturan/sesi tidak pernah
//! direset diam-diam. Berkas rusak dicadangkan ke `*.corrupt.bak`
//! (atau `*.corrupt-2.bak` dst.) dan kejadian itu dicatat ke log.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::address::SearchEngine;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub search_engine: SearchEngine,
    /// Panel log terbuka/tertutup (diingat antar sesi).
    pub log_open: bool,
    /// Pulihkan tab dari sesi sebelumnya saat dibuka.
    pub restore_session: bool,
    /// Periksa pembaruan otomatis saat aplikasi dibuka (milestone
    /// 1.1; config lama tanpa field ini terbaca sebagai menyala).
    pub auto_update_check: bool,
    /// Adblock global (milestone 2; config lama terbaca menyala).
    pub adblock_enabled: bool,
    /// Host yang adblock-nya dimatikan pengguna (whitelist).
    pub adblock_whitelist: Vec<String>,
    /// Blokir popup iklan/popunder (6.1): popup about:blank/
    /// data:/javascript:, popup tanpa klik pengguna, popup
    /// yang cocok aturan $popup, dan tab asal-popup yang
    /// berpindah sendiri ke domain ketiga. Bawaan menyala
    /// termasuk config lama; situs whitelist bebas.
    pub block_ad_popups: bool,
    /// Panel log request diblokir terbuka/tertutup (diingat).
    pub blocked_log_open: bool,
    /// Aturan kustom pengguna (milestone 3.1), persisten.
    pub custom_rules: Vec<CustomRule>,
    /// Aturan element picker "host##selector" (milestone 3.1).
    pub picker_rules: Vec<String>,
    /// ID daftar filter yang dimatikan pengguna. Bawaan: daftar
    /// agresif/berisiko (AdGuard) mati sampai dinyalakan sendiri.
    pub disabled_lists: Vec<String>,
    /// Perbarui daftar filter + scriptlet otomatis bila >24 jam.
    pub filter_auto_update: bool,
    /// Unix detik pembaruan daftar terakhir yang berhasil (0=belum).
    pub filter_last_update_unix: i64,
    /// Label waktu pembaruan daftar terakhir untuk tampilan.
    pub filter_last_update_label: String,
    /// Keputusan izin situs "selalu" per host (milestone 3.1).
    pub site_permissions: Vec<SitePermission>,
    /// Tracking prevention ketat WebView2 (milestone 3.1).
    pub tracking_prevention_strict: bool,
    /// Jangan kirim cookie pihak ketiga (bawaan mati: berisiko
    /// merusak login embed; pengguna menyalakan sendiri).
    pub block_third_party_cookies: bool,
    /// Buang parameter pelacak URL (utm_*, fbclid, gclid, ...).
    pub strip_tracking_params: bool,
    /// Mode Beku otomatis (milestone 4; config lama terbaca
    /// menyala dengan pemicu bawaan Valorant/AutoCAD/Revit).
    pub freeze_enabled: bool,
    /// Nama exe aplikasi pemicu Mode Beku, bisa diedit pengguna.
    /// Daftar kosong yang disimpan pengguna dihormati (tidak
    /// diisi ulang bawaan).
    pub freeze_triggers: Vec<String>,
    /// Masa tenggang detik setelah audio berhenti sebelum tab
    /// boleh dibekukan (jeda antar lagu).
    pub freeze_grace_secs: u64,
    /// Tab tidur: menit tab latar tidak disentuh sebelum
    /// dibekukan; 0 = tab tidur mati.
    pub tab_sleep_minutes: u64,
    /// Toolbar atas sembunyi otomatis saat browsing, muncul
    /// saat hover tepi atas (milestone 4.1, permintaan pemilik:
    /// tampilan lebih bersih di website). Bawaan menyala,
    /// termasuk config lama tanpa field ini; mudah dimatikan
    /// di Pengaturan > Umum / tombol toolbar, Ctrl+Shift+H
    /// mengunci tampil.
    pub toolbar_auto_hide: bool,
    /// Jangan simpan history (milestone 5): kunjungan tidak
    /// dicatat dan saran alamat dari history tidak muncul;
    /// bookmark tetap bekerja. Bawaan mati (history disimpan).
    pub no_history: bool,
    /// Zoom tersimpan per host dalam persen (milestone 5).
    /// Tab privat tidak pernah menulis ke sini.
    pub zoom_by_host: Vec<ZoomEntry>,
    /// Tanya sebelum mengunduh, dialog gaya IDM (5.2).
    /// Bawaan menyala termasuk config lama (permintaan
    /// pemilik); pilihan mati persisten dihormati.
    pub download_ask_before: bool,
    /// Pisah folder unduhan per kategori jenis berkas (5.2).
    /// Bawaan menyala; mati = semua langsung ke Downloads.
    pub download_split_folders: bool,
    /// Kategori unduhan + ekstensi + subfolder (5.2), bawaan
    /// persis IDM pemilik, bisa diedit/ditambah/direset.
    /// Config lama tanpa field ini terbaca bawaan IDM.
    pub download_categories: Vec<crate::daily::DownloadCategory>,
    /// Auto-scroll YouTube Shorts (v0.1.1): Short selesai
    /// otomatis pindah ke berikutnya. Bawaan MATI termasuk
    /// config lama; pengguna menyalakan sendiri lewat
    /// Pengaturan > Umum atau tombol Shorts di toolbar.
    pub auto_scroll_shorts: bool,
}

/// Zoom persisten satu host (persen, 100 = normal).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ZoomEntry {
    pub host: String,
    pub percent: u32,
}

impl Default for ZoomEntry {
    fn default() -> Self {
        ZoomEntry {
            host: String::new(),
            percent: 100,
        }
    }
}

/// Satu aturan kustom pengguna dengan keadaan aktif/nonaktif.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomRule {
    pub rule: String,
    pub enabled: bool,
}

impl Default for CustomRule {
    fn default() -> Self {
        CustomRule {
            rule: String::new(),
            enabled: true,
        }
    }
}

/// Keputusan izin "selalu" untuk satu host + jenis izin WebView2.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SitePermission {
    pub host: String,
    /// Kode COREWEBVIEW2_PERMISSION_KIND.
    pub kind: i32,
    pub allow: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            search_engine: SearchEngine::DuckDuckGo,
            log_open: false,
            restore_session: true,
            auto_update_check: true,
            adblock_enabled: true,
            adblock_whitelist: Vec::new(),
            block_ad_popups: true,
            blocked_log_open: false,
            custom_rules: Vec::new(),
            picker_rules: Vec::new(),
            // AdGuard Base/Tracking tumpang tindih EasyList/
            // EasyPrivacy dan lebih agresif: mati secara bawaan.
            disabled_lists: vec!["adguard-base".to_string(), "adguard-tracking".to_string()],
            filter_auto_update: true,
            filter_last_update_unix: 0,
            filter_last_update_label: String::new(),
            site_permissions: Vec::new(),
            tracking_prevention_strict: true,
            block_third_party_cookies: false,
            strip_tracking_params: true,
            freeze_enabled: true,
            freeze_triggers: crate::freeze::DEFAULT_TRIGGERS
                .iter()
                .map(|s| s.to_string())
                .collect(),
            freeze_grace_secs: 60,
            tab_sleep_minutes: 15,
            toolbar_auto_hide: true,
            no_history: false,
            zoom_by_host: Vec::new(),
            download_ask_before: true,
            download_split_folders: true,
            download_categories: crate::daily::default_download_categories(),
            auto_scroll_shorts: false,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionTab {
    pub url: String,
    pub title: String,
    /// Tanda "jangan bekukan" Mode Beku per tab (milestone 4;
    /// sesi lama tanpa field ini terbaca tidak ditandai).
    pub no_freeze: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub tabs: Vec<SessionTab>,
    pub active: usize,
}

/// Folder data pengguna: %LOCALAPPDATA%\YukiSurf di Windows,
/// ~/.local/share/YukiSurf di Linux (untuk pengembangan/tes).
pub fn data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            if !local.trim().is_empty() {
                return PathBuf::from(local).join("YukiSurf");
            }
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home).join(".local/share/YukiSurf");
            }
        }
    }
    // Cadangan terakhir: di samping exe, lalu folder temp.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join("YukiSurf-data");
        }
    }
    std::env::temp_dir().join("YukiSurf")
}

/// Folder Downloads pengguna: %USERPROFILE%\Downloads di
/// Windows, ~/Downloads di Linux. Cadangan folder temp bila
/// profil tidak diketahui (dinyatakan di log pemanggil).
pub fn user_downloads_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            if !profile.trim().is_empty() {
                return PathBuf::from(profile).join("Downloads");
            }
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home).join("Downloads");
            }
        }
    }
    std::env::temp_dir()
}

pub struct Store {
    pub dir: PathBuf,
    log_file: Option<fs::File>,
}

impl Store {
    pub fn open() -> (Store, Vec<String>) {
        let dir = data_dir();
        let mut notes = Vec::new();
        if let Err(e) = fs::create_dir_all(dir.join("profile")) {
            notes.push(format!("Gagal membuat folder data {}: {e}", dir.display()));
        }
        let log_file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("yukisurf.log"))
            .map_err(|e| notes.push(format!("Gagal membuka berkas log: {e}")))
            .ok();
        (Store { dir, log_file }, notes)
    }

    pub fn profile_dir(&self) -> PathBuf {
        self.dir.join("profile")
    }

    pub fn append_log(&mut self, line: &str) {
        if let Some(file) = self.log_file.as_mut() {
            let _ = writeln!(file, "{line}");
            let _ = file.flush();
        }
    }

    pub fn load_config(&self) -> (Config, Vec<String>) {
        load_json(&self.dir.join("config.json"))
    }

    pub fn save_config(&self, config: &Config) -> Result<(), String> {
        save_json(&self.dir.join("config.json"), config)
    }

    pub fn load_session(&self) -> (Session, Vec<String>) {
        load_json(&self.dir.join("session.json"))
    }

    pub fn save_session(&self, session: &Session) -> Result<(), String> {
        save_json(&self.dir.join("session.json"), session)
    }

    /// Bookmark persisten (milestone 5): bookmarks.json, atomik,
    /// berkas rusak dicadangkan + dicatat seperti config/sesi.
    pub fn load_bookmarks(&self) -> (Vec<crate::daily::Bookmark>, Vec<String>) {
        load_json(&self.dir.join("bookmarks.json"))
    }

    pub fn save_bookmarks(&self, bookmarks: &[crate::daily::Bookmark]) -> Result<(), String> {
        save_json(&self.dir.join("bookmarks.json"), &bookmarks)
    }

    /// History persisten (milestone 5): history.json. Tab privat
    /// dan toggle "jangan simpan history" tidak pernah menulis
    /// kunjungan ke sini (keputusan di daily.rs).
    pub fn load_history(&self) -> (Vec<crate::daily::HistoryEntry>, Vec<String>) {
        load_json(&self.dir.join("history.json"))
    }

    pub fn save_history(&self, history: &[crate::daily::HistoryEntry]) -> Result<(), String> {
        save_json(&self.dir.join("history.json"), &history)
    }

    /// Riwayat unduhan persisten (milestone 5): downloads.json.
    /// Pemanggil menyaring unduhan privat keluar sebelum simpan
    /// (daily::downloads_to_persist).
    pub fn load_downloads(&self) -> (Vec<crate::daily::DownloadRecord>, Vec<String>) {
        load_json(&self.dir.join("downloads.json"))
    }

    pub fn save_downloads(&self, downloads: &[crate::daily::DownloadRecord]) -> Result<(), String> {
        save_json(&self.dir.join("downloads.json"), &downloads)
    }
}

fn load_json<T>(path: &Path) -> (T, Vec<String>)
where
    T: Default + for<'de> Deserialize<'de>,
{
    let mut notes = Vec::new();
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (T::default(), notes),
        Err(e) => {
            notes.push(format!("Gagal membaca {}: {e}", path.display()));
            return (T::default(), notes);
        }
    };
    match serde_json::from_str::<T>(&text) {
        Ok(value) => (value, notes),
        Err(e) => {
            // Jangan reset diam-diam: cadangkan berkas rusak dulu.
            let backup = backup_path(path);
            match fs::rename(path, &backup) {
                Ok(()) => notes.push(format!(
                    "Berkas {} rusak ({e}); dicadangkan ke {} dan nilai bawaan dipakai.",
                    path.display(),
                    backup.display()
                )),
                Err(rename_err) => notes.push(format!(
                    "Berkas {} rusak ({e}) dan gagal dicadangkan ({rename_err}); nilai bawaan dipakai.",
                    path.display()
                )),
            }
            (T::default(), notes)
        }
    }
}

fn backup_path(path: &Path) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "data".to_string());
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let first = dir.join(format!("{stem}.corrupt.bak"));
    if !first.exists() {
        return first;
    }
    for n in 2..100 {
        let candidate = dir.join(format!("{stem}.corrupt-{n}.bak"));
        if !candidate.exists() {
            return candidate;
        }
    }
    first
}

fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    write_atomic(path, text.as_bytes())
}

/// Tulis atomik: tulis ke berkas sementara di folder yang sama,
/// fsync, lalu rename menimpa tujuan.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir).map_err(|e| format!("gagal membuat {}: {e}", dir.display()))?;
    let tmp = dir.join(format!(
        ".{}.tmp",
        path.file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "data".to_string())
    ));
    {
        let mut file =
            fs::File::create(&tmp).map_err(|e| format!("gagal menulis {}: {e}", tmp.display()))?;
        file.write_all(bytes)
            .map_err(|e| format!("gagal menulis {}: {e}", tmp.display()))?;
        file.sync_all()
            .map_err(|e| format!("gagal fsync {}: {e}", tmp.display()))?;
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("gagal mengganti {}: {e}", path.display())
    })
}

/// Stempel waktu lokal "YYYY-MM-DD HH:MM:SS" untuk log.
/// Windows memakai GetLocalTime; platform lain UTC dari SystemTime.
pub fn timestamp() -> String {
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::GetLocalTime;
        let t = unsafe { GetLocalTime() };
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
        )
    }
    #[cfg(not(windows))]
    {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let (y, mo, d, h, mi, s) = unix_to_civil(secs);
        format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}")
    }
}

#[cfg(not(windows))]
fn unix_to_civil(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let (h, mi, s) = (
        (tod / 3600) as u32,
        ((tod % 3600) / 60) as u32,
        (tod % 60) as u32,
    );
    // Algoritma civil-from-days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = if mo <= 2 { y + 1 } else { y };
    (y, mo, d, h, mi, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("yukisurf-test-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn config_roundtrip() {
        let dir = temp_dir("config");
        let path = dir.join("config.json");
        let config = Config {
            search_engine: SearchEngine::Google,
            log_open: true,
            restore_session: false,
            auto_update_check: false,
            adblock_enabled: false,
            adblock_whitelist: vec!["detik.com".to_string()],
            blocked_log_open: true,
            ..Config::default()
        };
        save_json(&path, &config).unwrap();
        let (loaded, notes): (Config, _) = load_json(&path);
        assert!(notes.is_empty());
        assert_eq!(loaded.search_engine, SearchEngine::Google);
        assert!(loaded.log_open);
        assert!(!loaded.restore_session);
        assert!(!loaded.auto_update_check);
        assert!(!loaded.adblock_enabled);
        assert_eq!(loaded.adblock_whitelist, vec!["detik.com".to_string()]);
        assert!(loaded.blocked_log_open);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_missing_fields_use_defaults() {
        // Berkas lama tanpa field baru tidak boleh mereset field lain.
        let dir = temp_dir("config-old");
        let path = dir.join("config.json");
        fs::write(&path, r#"{"search_engine":"bing"}"#).unwrap();
        let (loaded, notes): (Config, _) = load_json(&path);
        assert!(notes.is_empty());
        assert_eq!(loaded.search_engine, SearchEngine::Bing);
        assert!(loaded.restore_session);
        // Config milestone 1 tanpa field updater: cek otomatis menyala.
        assert!(loaded.auto_update_check);
        // Config sebelum milestone 2: adblock menyala, whitelist kosong.
        assert!(loaded.adblock_enabled);
        assert!(loaded.adblock_whitelist.is_empty());
        // Config sebelum 6.1: pemblokir popup menyala.
        assert!(loaded.block_ad_popups);
        assert!(!loaded.blocked_log_open);
        // Config sebelum milestone 4: Mode Beku menyala dengan
        // pemicu bawaan, tenggang 60 detik, tab tidur 15 menit.
        assert!(loaded.freeze_enabled);
        assert_eq!(loaded.freeze_triggers.len(), 3);
        assert!(loaded
            .freeze_triggers
            .iter()
            .any(|t| t == "VALORANT-Win64-Shipping.exe"));
        assert_eq!(loaded.freeze_grace_secs, 60);
        assert_eq!(loaded.tab_sleep_minutes, 15);
        // Config sebelum milestone 4.1: toolbar sembunyi
        // otomatis menyala sesuai permintaan pemilik.
        assert!(loaded.toolbar_auto_hide);
        // Config sebelum milestone 5: history disimpan, zoom
        // per-host kosong.
        assert!(!loaded.no_history);
        assert!(loaded.zoom_by_host.is_empty());
        // Config sebelum 5.2: dialog unduhan + pisah folder
        // menyala, kategori bawaan IDM (6 kategori).
        assert!(loaded.download_ask_before);
        assert!(loaded.download_split_folders);
        assert_eq!(loaded.download_categories.len(), 6);
        assert_eq!(loaded.download_categories[0].name, "Compressed");
        // Auto-scroll Shorts (v0.1.1): config lama terbaca mati.
        assert!(!loaded.auto_scroll_shorts);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn freeze_config_roundtrip_empty_triggers_preserved() {
        // Daftar pemicu kosong pilihan pengguna tidak boleh
        // diisi ulang bawaan saat dimuat lagi.
        let dir = temp_dir("config-freeze");
        let path = dir.join("config.json");
        let config = Config {
            freeze_enabled: false,
            freeze_triggers: Vec::new(),
            freeze_grace_secs: 0,
            tab_sleep_minutes: 0,
            toolbar_auto_hide: false,
            ..Config::default()
        };
        save_json(&path, &config).unwrap();
        let (loaded, notes): (Config, _) = load_json(&path);
        assert!(notes.is_empty());
        assert!(!loaded.freeze_enabled);
        assert!(loaded.freeze_triggers.is_empty());
        assert_eq!(loaded.freeze_grace_secs, 0);
        assert_eq!(loaded.tab_sleep_minutes, 0);
        // Pilihan mematikan toolbar otomatis dihormati.
        assert!(!loaded.toolbar_auto_hide);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_roundtrip() {
        let dir = temp_dir("session");
        let path = dir.join("session.json");
        let session = Session {
            tabs: vec![
                SessionTab {
                    url: "https://youtube.com".into(),
                    title: "YouTube".into(),
                    no_freeze: true,
                },
                SessionTab {
                    url: String::new(),
                    title: "Tab baru".into(),
                    no_freeze: false,
                },
            ],
            active: 1,
        };
        save_json(&path, &session).unwrap();
        let (loaded, notes): (Session, _) = load_json(&path);
        assert!(notes.is_empty());
        assert_eq!(loaded.tabs.len(), 2);
        assert_eq!(loaded.tabs[0].url, "https://youtube.com");
        assert!(loaded.tabs[0].no_freeze);
        assert!(!loaded.tabs[1].no_freeze);
        assert_eq!(loaded.active, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_file_is_backed_up_not_silently_reset() {
        let dir = temp_dir("corrupt");
        let path = dir.join("config.json");
        fs::write(&path, "{ini bukan json").unwrap();
        let (loaded, notes): (Config, _) = load_json(&path);
        assert_eq!(loaded.search_engine, SearchEngine::DuckDuckGo);
        assert_eq!(notes.len(), 1);
        assert!(dir.join("config.corrupt.bak").exists());
        assert!(!path.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_replaces_existing() {
        let dir = temp_dir("atomic");
        let path = dir.join("data.json");
        write_atomic(&path, b"satu").unwrap();
        write_atomic(&path, b"dua").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "dua");
        let _ = fs::remove_dir_all(&dir);
    }
}
