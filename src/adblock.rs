//! Adblock inti YukiSurf (milestone 2).
//!
//! Mesinnya `adblock` (adblock-rust dari Brave, MPL-2.0): network
//! blocking + cosmetic filtering dengan sintaks uBlock Origin/EasyList,
//! termasuk aturan pengecualian (`@@`), `$third-party`, `$domain`,
//! dan tipe request. Scriptlet injection BUKAN milestone ini
//! (milestone 3), jadi `injected_script` dari mesin sengaja diabaikan.
//!
//! Filter list TIDAK dibundel di repo/rilis karena lisensinya
//! (GPL-3.0 / CC BY-SA / CC BY): daftar diunduh dari sumber resminya
//! saat pertama jalan ke `%LOCALAPPDATA%\YukiSurf\filters\`, beserta
//! metadata (nama, URL sumber, waktu unduh, jumlah aturan, lisensi).
//! Hasil kompilasi mesin di-cache (`engine.dat`) dengan kunci hash
//! isi daftar, jadi start berikutnya cepat dan cache batal sendiri
//! bila daftar berubah. Bila unduhan gagal, browser tetap jalan
//! tanpa adblock dan kegagalannya tercatat + tampil di Pengaturan.
//!
//! Jujur soal batas: iklan first-party (Spotify/YouTube) adalah
//! perang kucing-tikus; tidak ada jaminan 100%.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use std::time::Duration;

use adblock::cosmetic_filter_cache::ProceduralOrActionFilter;
use adblock::lists::ParseOptions;
use adblock::request::Request;
use adblock::{Engine, FilterSet};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::store;

/// Satu daftar filter bawaan. URL adalah sumber resmi daftarnya;
/// semuanya terverifikasi hidup (HTTP 200) saat milestone 2 dibangun.
pub struct ListDef {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    pub file: &'static str,
    pub license: &'static str,
    pub attribution: &'static str,
}

pub const LISTS: &[ListDef] = &[
    ListDef {
        id: "ubo-filters",
        name: "uBlock filters",
        url: "https://ublockorigin.github.io/uAssets/filters/filters.txt",
        file: "ubo-filters.txt",
        license: "GPL-3.0",
        attribution: "uBlock Origin (uAssets) — github.com/uBlockOrigin/uAssets",
    },
    ListDef {
        id: "ubo-privacy",
        name: "uBlock filters – Privacy",
        url: "https://ublockorigin.github.io/uAssets/filters/privacy.txt",
        file: "ubo-privacy.txt",
        license: "GPL-3.0",
        attribution: "uBlock Origin (uAssets) — github.com/uBlockOrigin/uAssets",
    },
    ListDef {
        id: "ubo-badware",
        name: "uBlock filters – Badware risks",
        url: "https://ublockorigin.github.io/uAssets/filters/badware.txt",
        file: "ubo-badware.txt",
        license: "GPL-3.0",
        attribution: "uBlock Origin (uAssets) — github.com/uBlockOrigin/uAssets",
    },
    ListDef {
        id: "ubo-quick-fixes",
        name: "uBlock filters – Quick fixes",
        url: "https://ublockorigin.github.io/uAssets/filters/quick-fixes.txt",
        file: "ubo-quick-fixes.txt",
        license: "GPL-3.0",
        attribution: "uBlock Origin (uAssets) — github.com/uBlockOrigin/uAssets",
    },
    ListDef {
        id: "easylist",
        name: "EasyList",
        url: "https://easylist.to/easylist/easylist.txt",
        file: "easylist.txt",
        license: "GPL-3.0 / CC BY-SA 3.0",
        attribution: "EasyList authors — easylist.to",
    },
    ListDef {
        id: "easyprivacy",
        name: "EasyPrivacy",
        url: "https://easylist.to/easylist/easyprivacy.txt",
        file: "easyprivacy.txt",
        license: "GPL-3.0 / CC BY-SA 3.0",
        attribution: "EasyList authors — easylist.to",
    },
    ListDef {
        id: "fanboy-annoyance",
        name: "Fanboy's Annoyance (+anti-cookie)",
        url: "https://secure.fanboy.co.nz/fanboy-annoyance.txt",
        file: "fanboy-annoyance.txt",
        license: "CC BY 3.0",
        attribution: "Fanboy / EasyList authors — easylist.to",
    },
    ListDef {
        id: "abpindo",
        name: "ABPindo (Indonesia)",
        url: "https://raw.githubusercontent.com/ABPindo/indonesianadblockrules/master/subscriptions/abpindo.txt",
        file: "abpindo.txt",
        license: "GPL-3.0",
        attribution: "ABPindo — github.com/ABPindo/indonesianadblockrules",
    },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListState {
    /// Belum pernah diunduh / belum diketahui.
    Unknown,
    Downloading,
    /// Aktif di mesin.
    Active,
    /// Gagal unduh dan tidak ada salinan lama.
    Failed(String),
    /// Unduh gagal, salinan lama tetap dipakai.
    Stale(String),
}

#[derive(Clone, Debug)]
pub struct ListStatus {
    pub id: String,
    pub state: ListState,
    pub rule_count: usize,
    pub updated_at: Option<String>,
}

impl ListStatus {
    fn unknown(def: &ListDef) -> ListStatus {
        ListStatus {
            id: def.id.to_string(),
            state: ListState::Unknown,
            rule_count: 0,
            updated_at: None,
        }
    }
}

/// Metadata tersimpan per daftar di `filters/metadata.json`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ListMeta {
    pub id: String,
    pub name: String,
    pub url: String,
    pub license: String,
    pub updated_at: String,
    pub rule_count: usize,
    pub sha256: String,
}

/// Kejadian dari worker filter ke shell.
pub enum FilterEvent {
    Log(String),
    Status(Vec<ListStatus>),
    /// Mesin siap dipasang (atau gagal total: browser jalan tanpa
    /// adblock, sebabnya di pesan + status per daftar).
    Done(Result<(Engine, Vec<ListStatus>), (String, Vec<ListStatus>)>),
}

/// Keadaan adblock bersama antara shell dan handler WebView2.
/// Handler berjalan di thread UI (STA), worker hanya mengompilasi
/// mesin lalu mengirimnya ke shell; Mutex di sini tidak pernah
/// diperebutkan lama.
pub struct AdblockShared {
    engine: Mutex<Option<Engine>>,
    enabled: AtomicBool,
    whitelist: Mutex<HashSet<String>>,
    /// URL dokumen utama per tab, untuk source URL request dan
    /// pemeriksaan whitelist per situs.
    doc_urls: Mutex<HashMap<u64, String>>,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub enum Decision {
    Allow,
    Block,
    /// URL dibersihkan parameter pelacaknya ($removeparam).
    Rewrite(String),
}

/// Hasil kosmetik untuk satu URL dokumen.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Cosmetic {
    pub css: String,
    pub generichide: bool,
    pub exceptions: HashSet<String>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl AdblockShared {
    pub fn new(enabled: bool, whitelist: Vec<String>) -> AdblockShared {
        AdblockShared {
            engine: Mutex::new(None),
            enabled: AtomicBool::new(enabled),
            whitelist: Mutex::new(whitelist.into_iter().collect()),
            doc_urls: Mutex::new(HashMap::new()),
        }
    }

    pub fn set_engine(&self, engine: Engine) {
        *self.engine.lock().unwrap() = Some(engine);
    }

    pub fn has_engine(&self) -> bool {
        self.engine.lock().unwrap().is_some()
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn set_whitelist(&self, hosts: Vec<String>) {
        *self.whitelist.lock().unwrap() = hosts.into_iter().collect();
    }

    /// Adblock berlaku untuk host ini? (global menyala dan host
    /// tidak di-whitelist; subdomain dari host whitelist ikut bebas,
    /// begitu pula host induk dari entri whitelist.)
    pub fn site_enabled(&self, host: &str) -> bool {
        if !self.is_enabled() {
            return false;
        }
        if host.is_empty() {
            return true;
        }
        let whitelist = self.whitelist.lock().unwrap();
        !whitelist.iter().any(|w| host_matches(host, w))
    }

    pub fn set_doc_url(&self, tab_id: u64, url: &str) {
        if !url.is_empty() && url != "about:blank" {
            self.doc_urls
                .lock()
                .unwrap()
                .insert(tab_id, url.to_string());
        }
    }

    pub fn doc_url(&self, tab_id: u64) -> String {
        self.doc_urls
            .lock()
            .unwrap()
            .get(&tab_id)
            .cloned()
            .unwrap_or_default()
    }

    pub fn forget_tab(&self, tab_id: u64) {
        self.doc_urls.lock().unwrap().remove(&tab_id);
    }

    /// Putuskan satu request jaringan. Dokumen utama tidak pernah
    /// diblokir di sini (keputusan milestone 2: navigasi yang
    /// diminta pengguna selalu jalan; aturan $document untuk main
    /// frame tidak ditegakkan, tapi $generichide dsb. tetap bekerja
    /// lewat cosmetic filtering).
    pub fn check(&self, url: &str, source_url: &str, request_type: &str, method: &str) -> Decision {
        if request_type == "document" {
            return Decision::Allow;
        }
        let source_host = host_of(source_url);
        if !self.site_enabled(&source_host) {
            return Decision::Allow;
        }
        let guard = self.engine.lock().unwrap();
        let Some(engine) = guard.as_ref() else {
            return Decision::Allow;
        };
        let Ok(request) = Request::new(url, source_url, request_type, method) else {
            return Decision::Allow;
        };
        let result = engine.check_network_request(&request);
        if result.should_block() {
            Decision::Block
        } else if let Some(rewritten) = result.rewritten_url {
            if rewritten != url {
                Decision::Rewrite(rewritten)
            } else {
                Decision::Allow
            }
        } else {
            Decision::Allow
        }
    }

    /// CSS penyembunyi spesifik situs untuk URL dokumen, atau None
    /// bila adblock mati/di-whitelist/mesin belum siap.
    pub fn cosmetic(&self, url: &str) -> Option<Cosmetic> {
        let host = host_of(url);
        if host.is_empty() || !self.site_enabled(&host) {
            return None;
        }
        let guard = self.engine.lock().unwrap();
        let engine = guard.as_ref()?;
        let resources = engine.url_cosmetic_resources(url);
        let mut css = hide_css(&resources.hide_selectors);
        // Filter prosedural yang bisa dinyatakan sebagai CSS murni
        // ikut dipakai; sisanya (butuh JS) milestone 3.
        for action in &resources.procedural_actions {
            if let Ok(filter) = serde_json::from_str::<ProceduralOrActionFilter>(action) {
                if let Some((selector, style)) = filter.as_css() {
                    css.push_str(&format!("{selector}{{{style}}}\n"));
                }
            }
        }
        Some(Cosmetic {
            css,
            generichide: resources.generichide,
            exceptions: resources.exceptions,
        })
    }

    /// CSS generik untuk class/id yang benar-benar ada di halaman.
    pub fn generic_css(
        &self,
        classes: &[String],
        ids: &[String],
        exceptions: &HashSet<String>,
    ) -> String {
        let guard = self.engine.lock().unwrap();
        let Some(engine) = guard.as_ref() else {
            return String::new();
        };
        let selectors = engine.hidden_class_id_selectors(
            classes.iter().map(|s| s.as_str()),
            ids.iter().map(|s| s.as_str()),
            exceptions,
        );
        hide_css(&selectors.into_iter().collect())
    }
}

/// Host dari URL (tanpa port/userinfo), huruf kecil. Kosong bila
/// bukan URL http(s) yang masuk akal.
pub fn host_of(url: &str) -> String {
    let rest = match url.split_once("://") {
        Some((_, rest)) => rest,
        None => return String::new(),
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit('@').next().unwrap_or("");
    let host = if let Some(stripped) = authority.strip_prefix('[') {
        stripped.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

/// `host` cocok dengan entri whitelist `entry` bila sama, subdomain
/// darinya, atau induknya (pengguna mematikan adblock di
/// www.detik.com, detik.com ikut bebas dan sebaliknya).
pub fn host_matches(host: &str, entry: &str) -> bool {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let entry = entry.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || entry.is_empty() {
        return false;
    }
    host == entry || host.ends_with(&format!(".{entry}")) || entry.ends_with(&format!(".{host}"))
}

/// Gabungkan selector jadi aturan display:none. Dipecah per 50
/// selector supaya satu selector tak valid tidak menggugurkan
/// semuanya (browser membuang satu aturan utuh bila ada selector
/// yang tidak dikenalnya).
pub fn hide_css(selectors: &HashSet<String>) -> String {
    let mut sorted: Vec<&String> = selectors.iter().collect();
    sorted.sort();
    let mut css = String::new();
    for chunk in sorted.chunks(50) {
        let joined = chunk
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(",\n");
        css.push_str(&joined);
        css.push_str("{display:none!important}\n");
    }
    css
}

/// Jumlah aturan nyata dalam teks daftar (bukan komentar/kosong).
pub fn count_rules(text: &str) -> usize {
    text.lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('!') && !l.starts_with('['))
        .count()
}

/// Metadata header daftar (`! Title:`, `! Version:`, dst.).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListHeader {
    pub title: Option<String>,
    pub version: Option<String>,
    pub expires: Option<String>,
    pub license: Option<String>,
    pub homepage: Option<String>,
}

pub fn parse_list_header(text: &str) -> ListHeader {
    let mut header = ListHeader::default();
    for line in text.lines().take(40) {
        let Some(rest) = line.trim().strip_prefix('!') else {
            continue;
        };
        let Some((key, value)) = rest.split_once(':') else {
            continue;
        };
        let value = value.trim().to_string();
        if value.is_empty() {
            continue;
        }
        match key.trim().to_ascii_lowercase().as_str() {
            "title" => header.title = Some(value),
            "version" => header.version = Some(value),
            "expires" => header.expires = Some(value),
            "license" => header.license = Some(value),
            "homepage" => header.homepage = Some(value),
            _ => {}
        }
    }
    header
}

/// Teks daftar yang layak dipakai: tidak kosong, bukan halaman HTML
/// error, dan mengandung cukup aturan.
pub fn looks_like_filter_list(text: &str) -> bool {
    let trimmed = text.trim_start();
    if trimmed.is_empty() || trimmed.starts_with('<') {
        return false;
    }
    // Unduhan terpotong biasanya berakhir di tengah baris.
    if !text.ends_with('\n') {
        return false;
    }
    count_rules(text) >= 10
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn download_text(url: &str) -> Result<String, String> {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .into();
    let mut response = agent
        .get(url)
        .header("User-Agent", "YukiSurf")
        .call()
        .map_err(|e| format!("unduhan gagal: {e}"))?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("server menjawab HTTP {status}"));
    }
    let expected_len = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(32 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("membaca unduhan gagal: {e}"))?;
    if let Some(expected) = expected_len {
        if bytes.len() as u64 != expected {
            return Err(format!(
                "unduhan terpotong: {} dari {expected} byte",
                bytes.len()
            ));
        }
    }
    String::from_utf8(bytes).map_err(|_| "isi daftar bukan teks UTF-8".to_string())
}

/// Siapkan mesin adblock: unduh daftar yang belum ada (atau semua
/// bila `force_update`), pakai cache kompilasi bila kunci cocok,
/// kalau tidak kompilasi ulang. Jalan di worker thread; kemajuan
/// dikirim sebagai FilterEvent supaya UI tidak membeku dan tidak
/// ada kegagalan diam-diam.
pub fn prepare(dir: &Path, force_update: bool, tx: &Sender<FilterEvent>) {
    let filters_dir = dir.join("filters");
    if let Err(e) = std::fs::create_dir_all(&filters_dir) {
        let message = format!(
            "Gagal membuat folder daftar filter {}: {e}",
            filters_dir.display()
        );
        let _ = tx.send(FilterEvent::Log(message.clone()));
        let statuses: Vec<ListStatus> = LISTS.iter().map(ListStatus::unknown).collect();
        let _ = tx.send(FilterEvent::Done(Err((message, statuses))));
        return;
    }

    let mut statuses: Vec<ListStatus> = LISTS.iter().map(ListStatus::unknown).collect();
    let mut metas: Vec<ListMeta> = load_metadata(&filters_dir);
    let mut texts: Vec<(usize, String)> = Vec::new();

    for (index, def) in LISTS.iter().enumerate() {
        let path = filters_dir.join(def.file);
        let existing = std::fs::read_to_string(&path)
            .ok()
            .filter(|t| looks_like_filter_list(t));
        let mut text: Option<String> = None;

        if force_update || existing.is_none() {
            statuses[index].state = ListState::Downloading;
            let _ = tx.send(FilterEvent::Status(statuses.clone()));
            let _ = tx.send(FilterEvent::Log(format!(
                "Mengunduh daftar filter {} dari {}…",
                def.name, def.url
            )));
            match download_text(def.url) {
                Ok(downloaded) if looks_like_filter_list(&downloaded) => {
                    if let Err(e) = store::write_atomic(&path, downloaded.as_bytes()) {
                        let _ = tx.send(FilterEvent::Log(format!(
                            "Daftar {} terunduh tapi gagal disimpan: {e}",
                            def.name
                        )));
                    }
                    let header = parse_list_header(&downloaded);
                    let _ = tx.send(FilterEvent::Log(format!(
                        "Daftar {} terunduh: {} aturan{}.",
                        def.name,
                        count_rules(&downloaded),
                        header
                            .version
                            .map(|v| format!(" (versi {v})"))
                            .unwrap_or_default()
                    )));
                    upsert_meta(&mut metas, def, &downloaded);
                    text = Some(downloaded);
                }
                Ok(_) => {
                    let reason = "isi unduhan tidak tampak seperti daftar filter".to_string();
                    let _ = tx.send(FilterEvent::Log(format!(
                        "Unduhan daftar {} ditolak: {reason}.",
                        def.name
                    )));
                    match existing {
                        Some(old) => {
                            statuses[index].state = ListState::Stale(reason);
                            text = Some(old);
                        }
                        None => statuses[index].state = ListState::Failed(reason),
                    }
                }
                Err(e) => {
                    let _ = tx.send(FilterEvent::Log(format!(
                        "Gagal mengunduh daftar {}: {e}",
                        def.name
                    )));
                    match existing {
                        Some(old) => {
                            statuses[index].state = ListState::Stale(e);
                            text = Some(old);
                        }
                        None => statuses[index].state = ListState::Failed(e),
                    }
                }
            }
        } else {
            text = existing;
        }

        if let Some(text) = text {
            statuses[index].rule_count = count_rules(&text);
            statuses[index].updated_at = metas
                .iter()
                .find(|m| m.id == def.id)
                .map(|m| m.updated_at.clone())
                .filter(|s| !s.is_empty());
            if matches!(
                statuses[index].state,
                ListState::Unknown | ListState::Downloading
            ) {
                statuses[index].state = ListState::Active;
            }
            texts.push((index, text));
        }
        let _ = tx.send(FilterEvent::Status(statuses.clone()));
    }

    if let Err(e) = save_metadata(&filters_dir, &metas) {
        let _ = tx.send(FilterEvent::Log(format!(
            "Gagal menyimpan metadata daftar filter: {e}"
        )));
    }

    if texts.is_empty() {
        let message = "Tidak ada daftar filter yang berhasil dimuat; \
                       YukiSurf berjalan tanpa adblock. Periksa koneksi lalu \
                       tekan \"Perbarui daftar filter\" di Pengaturan."
            .to_string();
        let _ = tx.send(FilterEvent::Log(message.clone()));
        let _ = tx.send(FilterEvent::Done(Err((message, statuses))));
        return;
    }

    // Kunci cache: hash gabungan id + isi tiap daftar yang dipakai.
    let mut hasher = Sha256::new();
    for (index, text) in &texts {
        hasher.update(LISTS[*index].id.as_bytes());
        hasher.update([0u8]);
        hasher.update(text.as_bytes());
        hasher.update([0u8]);
    }
    let cache_key = format!(
        "adblock-0.14:{}",
        hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    let cache_path = filters_dir.join("engine.dat");
    let key_path = filters_dir.join("engine.key");
    let cached_key = std::fs::read_to_string(&key_path).unwrap_or_default();

    if cached_key.trim() == cache_key {
        if let Ok(bytes) = std::fs::read(&cache_path) {
            let mut engine = Engine::default();
            match engine.deserialize(&bytes) {
                Ok(()) => {
                    let total: usize = statuses.iter().map(|s| s.rule_count).sum();
                    let _ = tx.send(FilterEvent::Log(format!(
                        "Adblock aktif dari cache: {} daftar, {total} aturan.",
                        texts.len()
                    )));
                    let _ = tx.send(FilterEvent::Done(Ok((engine, statuses))));
                    return;
                }
                Err(e) => {
                    let _ = tx.send(FilterEvent::Log(format!(
                        "Cache mesin adblock tidak terbaca ({e}); mengompilasi ulang."
                    )));
                }
            }
        }
    }

    let _ = tx.send(FilterEvent::Log(format!(
        "Mengompilasi {} daftar filter…",
        texts.len()
    )));
    let mut filter_set = FilterSet::new(false);
    for (_, text) in &texts {
        filter_set.add_filter_list(text.clone(), ParseOptions::default());
    }
    let engine = Engine::new_with_filter_set(filter_set);
    if let Err(e) = store::write_atomic(&cache_path, &engine.serialize())
        .and_then(|()| store::write_atomic(&key_path, cache_key.as_bytes()))
    {
        let _ = tx.send(FilterEvent::Log(format!(
            "Gagal menyimpan cache mesin adblock: {e}"
        )));
    }
    let total: usize = statuses.iter().map(|s| s.rule_count).sum();
    let _ = tx.send(FilterEvent::Log(format!(
        "Adblock aktif: {} daftar, {total} aturan.",
        texts.len()
    )));
    let _ = tx.send(FilterEvent::Done(Ok((engine, statuses))));
}

fn load_metadata(filters_dir: &Path) -> Vec<ListMeta> {
    std::fs::read_to_string(filters_dir.join("metadata.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_metadata(filters_dir: &Path, metas: &[ListMeta]) -> Result<(), String> {
    let text = serde_json::to_string_pretty(metas).map_err(|e| e.to_string())?;
    store::write_atomic(&filters_dir.join("metadata.json"), text.as_bytes())
}

fn upsert_meta(metas: &mut Vec<ListMeta>, def: &ListDef, text: &str) {
    let meta = ListMeta {
        id: def.id.to_string(),
        name: def.name.to_string(),
        url: def.url.to_string(),
        license: def.license.to_string(),
        updated_at: store::timestamp(),
        rule_count: count_rules(text),
        sha256: sha256_hex(text.as_bytes()),
    };
    if let Some(existing) = metas.iter_mut().find(|m| m.id == def.id) {
        *existing = meta;
    } else {
        metas.push(meta);
    }
}

/// Bangun mesin langsung dari teks aturan (untuk tes fixture).
#[cfg(test)]
pub fn engine_from_rules(rules: &str) -> Engine {
    let mut filter_set = FilterSet::new(false);
    filter_set.add_filter_list(rules.to_string(), ParseOptions::default());
    Engine::new_with_filter_set(filter_set)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared_with(rules: &str) -> AdblockShared {
        let shared = AdblockShared::new(true, Vec::new());
        shared.set_engine(engine_from_rules(rules));
        shared
    }

    #[test]
    fn network_block_and_exception() {
        let shared = shared_with(
            "||ads.example.com^\n@@||ads.example.com/allowed.js\n||tracker.example.net^$third-party\n",
        );
        assert!(matches!(
            shared.check(
                "https://ads.example.com/banner.js",
                "https://detik.com/",
                "script",
                "get"
            ),
            Decision::Block
        ));
        // Aturan pengecualian @@ menang.
        assert!(matches!(
            shared.check(
                "https://ads.example.com/allowed.js",
                "https://detik.com/",
                "script",
                "get"
            ),
            Decision::Allow
        ));
        // $third-party: pihak ketiga diblokir, pihak pertama lolos.
        assert!(matches!(
            shared.check(
                "https://tracker.example.net/pixel.gif",
                "https://detik.com/",
                "image",
                "get"
            ),
            Decision::Block
        ));
        assert!(matches!(
            shared.check(
                "https://tracker.example.net/pixel.gif",
                "https://tracker.example.net/",
                "image",
                "get"
            ),
            Decision::Allow
        ));
        // Dokumen utama tidak pernah diblokir.
        assert!(matches!(
            shared.check(
                "https://ads.example.com/",
                "https://detik.com/",
                "document",
                "get"
            ),
            Decision::Allow
        ));
    }

    #[test]
    fn domain_and_type_options() {
        let shared = shared_with("||cdn.example.com/ad.js$script,domain=detik.com\n");
        assert!(matches!(
            shared.check(
                "https://cdn.example.com/ad.js",
                "https://www.detik.com/",
                "script",
                "get"
            ),
            Decision::Block
        ));
        // Domain lain: tidak berlaku.
        assert!(matches!(
            shared.check(
                "https://cdn.example.com/ad.js",
                "https://kompas.com/",
                "script",
                "get"
            ),
            Decision::Allow
        ));
        // Tipe lain: tidak berlaku.
        assert!(matches!(
            shared.check(
                "https://cdn.example.com/ad.js",
                "https://www.detik.com/",
                "image",
                "get"
            ),
            Decision::Allow
        ));
    }

    #[test]
    fn cosmetic_selectors_site_and_generic() {
        let shared = shared_with(
            "detik.com##.iklan-banner\n##.ad-slot\n##div#promo\n@@||detik.com^$generichide\n",
        );
        let cosmetic = shared.cosmetic("https://www.detik.com/berita").unwrap();
        assert!(cosmetic.css.contains(".iklan-banner"));
        assert!(cosmetic.css.contains("display:none!important"));
        assert!(cosmetic.generichide);

        let shared2 = shared_with("##.ad-slot\n###promo\n");
        let generic = shared2.generic_css(
            &["ad-slot".to_string(), "konten".to_string()],
            &["promo".to_string()],
            &HashSet::new(),
        );
        assert!(generic.contains(".ad-slot"));
        assert!(generic.contains("#promo"));
        assert!(!generic.contains("konten"));
    }

    #[test]
    fn whitelist_host_matching() {
        assert!(host_matches("www.detik.com", "detik.com"));
        assert!(host_matches("detik.com", "www.detik.com"));
        assert!(host_matches("detik.com", "detik.com"));
        assert!(!host_matches("detik.com.evil.example", "detik.com"));
        assert!(!host_matches("kompas.com", "detik.com"));

        let shared = AdblockShared::new(true, vec!["detik.com".to_string()]);
        shared.set_engine(engine_from_rules("||ads.example.com^\n"));
        assert!(matches!(
            shared.check(
                "https://ads.example.com/x.js",
                "https://www.detik.com/",
                "script",
                "get"
            ),
            Decision::Allow
        ));
        assert!(matches!(
            shared.check(
                "https://ads.example.com/x.js",
                "https://kompas.com/",
                "script",
                "get"
            ),
            Decision::Block
        ));
        // Global mati: semua lolos.
        shared.set_enabled(false);
        assert!(matches!(
            shared.check(
                "https://ads.example.com/x.js",
                "https://kompas.com/",
                "script",
                "get"
            ),
            Decision::Allow
        ));
    }

    #[test]
    fn host_parsing() {
        assert_eq!(host_of("https://www.Detik.com:443/a?b=c"), "www.detik.com");
        assert_eq!(
            host_of("https://user@open.spotify.com/track"),
            "open.spotify.com"
        );
        assert_eq!(host_of("about:blank"), "");
        assert_eq!(host_of(""), "");
    }

    #[test]
    fn header_and_rule_count_parsing() {
        let text = "[Adblock Plus 2.0]\n! Title: ABPindo\n! Version: 202612251254\n\
                    ! Expires: 4 days\n! License: GPL-3.0\n! Homepage: https://example.com\n\
                    \n||ads.example.com^\n##.banner\n";
        let header = parse_list_header(text);
        assert_eq!(header.title.as_deref(), Some("ABPindo"));
        assert_eq!(header.version.as_deref(), Some("202612251254"));
        assert_eq!(header.expires.as_deref(), Some("4 days"));
        assert_eq!(header.license.as_deref(), Some("GPL-3.0"));
        assert_eq!(count_rules(text), 2);
        assert!(!looks_like_filter_list("<html>error</html>"));
        assert!(!looks_like_filter_list(""));
    }

    #[test]
    fn metadata_roundtrip() {
        let dir =
            std::env::temp_dir().join(format!("yukisurf-filters-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut metas = Vec::new();
        upsert_meta(&mut metas, &LISTS[0], "||ads.example.com^\n##.x\n");
        save_metadata(&dir, &metas).unwrap();
        let loaded = load_metadata(&dir);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, LISTS[0].id);
        assert_eq!(loaded[0].rule_count, 2);
        assert_eq!(loaded[0].url, LISTS[0].url);
        assert!(!loaded[0].sha256.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
