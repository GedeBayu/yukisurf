//! Adblock YukiSurf (milestone 2 inti + milestone 3 scriptlet).
//!
//! Mesinnya `adblock` (adblock-rust dari Brave, MPL-2.0): network
//! blocking + cosmetic filtering + scriptlet injection dengan
//! sintaks uBlock Origin/EasyList, termasuk aturan pengecualian
//! (`@@`), `$third-party`, `$domain`, tipe request, dan aturan
//! `##+js(...)`. Scriptlet adalah senjata untuk iklan first-party
//! (mis. YouTube): disuntik sejak dokumen dibuat sebelum pemutar
//! membaca responsnya. Sumber daya scriptlet (uBlock Origin
//! GPL-3.0 + Brave MPL-2.0) diunduh dari sumber resminya, lihat
//! `src/scriptlets.rs`; scriptlet tepercaya (`requiresTrust`) hanya
//! boleh disuntik aturan dari daftar uBlock Origin (izin parsing).
//!
//! Filter list TIDAK dibundel di repo/rilis karena lisensinya
//! (GPL-3.0 / CC BY-SA / CC BY): daftar diunduh dari sumber resminya
//! saat pertama jalan ke `%LOCALAPPDATA%\YukiSurf\filters\`, beserta
//! metadata (nama, URL sumber, waktu unduh, jumlah aturan, lisensi).
//! Hasil kompilasi mesin di-cache (`engine.dat`) dengan kunci hash
//! isi daftar + sumber daya scriptlet, jadi start berikutnya cepat
//! dan cache batal sendiri bila salah satunya berubah. Bila unduhan
//! gagal, browser tetap jalan (tanpa adblock, atau tanpa scriptlet
//! saja) dan kegagalannya tercatat + tampil di Pengaturan.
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
use adblock::lists::{parse_filter, ParseOptions};
use adblock::request::Request;
use adblock::resources::{PermissionMask, Resource};
use adblock::{Engine, FilterSet};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::scriptlets;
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
    /// Menyala secara bawaan? Daftar agresif/berisiko merusak
    /// situs (AdGuard) mati sampai pengguna menyalakannya.
    pub default_enabled: bool,
}

pub const LISTS: &[ListDef] = &[
    ListDef {
        id: "ubo-filters",
        name: "uBlock filters",
        url: "https://ublockorigin.github.io/uAssets/filters/filters.txt",
        file: "ubo-filters.txt",
        license: "GPL-3.0",
        attribution: "uBlock Origin (uAssets) — github.com/uBlockOrigin/uAssets",
        default_enabled: true,
    },
    ListDef {
        id: "ubo-privacy",
        name: "uBlock filters – Privacy",
        url: "https://ublockorigin.github.io/uAssets/filters/privacy.txt",
        file: "ubo-privacy.txt",
        license: "GPL-3.0",
        attribution: "uBlock Origin (uAssets) — github.com/uBlockOrigin/uAssets",
        default_enabled: true,
    },
    ListDef {
        id: "ubo-badware",
        name: "uBlock filters – Badware risks",
        url: "https://ublockorigin.github.io/uAssets/filters/badware.txt",
        file: "ubo-badware.txt",
        license: "GPL-3.0",
        attribution: "uBlock Origin (uAssets) — github.com/uBlockOrigin/uAssets",
        default_enabled: true,
    },
    ListDef {
        id: "ubo-quick-fixes",
        name: "uBlock filters – Quick fixes",
        url: "https://ublockorigin.github.io/uAssets/filters/quick-fixes.txt",
        file: "ubo-quick-fixes.txt",
        license: "GPL-3.0",
        attribution: "uBlock Origin (uAssets) — github.com/uBlockOrigin/uAssets",
        default_enabled: true,
    },
    ListDef {
        id: "easylist",
        name: "EasyList",
        url: "https://easylist.to/easylist/easylist.txt",
        file: "easylist.txt",
        license: "GPL-3.0 / CC BY-SA 3.0",
        attribution: "EasyList authors — easylist.to",
        default_enabled: true,
    },
    ListDef {
        id: "easyprivacy",
        name: "EasyPrivacy",
        url: "https://easylist.to/easylist/easyprivacy.txt",
        file: "easyprivacy.txt",
        license: "GPL-3.0 / CC BY-SA 3.0",
        attribution: "EasyList authors — easylist.to",
        default_enabled: true,
    },
    ListDef {
        id: "fanboy-annoyance",
        name: "Fanboy's Annoyance (+anti-cookie)",
        url: "https://secure.fanboy.co.nz/fanboy-annoyance.txt",
        file: "fanboy-annoyance.txt",
        license: "CC BY 3.0",
        attribution: "Fanboy / EasyList authors — easylist.to",
        default_enabled: true,
    },
    ListDef {
        id: "abpindo",
        name: "ABPindo (Indonesia)",
        url: "https://raw.githubusercontent.com/ABPindo/indonesianadblockrules/master/subscriptions/abpindo.txt",
        file: "abpindo.txt",
        license: "GPL-3.0",
        attribution: "ABPindo — github.com/ABPindo/indonesianadblockrules",
        default_enabled: true,
    },
    // --- Milestone 3.1: daftar tambahan (URL terverifikasi HTTP
    // 200 + header judul diperiksa 2026-12-26) ---
    ListDef {
        id: "ubo-annoyances",
        name: "uBlock filters – Annoyances",
        url: "https://ublockorigin.github.io/uAssets/filters/annoyances-others.txt",
        file: "ubo-annoyances.txt",
        license: "GPL-3.0",
        attribution: "uBlock Origin (uAssets) — github.com/uBlockOrigin/uAssets",
        default_enabled: true,
    },
    ListDef {
        id: "ubo-annoyances-cookies",
        name: "uBlock filters – Cookie Notices",
        url: "https://ublockorigin.github.io/uAssets/filters/annoyances-cookies.txt",
        file: "ubo-annoyances-cookies.txt",
        license: "GPL-3.0",
        attribution: "uBlock Origin (uAssets) — github.com/uBlockOrigin/uAssets",
        default_enabled: true,
    },
    ListDef {
        id: "anti-adblock",
        name: "Adblock Warning Removal (anti-adblock)",
        url: "https://easylist-downloads.adblockplus.org/antiadblockfilters.txt",
        file: "anti-adblock.txt",
        license: "GPL-3.0 / CC BY-SA 3.0",
        attribution: "EasyList authors — easylist.to",
        default_enabled: true,
    },
    ListDef {
        id: "adguard-base",
        name: "AdGuard Base + EasyList (agresif)",
        url: "https://filters.adtidy.org/extension/ublock/filters/2.txt",
        file: "adguard-base.txt",
        license: "GPL-3.0",
        attribution: "AdGuard — github.com/AdguardTeam/AdguardFilters",
        default_enabled: false,
    },
    ListDef {
        id: "adguard-tracking",
        name: "AdGuard Tracking Protection (agresif)",
        url: "https://filters.adtidy.org/extension/ublock/filters/3.txt",
        file: "adguard-tracking.txt",
        license: "GPL-3.0",
        attribution: "AdGuard — github.com/AdguardTeam/AdguardFilters",
        default_enabled: false,
    },
];

/// Sumber daya scriptlet (milestone 3), ditampilkan sejajar daftar
/// filter di Pengaturan. URL adalah sumber resminya; isinya diunduh
/// saat pertama jalan, tidak dibundel (lisensi GPL-3.0 / MPL-2.0).
pub const SCRIPTLET_SOURCES: &[ListDef] = &[
    ListDef {
        id: "scriptlets-ubo",
        name: "Scriptlet uBlock Origin",
        url:
            "https://raw.githubusercontent.com/gorhill/uBlock/master/src/js/resources/scriptlets.js",
        file: "scriptlets/ubo",
        license: scriptlets::UBO_SCRIPTLETS_LICENSE,
        attribution: scriptlets::UBO_SCRIPTLETS_ATTRIBUTION,
        default_enabled: true,
    },
    ListDef {
        id: "scriptlets-brave",
        name: "Sumber daya Brave",
        url: scriptlets::BRAVE_RESOURCES_URL,
        file: "scriptlets/brave-resources.json",
        license: scriptlets::BRAVE_RESOURCES_LICENSE,
        attribution: scriptlets::BRAVE_RESOURCES_ATTRIBUTION,
        default_enabled: true,
    },
    ListDef {
        id: "redirect-ubo",
        name: "Sumber daya redirect uBlock Origin",
        url: scriptlets::UBO_REDIRECT_MANIFEST_URL,
        file: "scriptlets/redirect",
        license: scriptlets::UBO_SCRIPTLETS_LICENSE,
        attribution: scriptlets::UBO_SCRIPTLETS_ATTRIBUTION,
        default_enabled: true,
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
    /// Dimatikan pengguna di Pengaturan (tidak diunduh/dikompilasi).
    Disabled,
}

#[derive(Clone, Debug)]
pub struct ListStatus {
    pub id: String,
    pub state: ListState,
    pub rule_count: usize,
    pub updated_at: Option<String>,
    /// Keterangan tambahan untuk baris non-daftar (scriptlet:
    /// jumlah sumber daya), menggantikan kolom jumlah aturan.
    pub note: String,
}

impl ListStatus {
    pub fn unknown(def: &ListDef) -> ListStatus {
        ListStatus {
            id: def.id.to_string(),
            state: ListState::Unknown,
            rule_count: 0,
            updated_at: None,
            note: String::new(),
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

/// Hasil penyiapan mesin: mesin (sumber daya scriptlet sudah
/// terpasang), status daftar + scriptlet, peta nama fungsi
/// scriptlet, dan jumlah sumber daya scriptlet. Kegagalan total
/// membawa pesan + status per daftar.
pub type FilterDone =
    Result<(Engine, Vec<ListStatus>, HashMap<String, String>, usize), (String, Vec<ListStatus>)>;

/// Kejadian dari worker filter ke shell.
pub enum FilterEvent {
    Log(String),
    Status(Vec<ListStatus>),
    /// Mesin siap dipasang, atau gagal total dan browser jalan
    /// tanpa adblock.
    Done(Box<FilterDone>),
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
    /// Nama fungsi JS -> nama sumber daya scriptlet (diagnostik).
    scriptlet_fn_names: Mutex<HashMap<String, String>>,
    /// Jumlah sumber daya scriptlet terpasang di mesin (0 = belum
    /// terunduh/gagal; adblock jaringan/kosmetik tetap jalan).
    scriptlet_count: std::sync::atomic::AtomicUsize,
    /// Lapisan privasi milestone 3.1.
    strip_tracking_params: AtomicBool,
    block_third_party_cookies: AtomicBool,
    /// Keputusan izin situs "selalu": (host, kode jenis, izinkan).
    site_permissions: Mutex<Vec<(String, i32, bool)>>,
    /// Keputusan izin "selalu" sesi privat (milestone 5): hanya
    /// di memori, dibuang saat tab privat terakhir ditutup,
    /// tidak pernah ditulis ke config.
    private_permissions: Mutex<Vec<(String, i32, bool)>>,
    /// Pemblokir popup iklan/popunder (6.1), toggle terpisah
    /// dari adblock global: lapisan struktural (about:blank,
    /// tanpa klik) tetap bekerja walau adblock global mati,
    /// aturan $popup hanya bila adblock situs menyala.
    popup_block: AtomicBool,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub enum Decision {
    Allow,
    Block,
    /// URL dibersihkan parameter pelacaknya ($removeparam / lapisan
    /// privasi YukiSurf).
    Rewrite(String),
    /// $redirect: jawab dengan sumber daya jinak (noop script,
    /// gambar 1x1, dst.) dari uBO/Brave, bukan respons kosong,
    /// supaya situs tidak mendeteksi pemblokiran.
    Redirect {
        content_type: String,
        body: Vec<u8>,
    },
}

/// Hasil kosmetik + scriptlet untuk satu URL dokumen.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Cosmetic {
    pub css: String,
    pub generichide: bool,
    pub exceptions: HashSet<String>,
    /// Script scriptlet terakit (dependensi + invokasi) untuk
    /// disuntik sejak dokumen dibuat; kosong bila tidak ada aturan
    /// `##+js(...)` yang cocok atau sumber daya belum terunduh.
    pub script: String,
    /// Nama scriptlet yang diinvokasi, untuk log/panel diagnostik.
    pub scriptlet_names: Vec<String>,
    /// Filter prosedural (JSON ProceduralOrActionFilter) yang tidak
    /// bisa jadi CSS murni; diterapkan mesin prosedural JS.
    pub procedural: Vec<String>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl AdblockShared {
    pub fn new(enabled: bool, whitelist: Vec<String>) -> AdblockShared {
        AdblockShared {
            engine: Mutex::new(None),
            enabled: AtomicBool::new(enabled),
            whitelist: Mutex::new(whitelist.into_iter().collect()),
            doc_urls: Mutex::new(HashMap::new()),
            scriptlet_fn_names: Mutex::new(HashMap::new()),
            scriptlet_count: std::sync::atomic::AtomicUsize::new(0),
            strip_tracking_params: AtomicBool::new(true),
            block_third_party_cookies: AtomicBool::new(false),
            site_permissions: Mutex::new(Vec::new()),
            private_permissions: Mutex::new(Vec::new()),
            popup_block: AtomicBool::new(true),
        }
    }

    pub fn set_privacy(&self, strip_tracking_params: bool, block_third_party_cookies: bool) {
        self.strip_tracking_params
            .store(strip_tracking_params, Ordering::Relaxed);
        self.block_third_party_cookies
            .store(block_third_party_cookies, Ordering::Relaxed);
    }

    pub fn strip_tracking_params_enabled(&self) -> bool {
        self.strip_tracking_params.load(Ordering::Relaxed)
    }

    pub fn set_site_permissions(&self, permissions: Vec<(String, i32, bool)>) {
        *self.site_permissions.lock().unwrap() = permissions;
    }

    /// Keputusan izin tersimpan untuk host+jenis, bila ada.
    pub fn permission_decision(&self, host: &str, kind: i32) -> Option<bool> {
        self.site_permissions
            .lock()
            .unwrap()
            .iter()
            .find(|(h, k, _)| *k == kind && host_matches(host, h))
            .map(|(_, _, allow)| *allow)
    }

    /// Keputusan izin sesi privat untuk host+jenis, bila ada.
    /// Tab privat tidak memakai keputusan tersimpan profil biasa:
    /// izin ditanyakan lagi dan "selalu" hanya berlaku sesi ini.
    pub fn private_permission_decision(&self, host: &str, kind: i32) -> Option<bool> {
        self.private_permissions
            .lock()
            .unwrap()
            .iter()
            .find(|(h, k, _)| *k == kind && host_matches(host, h))
            .map(|(_, _, allow)| *allow)
    }

    pub fn set_private_permission(&self, host: &str, kind: i32, allow: bool) {
        let mut permissions = self.private_permissions.lock().unwrap();
        permissions.retain(|(h, k, _)| !(*k == kind && h == host));
        permissions.push((host.to_string(), kind, allow));
    }

    /// Sesi privat berakhir: buang semua keputusan izin privat.
    pub fn clear_private_permissions(&self) {
        self.private_permissions.lock().unwrap().clear();
    }

    /// Cookie pihak ketiga tidak dikirim untuk request ini?
    /// Hanya bila toggle menyala, situs tidak di-whitelist, dan
    /// host request benar-benar pihak ketiga terhadap dokumen.
    pub fn should_strip_cookies(&self, url: &str, source_url: &str) -> bool {
        if !self.block_third_party_cookies.load(Ordering::Relaxed) {
            return false;
        }
        let source_host = host_of(source_url);
        if source_host.is_empty() || !self.site_enabled(&source_host) {
            return false;
        }
        let host = host_of(url);
        !host.is_empty() && !host_matches(&host, &source_host)
    }

    pub fn set_engine(
        &self,
        engine: Engine,
        scriptlet_fn_names: HashMap<String, String>,
        scriptlet_count: usize,
    ) {
        *self.engine.lock().unwrap() = Some(engine);
        *self.scriptlet_fn_names.lock().unwrap() = scriptlet_fn_names;
        self.scriptlet_count
            .store(scriptlet_count, Ordering::Relaxed);
    }

    pub fn has_engine(&self) -> bool {
        self.engine.lock().unwrap().is_some()
    }

    /// Jumlah sumber daya scriptlet terpasang (0 = belum/gagal).
    pub fn scriptlet_count(&self) -> usize {
        self.scriptlet_count.load(Ordering::Relaxed)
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

    pub fn set_popup_block_enabled(&self, enabled: bool) {
        self.popup_block.store(enabled, Ordering::Relaxed);
    }

    pub fn popup_block_enabled(&self) -> bool {
        self.popup_block.load(Ordering::Relaxed)
    }

    /// Host ada di whitelist pengguna? (terlepas dari toggle
    /// adblock global; dipakai pengecualian popup 6.1).
    pub fn is_whitelisted(&self, host: &str) -> bool {
        if host.is_empty() {
            return false;
        }
        let whitelist = self.whitelist.lock().unwrap();
        whitelist.iter().any(|w| host_matches(host, w))
    }

    /// Putuskan satu popup (NewWindowRequested, 6.1). Some(alasan)
    /// = blokir. Urutan: toggle mati / situs whitelist bebas;
    /// skema bukan web (about:blank/srcdoc, data:, javascript:,
    /// blob:, vbscript:, kosong) selalu diblokir — ini pola
    /// popunder window.open('about:blank') lalu location ke
    /// situs afiliasi; popup tanpa klik pengguna diblokir;
    /// sisanya dicek aturan $popup/$all mesin adblock.
    /// Popup hasil klik ke http/https yang tidak cocok aturan
    /// diizinkan (tautan target=_blank, OAuth, pembayaran).
    pub fn check_popup(
        &self,
        url: &str,
        source_url: &str,
        user_initiated: bool,
    ) -> Option<&'static str> {
        let source_host = host_of(source_url);
        let whitelisted = self.is_whitelisted(&source_host);
        // Aturan $popup hanya ditegakkan bila adblock berlaku
        // untuk situs sumber (global menyala, tidak whitelist).
        let rule_blocked = if self.site_enabled(&source_host) {
            let guard = self.engine.lock().unwrap();
            match guard.as_ref() {
                Some(engine) => Request::new(url, source_url, "popup", "get")
                    .map(|request| engine.check_network_request(&request).should_block())
                    .unwrap_or(false),
                None => false,
            }
        } else {
            false
        };
        popup_policy(
            url,
            user_initiated,
            self.popup_block_enabled(),
            whitelisted,
            rule_blocked,
        )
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
        // Lapisan privasi: parameter pelacak dibuang dari request
        // sub-sumber daya juga (navigasi utama dibersihkan shell).
        let stripped = if self.strip_tracking_params_enabled() {
            strip_tracking_params(url)
        } else {
            None
        };
        let guard = self.engine.lock().unwrap();
        let Some(engine) = guard.as_ref() else {
            return match stripped {
                Some(clean) => Decision::Rewrite(clean),
                None => Decision::Allow,
            };
        };
        let Ok(request) = Request::new(url, source_url, request_type, method) else {
            return Decision::Allow;
        };
        let result = engine.check_network_request(&request);
        // $redirect / $redirect-rule (milestone 3.1): jawab dengan
        // sumber daya jinak dari uBO/Brave. Berlaku juga bila
        // request tidak diblokir ($redirect-rule).
        if let Some(data_uri) = result.redirect.as_deref() {
            if let Some((content_type, body)) = decode_data_uri(data_uri) {
                return Decision::Redirect { content_type, body };
            }
        }
        if result.should_block() {
            Decision::Block
        } else if let Some(rewritten) = result.rewritten_url {
            if rewritten != url {
                Decision::Rewrite(rewritten)
            } else if let Some(clean) = stripped {
                Decision::Rewrite(clean)
            } else {
                Decision::Allow
            }
        } else if let Some(clean) = stripped {
            Decision::Rewrite(clean)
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
        // ikut dipakai; sisanya (milestone 3.1) diterapkan mesin
        // prosedural JS di halaman (:has-text, :xpath, :upward,
        // :matches-attr/css, aksi remove/remove-attr/remove-class).
        let mut procedural: Vec<String> = Vec::new();
        for action in &resources.procedural_actions {
            match serde_json::from_str::<ProceduralOrActionFilter>(action) {
                Ok(filter) => {
                    if let Some((selector, style)) = filter.as_css() {
                        css.push_str(&format!("{selector}{{{style}}}\n"));
                    } else {
                        procedural.push(action.clone());
                    }
                }
                Err(_) => procedural.push(action.clone()),
            }
        }
        procedural.sort();
        // Scriptlet ##+js(...) terakit dari mesin (milestone 3).
        let script = resources.injected_script;
        let scriptlet_names = if script.trim().is_empty() {
            Vec::new()
        } else {
            let fn_names = self.scriptlet_fn_names.lock().unwrap();
            scriptlets::invoked_scriptlet_names(&script, &fn_names)
        };
        Some(Cosmetic {
            css,
            generichide: resources.generichide,
            exceptions: resources.exceptions,
            script,
            scriptlet_names,
            procedural,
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

/// Parameter query pelacak yang dibuang lapisan privasi. Daftar
/// konservatif (parameter yang memang hanya untuk pelacakan iklan/
/// analitik); parameter fungsional situs tidak disentuh.
pub const TRACKING_PARAMS: &[&str] = &[
    "utm_source",
    "utm_medium",
    "utm_campaign",
    "utm_term",
    "utm_content",
    "utm_id",
    "utm_source_platform",
    "utm_creative_format",
    "utm_marketing_tactic",
    "fbclid",
    "gclid",
    "gclsrc",
    "dclid",
    "msclkid",
    "twclid",
    "ttclid",
    "igshid",
    "mc_cid",
    "mc_eid",
    "_ga",
    "_gl",
    "yclid",
    "rb_clickid",
    "vero_id",
    "wickedid",
    "oly_anon_id",
    "oly_enc_id",
    "__s",
    "hsCtaTracking",
    "mkt_tok",
    "s_kwcid",
    "ef_id",
    "srsltid",
    "gad_source",
    "gbraid",
    "wbraid",
];

/// Buang parameter pelacak dari URL; None bila tidak ada yang
/// berubah. Fragment dan parameter lain dipertahankan apa adanya.
pub fn strip_tracking_params(url: &str) -> Option<String> {
    let (before_fragment, fragment) = match url.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (url, None),
    };
    let (base, query) = before_fragment.split_once('?')?;
    if query.is_empty() {
        return None;
    }
    let mut kept: Vec<&str> = Vec::new();
    let mut removed = false;
    for pair in query.split('&') {
        let key = pair.split('=').next().unwrap_or("");
        let key_lower = key.to_ascii_lowercase();
        if key_lower.starts_with("utm_")
            || TRACKING_PARAMS.iter().any(|p| p.eq_ignore_ascii_case(key))
        {
            removed = true;
        } else if !pair.is_empty() {
            kept.push(pair);
        }
    }
    if !removed {
        return None;
    }
    let mut out = base.to_string();
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(fragment) = fragment {
        out.push('#');
        out.push_str(fragment);
    }
    Some(out)
}

/// Dekode data URI hasil $redirect adblock-rust
/// (`data:<mime>;base64,<isi>`) menjadi tipe konten + byte.
pub fn decode_data_uri(uri: &str) -> Option<(String, Vec<u8>)> {
    let rest = uri.strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    let (mime, is_base64) = match meta.strip_suffix(";base64") {
        Some(mime) => (mime, true),
        None => (meta, false),
    };
    let content_type = if mime.is_empty() {
        "text/plain".to_string()
    } else {
        mime.to_string()
    };
    if is_base64 {
        Some((content_type, base64_decode(data)?))
    } else {
        Some((content_type, percent_decode(data)))
    }
}

fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                out.push(value);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

/// Dekode base64 standar (dengan padding), tanpa crate tambahan.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    fn value(byte: u8) -> Option<u32> {
        match byte {
            b'A'..=b'Z' => Some((byte - b'A') as u32),
            b'a'..=b'z' => Some((byte - b'a' + 26) as u32),
            b'0'..=b'9' => Some((byte - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        if chunk.len() < 2 {
            return None;
        }
        let mut acc: u32 = 0;
        let mut count = 0;
        for &byte in chunk {
            if byte == b'=' {
                break;
            }
            acc = (acc << 6) | value(byte)?;
            count += 1;
        }
        if count < 2 {
            return None;
        }
        acc <<= 6 * (4 - count);
        out.push((acc >> 16) as u8);
        if count >= 3 {
            out.push((acc >> 8) as u8);
        }
        if count >= 4 {
            out.push(acc as u8);
        }
    }
    Some(out)
}

/// Validasi satu aturan kustom pengguna. Penolakan selalu dengan
/// alasan yang bisa ditampilkan + dicatat di log (tidak diam-diam).
pub fn validate_custom_rule(rule: &str) -> Result<String, String> {
    let rule = rule.trim();
    if rule.is_empty() {
        return Err("aturan kosong".to_string());
    }
    if rule.starts_with('!') || rule.starts_with('[') {
        return Err("itu komentar/header daftar, bukan aturan".to_string());
    }
    if rule.len() > 2000 {
        return Err("aturan terlalu panjang (maks 2000 karakter)".to_string());
    }
    match parse_filter(rule, false, ParseOptions::default()) {
        Ok(_) => Ok(rule.to_string()),
        Err(e) => Err(format!("format aturan tidak dikenal mesin adblock ({e:?})")),
    }
}

/// Daftar filter perlu diperbarui otomatis? Bila belum pernah
/// (0) atau sudah lebih dari 24 jam.
pub fn filter_update_due(last_update_unix: i64, now_unix: i64) -> bool {
    last_update_unix <= 0 || now_unix.saturating_sub(last_update_unix) >= 24 * 3600
}

/// Unix detik sekarang.
pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Token id/class cukup stabil untuk selector picker? Token acak
/// (hash panjang, campuran huruf-angka tanpa pemisah) dihindari
/// supaya aturan picker tidak cepat basi.
pub fn is_stable_token(token: &str) -> bool {
    if token.len() < 2 || token.len() > 48 {
        return false;
    }
    if !token
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return false;
    }
    // Hash/acak: panjang, ada huruf+angka, tanpa pemisah kata.
    let has_digit = token.chars().any(|c| c.is_ascii_digit());
    let has_alpha = token.chars().any(|c| c.is_ascii_alphabetic());
    let has_separator = token.contains('-') || token.contains('_');
    if has_digit && has_alpha && !has_separator && token.len() >= 8 {
        // Kata bermakna dengan angka di ujung (mis. banner2) lolos;
        // campuran acak biasanya angka di tengah.
        let first_digit = token.find(|c: char| c.is_ascii_digit()).unwrap();
        let alpha_after_digit = token[first_digit..]
            .chars()
            .any(|c| c.is_ascii_alphabetic());
        if alpha_after_digit {
            return false;
        }
    }
    // Rangkaian konsonan panjang tanpa vokal tampak acak.
    let vowels = token.chars().filter(|c| "aiueoAIUEO".contains(*c)).count();
    !(token.len() >= 10 && vowels == 0)
}

/// Satu tingkat leluhur elemen untuk selector picker.
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct PickerNode {
    pub tag: String,
    pub id: String,
    pub classes: Vec<String>,
    /// Posisi nth-of-type (1-based), 0 bila tidak diketahui.
    pub nth: usize,
}

fn css_escape_ident(token: &str) -> String {
    let mut out = String::new();
    for (i, c) in token.chars().enumerate() {
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
            if i == 0 && c.is_ascii_digit() {
                out.push_str(&format!("\\3{} ", c));
            } else {
                out.push(c);
            }
        } else {
            out.push('\\');
            out.push(c);
        }
    }
    out
}

fn node_selector(node: &PickerNode, with_nth: bool) -> String {
    let tag = node.tag.to_ascii_lowercase();
    let mut selector = if tag.is_empty() { "*".to_string() } else { tag };
    let stable_classes: Vec<&String> = node
        .classes
        .iter()
        .filter(|c| is_stable_token(c))
        .take(3)
        .collect();
    for class in stable_classes {
        selector.push('.');
        selector.push_str(&css_escape_ident(class));
    }
    if with_nth && node.nth > 0 {
        selector.push_str(&format!(":nth-of-type({})", node.nth));
    }
    selector
}

/// Bangun selector picker dari elemen + leluhurnya (leluhur terdekat
/// dulu). Id stabil menang; kalau tidak ada, jalur tag+class stabil
/// dibatasi 4 tingkat dengan nth-of-type seperlunya.
pub fn build_picker_selector(node: &PickerNode, ancestors: &[PickerNode]) -> String {
    if is_stable_token(&node.id) {
        return format!("#{}", css_escape_ident(&node.id));
    }
    let mut parts: Vec<String> = vec![node_selector(node, true)];
    for ancestor in ancestors.iter().take(4) {
        if is_stable_token(&ancestor.id) {
            parts.push(format!("#{}", css_escape_ident(&ancestor.id)));
            break;
        }
        parts.push(node_selector(ancestor, true));
        // Berhenti bila jalur sudah cukup spesifik.
        if parts.len() >= 3 {
            break;
        }
    }
    parts.reverse();
    parts.join(" > ")
}

/// Gabungkan baris log diblokir berulang: kunci yang sama dengan
/// baris terakhir menaikkan hitungan, bukan baris baru.
#[derive(Clone, Debug, Default)]
pub struct BlockedLog {
    pub lines: Vec<String>,
    last_key: String,
    last_count: u64,
    last_base: String,
}

impl BlockedLog {
    /// Tambah satu kejadian; `key` identitas pengulangan (host+url
    /// tanpa query berubah-ubah sudah dinormalkan pemanggil),
    /// `line` teks baris lengkap dengan stempel waktu.
    pub fn push(&mut self, key: &str, line: String, cap: usize) {
        if key == self.last_key && !self.lines.is_empty() {
            self.last_count += 1;
            let merged = format!("{} (×{})", self.last_base, self.last_count);
            if let Some(last) = self.lines.last_mut() {
                *last = merged;
            }
            return;
        }
        self.last_key = key.to_string();
        self.last_count = 1;
        self.last_base = line.clone();
        self.lines.push(line);
        if self.lines.len() > cap {
            let excess = self.lines.len() - cap;
            self.lines.drain(..excess);
        }
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.last_key.clear();
        self.last_count = 0;
        self.last_base.clear();
    }
}

/// Kunci pengulangan log diblokir: host sumber + URL tanpa query
/// (parameter qoe YouTube berubah tiap laporan) + jenis.
pub fn blocked_log_key(source_host: &str, url: &str, kind: &str) -> String {
    let base = url.split(['?', '#']).next().unwrap_or(url);
    format!("{source_host}|{base}|{kind}")
}

/// Mesin filter prosedural (milestone 3.1): JS yang disuntik ke
/// halaman untuk menerapkan aturan yang tidak bisa jadi CSS murni
/// (:has-text, :matches-attr, :matches-css(-before/-after),
/// :matches-path, :min-text-length, :upward, :xpath, aksi
/// remove/remove-attr/remove-class/style, bawaan sembunyi).
/// Dijaga cek host, tanda anti-dobel per tanda tangan filter,
/// MutationObserver ter-throttle 250ms, batas elemen per putaran.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn procedural_script(host: &str, filters: &[String]) -> String {
    let host_json = serde_json::to_string(host).unwrap_or_else(|_| "\"\"".to_string());
    let filters_json = serde_json::to_string(filters).unwrap_or_else(|_| "[]".to_string());
    format!(
        r#"(function(){{try{{
var h={host_json};var loc=location.hostname.toLowerCase();
if(loc!==h&&!loc.endsWith('.'+h))return;
var raw={filters_json};
var sig='yukisurf-proc-'+raw.length+'-'+(raw.join('').length);
if(window[sig]){{window[sig]();return;}}
var filters=[];
for(var i=0;i<raw.length;i++){{try{{filters.push(JSON.parse(raw[i]));}}catch(e){{}}}}
function parseRegex(text){{
  if(text.length>1&&text.charAt(0)==='/'){{
    var last=text.lastIndexOf('/');
    if(last>0){{try{{return new RegExp(text.slice(1,last),text.slice(last+1));}}catch(e){{return null;}}}}
  }}
  return null;
}}
function textMatch(el,arg){{
  var re=parseRegex(arg);var t=el.textContent||'';
  return re?re.test(t):t.indexOf(arg)!==-1;
}}
function attrMatch(el,arg){{
  var eq=arg.indexOf('=');
  if(eq===-1)return el.hasAttribute(arg.trim());
  var name=arg.slice(0,eq).trim();var want=arg.slice(eq+1).trim();
  var value=el.getAttribute(name);if(value===null)return false;
  var re=parseRegex(want);return re?re.test(value):value.indexOf(want)!==-1;
}}
function cssMatch(el,arg,pseudo){{
  var idx=arg.indexOf(':');if(idx===-1)return false;
  var prop=arg.slice(0,idx).trim();var want=arg.slice(idx+1).trim();
  try{{var style=getComputedStyle(el,pseudo||null);
  var value=style.getPropertyValue(prop)||style[prop]||'';
  var re=parseRegex(want);return re?re.test(value):value.indexOf(want)!==-1;
  }}catch(e){{return false;}}
}}
function upward(el,arg){{
  var n=parseInt(arg,10);
  if(!isNaN(n)&&String(n)===String(arg).trim()){{
    var cur=el;for(var i=0;i<n&&cur;i++)cur=cur.parentElement;return cur;
  }}
  try{{return el.closest(arg);}}catch(e){{return null;}}
}}
function applyAction(el,action){{
  if(!el||!el.style)return;
  if(!action){{el.style.setProperty('display','none','important');return;}}
  var type=action.type;var arg=action.arg;
  if(type==='remove'){{if(el.parentNode)el.parentNode.removeChild(el);return;}}
  if(type==='style'){{
    var decls=String(arg).split(';');
    for(var i=0;i<decls.length;i++){{var d=decls[i];var c=d.indexOf(':');
      if(c>0)el.style.setProperty(d.slice(0,c).trim(),d.slice(c+1).trim(),'important');}}
    return;
  }}
  if(type==='remove-attr'){{el.removeAttribute(String(arg));return;}}
  if(type==='remove-class'){{el.classList.remove(String(arg));return;}}
  el.style.setProperty('display','none','important');
}}
function runFilter(filter){{
  var ops=filter.selector||[];var els=null;
  for(var i=0;i<ops.length;i++){{
    var op=ops[i];var type=op.type;var arg=op.arg;
    if(type==='css-selector'){{
      var found=[];
      try{{found=Array.prototype.slice.call(document.querySelectorAll(arg),0,5000);}}catch(e){{return;}}
      els=els===null?found:els.filter(function(el){{return found.indexOf(el)!==-1;}});
    }}else if(type==='xpath'){{
      var nodes=[];
      try{{var res=document.evaluate(arg,document,null,XPathResult.ORDERED_NODE_SNAPSHOT_TYPE,null);
        for(var k=0;k<res.snapshotLength&&k<5000;k++)nodes.push(res.snapshotItem(k));
      }}catch(e){{return;}}
      els=els===null?nodes:els.filter(function(el){{return nodes.indexOf(el)!==-1;}});
    }}else{{
      if(els===null)els=Array.prototype.slice.call(document.querySelectorAll('body *'),0,5000);
      if(type==='has-text')els=els.filter(function(el){{return textMatch(el,String(arg));}});
      else if(type==='matches-attr')els=els.filter(function(el){{return attrMatch(el,String(arg));}});
      else if(type==='matches-css')els=els.filter(function(el){{return cssMatch(el,String(arg),null);}});
      else if(type==='matches-css-before')els=els.filter(function(el){{return cssMatch(el,String(arg),'::before');}});
      else if(type==='matches-css-after')els=els.filter(function(el){{return cssMatch(el,String(arg),'::after');}});
      else if(type==='min-text-length'){{var min=parseInt(arg,10)||0;
        els=els.filter(function(el){{return (el.textContent||'').length>=min;}});}}
      else if(type==='matches-path'){{var re=parseRegex(String(arg));
        var path=location.pathname+location.search;
        if(re?!re.test(path):path.indexOf(String(arg))===-1)return;}}
      else if(type==='upward'){{var up=[];
        for(var j=0;j<els.length;j++){{var u=upward(els[j],String(arg));if(u&&up.indexOf(u)===-1)up.push(u);}}
        els=up;}}
    }}
    if(els&&els.length===0)return;
  }}
  if(!els)return;
  for(var m=0;m<els.length;m++)applyAction(els[m],filter.action);
}}
var running=false;
function run(){{
  if(running||!document.documentElement)return;running=true;
  try{{for(var i=0;i<filters.length;i++){{try{{runFilter(filters[i]);}}catch(e){{}}}}}}catch(e){{}}
  running=false;
}}
window[sig]=run;
run();
if(window.MutationObserver&&document.documentElement){{
  var timer=0;
  new MutationObserver(function(){{
    if(timer)return;
    timer=setTimeout(function(){{timer=0;run();}},250);
  }}).observe(document.documentElement,{{childList:true,subtree:true}});
}}
}}catch(e){{}}}})();"#
    )
}

/// Host dari URL (tanpa port/userinfo), huruf kecil. Kosong bila
/// bukan URL http(s) yang masuk akal.
/// Kebijakan popup murni (6.1), terpisah agar teruji di Linux.
/// Some(alasan singkat) = blokir popup ini.
pub fn popup_policy(
    url: &str,
    user_initiated: bool,
    enabled: bool,
    whitelisted: bool,
    rule_blocked: bool,
) -> Option<&'static str> {
    if !enabled || whitelisted {
        return None;
    }
    let trimmed = url.trim();
    let scheme = trimmed.split(':').next().unwrap_or("").to_ascii_lowercase();
    // about:blank/about:srcdoc adalah kendaraan popunder klasik:
    // dibuka kosong lalu diarahkan skrip ke situs afiliasi
    // (mis. Shopee). data:/javascript:/blob:/vbscript: tidak
    // pernah popup sah. Skema web + berkas lokal + mailto/tel
    // diteruskan ke pemeriksaan berikutnya.
    if trimmed.is_empty()
        || matches!(
            scheme.as_str(),
            "about" | "data" | "javascript" | "blob" | "vbscript"
        )
    {
        return Some("popup kosong/skema bukan web");
    }
    if !user_initiated {
        return Some("popup tanpa klik pengguna");
    }
    if rule_blocked {
        return Some("aturan $popup");
    }
    None
}

/// Host awal popup yang dikenal sebagai gerbang masuk/bayar:
/// redirect lanjutannya ke domain ketiga adalah alur sah
/// (mis. accounts.google.com -> situs tujuan), bukan popunder.
const POPUP_AUTH_HOSTS: &[&str] = &[
    "accounts.google.com",
    "login.microsoftonline.com",
    "login.live.com",
    "appleid.apple.com",
    "www.facebook.com",
    "www.paypal.com",
    "checkout.stripe.com",
];

/// Penjaga navigasi tab asal-popup (6.1): popup yang lolos
/// (hasil klik, http/https) tidak boleh berpindah sendiri —
/// tanpa klik pengguna di dalam tab popup — ke domain ketiga
/// (bukan host awal popup, bukan host pembuka) dalam 60 detik
/// pertama. Ini menangkap rantai about/perantara -> Shopee
/// afiliasi. Balik ke host pembuka (callback OAuth/pembayaran)
/// selalu boleh; klik pengguna di dalam popup mematikan
/// penjaga; navigasi sah pengguna ke Shopee di tab biasa
/// tidak pernah disentuh karena tab itu bukan asal-popup.
pub fn popup_navigation_blocked(
    opener_host: &str,
    initial_host: &str,
    target_url: &str,
    user_initiated: bool,
    interacted: bool,
    elapsed_secs: u64,
) -> bool {
    if user_initiated || interacted || elapsed_secs > 60 {
        return false;
    }
    let target_host = host_of(target_url);
    if target_host.is_empty() {
        return false;
    }
    if !initial_host.is_empty() && host_matches(&target_host, initial_host) {
        return false;
    }
    if !opener_host.is_empty() && host_matches(&target_host, opener_host) {
        return false;
    }
    if POPUP_AUTH_HOSTS
        .iter()
        .any(|auth| host_matches(initial_host, auth))
    {
        return false;
    }
    true
}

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

/// Bukti header daftar filter di 40 baris pertama: penanda
/// `[Adblock Plus …]`/`[uBlock Origin …]` atau metadata
/// `! Title:`/`! Checksum:`/`! Version:`/`! Expires:`.
fn has_filter_list_header(text: &str) -> bool {
    text.lines().take(40).any(|line| {
        let line = line.trim();
        if line.starts_with("[Adblock") || line.starts_with("[uBlock") {
            return true;
        }
        let Some(rest) = line.strip_prefix('!') else {
            return false;
        };
        let Some((key, value)) = rest.split_once(':') else {
            return false;
        };
        !value.trim().is_empty()
            && matches!(
                key.trim().to_ascii_lowercase().as_str(),
                "title" | "checksum" | "version" | "expires"
            )
    })
}

/// Baris terakhir teks tanpa newline akhir tampak utuh, bukan
/// terpotong di tengah aturan. Komentar/header penutup diterima
/// (mis. antiadblockfilters.txt berakhir `…txt ***`); baris aturan
/// harus lolos `parse_filter` dan tidak berakhir karakter gantung
/// (`,`, `\`, `$`, `(` tak seimbang, dst.). Unduhan yang benar-benar
/// terpotong di jalur jaringan juga ditangkap pemeriksaan
/// content-length di `download_text`; pemeriksaan ini menjaga
/// salinan lokal dan server tanpa content-length.
fn last_line_looks_complete(text: &str) -> bool {
    let Some(last) = text.lines().last().map(str::trim) else {
        return false;
    };
    if last.is_empty() || last.starts_with('!') || last.starts_with('[') {
        return !last.is_empty();
    }
    if last.ends_with([',', '\\', '$', ':', '=', '(', '[', '{', '|', '^', '~']) {
        // `^`/`|` bisa sah di akhir aturan network, jadi hanya
        // tolak bila parse_filter juga menolaknya di bawah.
        if !last.ends_with(['|', '^']) {
            return false;
        }
    }
    let opens = last.matches('(').count();
    let closes = last.matches(')').count();
    if opens != closes {
        return false;
    }
    parse_filter(last, false, ParseOptions::default()).is_ok()
}

/// Validasi teks daftar filter; `Err` berisi alasan spesifik +
/// ukuran byte agar kegagalan bisa didiagnosis dari log pengguna.
///
/// Catatan milestone 3.1.1: daftar sah TIDAK wajib berakhir
/// newline — antiadblockfilters.txt dan daftar AdGuard (CRLF)
/// berakhir tanpa newline dan sempat ditolak validasi lama di
/// laptop pengguna. Pengganti pemeriksaan newline adalah header
/// daftar, minimal 10 aturan, dan baris terakhir utuh (lihat
/// `last_line_looks_complete`), di samping content-length yang
/// sudah diperiksa `download_text`.
pub fn validate_filter_list(text: &str) -> Result<(), String> {
    let bytes = text.len();
    let trimmed = text.trim_start();
    if trimmed.is_empty() {
        return Err(format!("isi kosong ({bytes} byte)"));
    }
    if trimmed.starts_with('<') {
        return Err(format!(
            "isi diawali '<', tampak seperti halaman HTML/error ({bytes} byte)"
        ));
    }
    if !has_filter_list_header(text) {
        return Err(format!(
            "tidak ada header daftar filter ([Adblock Plus…]/! Title:/! Checksum:) \
             di 40 baris pertama ({bytes} byte)"
        ));
    }
    let rules = count_rules(text);
    if rules < 10 {
        return Err(format!(
            "hanya {rules} aturan, di bawah minimum 10 ({bytes} byte)"
        ));
    }
    if !text.ends_with('\n') && !last_line_looks_complete(text) {
        let last: String = text
            .lines()
            .last()
            .unwrap_or_default()
            .chars()
            .take(80)
            .collect();
        return Err(format!(
            "baris terakhir tampak terpotong: {last:?} ({bytes} byte)"
        ));
    }
    Ok(())
}

/// Teks daftar yang layak dipakai (lihat `validate_filter_list`).
pub fn looks_like_filter_list(text: &str) -> bool {
    validate_filter_list(text).is_ok()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Unduh teks dengan coba ulang (v0.1.1): raw.githubusercontent
/// terbukti kadang menutup koneksi tanpa jawaban; satu kegagalan
/// sesaat tidak boleh menggagalkan seluruh pembaruan scriptlet
/// dan meninggalkan salinan basi diam-diam.
fn download_text(url: &str) -> Result<String, String> {
    let mut last_error = String::new();
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(400 * attempt));
        }
        match download_text_once(url) {
            Ok(text) => return Ok(text),
            Err(e) => last_error = e,
        }
    }
    Err(format!("{last_error} (sudah dicoba 3 kali)"))
}

fn download_text_once(url: &str) -> Result<String, String> {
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

fn download_bytes(url: &str) -> Result<Vec<u8>, String> {
    let mut last_error = String::new();
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(400 * attempt));
        }
        match download_bytes_once(url) {
            Ok(bytes) => return Ok(bytes),
            Err(e) => last_error = e,
        }
    }
    Err(format!("{last_error} (sudah dicoba 3 kali)"))
}

fn download_bytes_once(url: &str) -> Result<Vec<u8>, String> {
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
        .take(8 * 1024 * 1024)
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
    Ok(bytes)
}

/// Pilihan penyiapan mesin dari shell (milestone 3.1).
#[derive(Clone, Debug, Default)]
pub struct PrepareOptions {
    /// Unduh ulang semua daftar + scriptlet dari sumbernya.
    pub force_update: bool,
    /// ID daftar yang dimatikan pengguna (tidak diunduh/dikompilasi).
    pub disabled_lists: Vec<String>,
    /// Aturan aktif pengguna: kustom + element picker, sudah
    /// divalidasi shell. Tanpa izin tepercaya.
    pub user_rules: Vec<String>,
}

/// Siapkan mesin adblock: unduh daftar yang belum ada (atau semua
/// bila `force_update`), pakai cache kompilasi bila kunci cocok,
/// kalau tidak kompilasi ulang. Jalan di worker thread; kemajuan
/// dikirim sebagai FilterEvent supaya UI tidak membeku dan tidak
/// ada kegagalan diam-diam.
pub fn prepare(dir: &Path, options: &PrepareOptions, tx: &Sender<FilterEvent>) {
    let force_update = options.force_update;
    let filters_dir = dir.join("filters");
    if let Err(e) = std::fs::create_dir_all(&filters_dir) {
        let message = format!(
            "Gagal membuat folder daftar filter {}: {e}",
            filters_dir.display()
        );
        let _ = tx.send(FilterEvent::Log(message.clone()));
        let statuses: Vec<ListStatus> = LISTS
            .iter()
            .chain(SCRIPTLET_SOURCES.iter())
            .map(ListStatus::unknown)
            .collect();
        let _ = tx.send(FilterEvent::Done(Box::new(Err((message, statuses)))));
        return;
    }

    let mut statuses: Vec<ListStatus> = LISTS
        .iter()
        .chain(SCRIPTLET_SOURCES.iter())
        .map(ListStatus::unknown)
        .collect();
    let mut metas: Vec<ListMeta> = load_metadata(&filters_dir);
    let mut texts: Vec<(usize, String)> = Vec::new();

    for (index, def) in LISTS.iter().enumerate() {
        if options.disabled_lists.iter().any(|id| id == def.id) {
            statuses[index].state = ListState::Disabled;
            let _ = tx.send(FilterEvent::Status(statuses.clone()));
            continue;
        }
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
            match download_text(def.url)
                .and_then(|downloaded| validate_filter_list(&downloaded).map(|()| downloaded))
            {
                Ok(downloaded) => {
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
                Err(e) => {
                    // Alasan spesifik (validasi maupun jaringan,
                    // termasuk ukuran byte) masuk log agar bisa
                    // didiagnosis dari log pengguna.
                    let _ = tx.send(FilterEvent::Log(format!(
                        "Unduhan daftar {} ditolak/gagal: {e}",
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

    // Sumber daya scriptlet (milestone 3): diunduh/disiapkan sesudah
    // daftar, sebelum mesin dirakit. Gagal di sini tidak mematikan
    // adblock jaringan/kosmetik.
    let (resources, scriptlet_fn_names) =
        prepare_scriptlet_resources(&filters_dir, force_update, tx, &mut statuses, &mut metas);
    let scriptlet_count = resources.len();

    if let Err(e) = save_metadata(&filters_dir, &metas) {
        let _ = tx.send(FilterEvent::Log(format!(
            "Gagal menyimpan metadata daftar filter: {e}"
        )));
    }

    if texts.is_empty() && options.user_rules.is_empty() {
        let message = "Tidak ada daftar filter yang berhasil dimuat; \
                       YukiSurf berjalan tanpa adblock. Periksa koneksi lalu \
                       tekan \"Perbarui daftar filter\" di Pengaturan."
            .to_string();
        let _ = tx.send(FilterEvent::Log(message.clone()));
        let _ = tx.send(FilterEvent::Done(Box::new(Err((message, statuses)))));
        return;
    }

    // Kunci cache: hash gabungan id + isi tiap daftar yang dipakai
    // + sumber daya scriptlet; berubah salah satu, cache batal.
    // (Sumber daya sendiri tidak ikut terserialisasi di engine.dat,
    // tapi kunci yang ikut berubah memaksa kompilasi ulang yang
    // bersih dan jujur soal apa yang terpasang.)
    let mut hasher = Sha256::new();
    for (index, text) in &texts {
        hasher.update(LISTS[*index].id.as_bytes());
        hasher.update([0u8]);
        hasher.update(text.as_bytes());
        hasher.update([0u8]);
    }
    for rule in &options.user_rules {
        hasher.update(b"user-rule:");
        hasher.update(rule.as_bytes());
        hasher.update([0u8]);
    }
    for resource in &resources {
        hasher.update(resource.name.as_bytes());
        hasher.update([0u8]);
        hasher.update(resource.content.as_bytes());
        hasher.update([0u8]);
    }
    let cache_key = format!(
        "adblock-0.14-m3.1:{}",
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
                    engine.use_resources(resources);
                    let total: usize = statuses.iter().map(|s| s.rule_count).sum();
                    let _ = tx.send(FilterEvent::Log(format!(
                        "Adblock aktif dari cache: {} daftar, {total} aturan, \
                         {scriptlet_count} sumber daya scriptlet.",
                        texts.len()
                    )));
                    let _ = tx.send(FilterEvent::Done(Box::new(Ok((
                        engine,
                        statuses,
                        scriptlet_fn_names,
                        scriptlet_count,
                    )))));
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
    for (index, text) in &texts {
        // Scriptlet tepercaya (requiresTrust) hanya boleh disuntik
        // aturan dari daftar uBlock Origin sendiri, seperti di uBO.
        let permissions = if LISTS[*index].id.starts_with("ubo-") {
            scriptlets::TRUST_PERMISSION
        } else {
            PermissionMask::default()
        };
        filter_set.add_filter_list(
            text.clone(),
            ParseOptions {
                permissions,
                ..ParseOptions::default()
            },
        );
    }
    if !options.user_rules.is_empty() {
        // Aturan pengguna tanpa izin tepercaya: scriptlet tepercaya
        // hanya dari daftar uBO resmi, seperti sebelumnya.
        filter_set.add_filter_list(options.user_rules.join("\n"), ParseOptions::default());
        let _ = tx.send(FilterEvent::Log(format!(
            "{} aturan kustom/picker pengguna ikut dikompilasi.",
            options.user_rules.len()
        )));
    }
    let mut engine = Engine::new_with_filter_set(filter_set);
    engine.use_resources(resources);
    if let Err(e) = store::write_atomic(&cache_path, &engine.serialize())
        .and_then(|()| store::write_atomic(&key_path, cache_key.as_bytes()))
    {
        let _ = tx.send(FilterEvent::Log(format!(
            "Gagal menyimpan cache mesin adblock: {e}"
        )));
    }
    let total: usize = statuses.iter().map(|s| s.rule_count).sum();
    let _ = tx.send(FilterEvent::Log(format!(
        "Adblock aktif: {} daftar, {total} aturan, \
         {scriptlet_count} sumber daya scriptlet.",
        texts.len()
    )));
    let _ = tx.send(FilterEvent::Done(Box::new(Ok((
        engine,
        statuses,
        scriptlet_fn_names,
        scriptlet_count,
    )))));
}

/// Siapkan sumber daya scriptlet: unduh dari sumber resminya bila
/// belum ada / dipaksa perbarui, parse menjadi `Resource`, dan
/// perbarui status + metadata. Kegagalan salah satu sumber tidak
/// menggagalkan yang lain maupun adblock jaringan/kosmetik;
/// salinan lama dipakai bila ada, semua kegagalan tercatat di log
/// dan tampil di Pengaturan (tombol "Perbarui daftar filter" ikut
/// mencoba lagi).
fn prepare_scriptlet_resources(
    filters_dir: &Path,
    force_update: bool,
    tx: &Sender<FilterEvent>,
    statuses: &mut [ListStatus],
    metas: &mut Vec<ListMeta>,
) -> (Vec<Resource>, HashMap<String, String>) {
    let mut resources: Vec<Resource> = Vec::new();
    let mut fn_names: HashMap<String, String> = HashMap::new();
    let base = LISTS.len();

    // --- Scriptlet uBlock Origin (berkas sumber ES module) ---
    let ubo_def = &SCRIPTLET_SOURCES[0];
    let ubo_dir = filters_dir.join("scriptlets").join("ubo");
    let existing_ubo = read_ubo_files(&ubo_dir);
    let existing_parsed = existing_ubo
        .as_ref()
        .map(|files| scriptlets::parse_ubo_scriptlets(files))
        .filter(|parsed| ubo_resources_valid(&parsed.resources));
    let mut ubo_parsed = None;
    if force_update || existing_parsed.is_none() {
        statuses[base].state = ListState::Downloading;
        let _ = tx.send(FilterEvent::Status(statuses.to_vec()));
        let _ = tx.send(FilterEvent::Log(format!(
            "Mengunduh scriptlet uBlock Origin dari {}…",
            scriptlets::UBO_SCRIPTLETS_BASE
        )));
        match download_ubo_scriptlets(&ubo_dir) {
            Ok(files) => {
                let parsed = scriptlets::parse_ubo_scriptlets(&files);
                if ubo_resources_valid(&parsed.resources) {
                    let _ = tx.send(FilterEvent::Log(format!(
                        "Scriptlet uBlock Origin terunduh: {} berkas, {} sumber daya.",
                        files.len(),
                        parsed.resources.len()
                    )));
                    if !parsed.unresolved_deps.is_empty() {
                        let _ = tx.send(FilterEvent::Log(format!(
                            "Scriptlet uBO: {} dependensi tidak teratasi ({}).",
                            parsed.unresolved_deps.len(),
                            parsed
                                .unresolved_deps
                                .iter()
                                .take(3)
                                .cloned()
                                .collect::<Vec<_>>()
                                .join(", ")
                        )));
                    }
                    upsert_meta_raw(
                        metas,
                        ubo_def,
                        parsed.resources.len(),
                        &files
                            .iter()
                            .map(|(n, t)| format!("{n}\n{t}"))
                            .collect::<Vec<_>>()
                            .join("\n"),
                    );
                    ubo_parsed = Some(parsed);
                } else {
                    let reason = format!(
                        "hasil parse {} sumber daya, scriptlet kunci hilang: {}",
                        parsed.resources.len(),
                        missing_key_scriptlets(&parsed.resources).join(", ")
                    );
                    let _ = tx.send(FilterEvent::Log(format!(
                        "Unduhan scriptlet uBlock Origin ditolak: {reason}."
                    )));
                    match existing_parsed {
                        Some(old) => {
                            statuses[base].state = ListState::Stale(reason);
                            ubo_parsed = Some(old);
                        }
                        None => statuses[base].state = ListState::Failed(reason),
                    }
                }
            }
            Err(e) => {
                let _ = tx.send(FilterEvent::Log(format!(
                    "Gagal mengunduh scriptlet uBlock Origin: {e}"
                )));
                match existing_parsed {
                    Some(old) => {
                        statuses[base].state = ListState::Stale(e);
                        ubo_parsed = Some(old);
                    }
                    None => statuses[base].state = ListState::Failed(e),
                }
            }
        }
    } else {
        ubo_parsed = existing_parsed;
    }
    if let Some(parsed) = ubo_parsed {
        statuses[base].note = format!("{} sumber daya", parsed.resources.len());
        statuses[base].updated_at = metas
            .iter()
            .find(|m| m.id == ubo_def.id)
            .map(|m| m.updated_at.clone())
            .filter(|s| !s.is_empty());
        if matches!(
            statuses[base].state,
            ListState::Unknown | ListState::Downloading
        ) {
            statuses[base].state = ListState::Active;
        }
        fn_names = parsed.fn_names;
        resources.extend(parsed.resources);
    }
    let _ = tx.send(FilterEvent::Status(statuses.to_vec()));

    // --- Sumber daya kustom Brave (resources.json siap pakai) ---
    let brave_def = &SCRIPTLET_SOURCES[1];
    let brave_path = filters_dir.join("scriptlets").join("brave-resources.json");
    let existing_brave = std::fs::read_to_string(&brave_path).ok().and_then(|text| {
        scriptlets::parse_brave_resources(&text)
            .ok()
            .map(|r| (text, r))
    });
    let mut brave_resources = None;
    if force_update || existing_brave.is_none() {
        statuses[base + 1].state = ListState::Downloading;
        let _ = tx.send(FilterEvent::Status(statuses.to_vec()));
        let _ = tx.send(FilterEvent::Log(format!(
            "Mengunduh sumber daya Brave dari {}…",
            brave_def.url
        )));
        match download_text(brave_def.url)
            .and_then(|text| scriptlets::parse_brave_resources(&text).map(|r| (text, r)))
        {
            Ok((text, parsed)) => {
                if let Some(parent) = brave_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Err(e) = store::write_atomic(&brave_path, text.as_bytes()) {
                    let _ = tx.send(FilterEvent::Log(format!(
                        "Sumber daya Brave terunduh tapi gagal disimpan: {e}"
                    )));
                }
                let _ = tx.send(FilterEvent::Log(format!(
                    "Sumber daya Brave terunduh: {} sumber daya.",
                    parsed.len()
                )));
                upsert_meta_raw(metas, brave_def, parsed.len(), &text);
                brave_resources = Some(parsed);
            }
            Err(e) => {
                let _ = tx.send(FilterEvent::Log(format!(
                    "Gagal mengunduh sumber daya Brave: {e}"
                )));
                match existing_brave {
                    Some((_, old)) => {
                        statuses[base + 1].state = ListState::Stale(e);
                        brave_resources = Some(old);
                    }
                    None => statuses[base + 1].state = ListState::Failed(e),
                }
            }
        }
    } else {
        brave_resources = existing_brave.map(|(_, r)| r);
    }
    if let Some(parsed) = brave_resources {
        statuses[base + 1].note = format!("{} sumber daya", parsed.len());
        statuses[base + 1].updated_at = metas
            .iter()
            .find(|m| m.id == brave_def.id)
            .map(|m| m.updated_at.clone())
            .filter(|s| !s.is_empty());
        if matches!(
            statuses[base + 1].state,
            ListState::Unknown | ListState::Downloading
        ) {
            statuses[base + 1].state = ListState::Active;
        }
        // Nama yang sudah ada dari uBO menang (sumber utama).
        let existing_names: std::collections::HashSet<String> =
            resources.iter().map(|r| r.name.clone()).collect();
        resources.extend(
            parsed
                .into_iter()
                .filter(|r| !existing_names.contains(&r.name)),
        );
    }
    let _ = tx.send(FilterEvent::Status(statuses.to_vec()));

    // --- Sumber daya redirect uBO ($redirect, milestone 3.1) ---
    let redirect_resources =
        prepare_redirect_resources(filters_dir, force_update, tx, statuses, metas, base + 2);
    let existing_names: std::collections::HashSet<String> =
        resources.iter().map(|r| r.name.clone()).collect();
    resources.extend(
        redirect_resources
            .into_iter()
            .filter(|r| !existing_names.contains(&r.name)),
    );

    if resources.is_empty() {
        let _ = tx.send(FilterEvent::Log(
            "Sumber daya scriptlet tidak tersedia; adblock jaringan/kosmetik \
             tetap jalan, aturan ##+js(...) belum diterapkan. Tekan \
             \"Perbarui daftar filter\" di Pengaturan untuk mencoba lagi."
                .to_string(),
        ));
    }
    (resources, fn_names)
}

/// Siapkan sumber daya redirect uBO: manifest + berkas jinak
/// (web_accessible_resources) diunduh dari sumber resmi ke
/// `filters/scriptlets/redirect/`. Salinan lama dipakai bila
/// unduhan gagal; kegagalan tercatat dan tampil di Pengaturan.
fn prepare_redirect_resources(
    filters_dir: &Path,
    force_update: bool,
    tx: &Sender<FilterEvent>,
    statuses: &mut [ListStatus],
    metas: &mut Vec<ListMeta>,
    status_index: usize,
) -> Vec<Resource> {
    let def = &SCRIPTLET_SOURCES[2];
    let dir = filters_dir.join("scriptlets").join("redirect");
    let manifest_path = dir.join("redirect-resources.js");
    let load_local = |dir: &Path| -> Vec<Resource> {
        let Ok(manifest) = std::fs::read_to_string(dir.join("redirect-resources.js")) else {
            return Vec::new();
        };
        scriptlets::parse_redirect_manifest(&manifest)
            .into_iter()
            .filter_map(|(name, aliases)| {
                let bytes = std::fs::read(dir.join(&name)).ok()?;
                scriptlets::redirect_resource(&name, aliases, &bytes)
            })
            .collect()
    };
    let existing = load_local(&dir);
    let valid = |resources: &[Resource]| {
        resources.len() >= 30 && resources.iter().any(|r| r.name == "noop.js")
    };
    let mut result = None;
    if force_update || !valid(&existing) {
        statuses[status_index].state = ListState::Downloading;
        let _ = tx.send(FilterEvent::Status(statuses.to_vec()));
        let _ = tx.send(FilterEvent::Log(format!(
            "Mengunduh sumber daya redirect uBlock Origin dari {}…",
            scriptlets::UBO_WAR_BASE
        )));
        let downloaded = (|| -> Result<Vec<Resource>, String> {
            let manifest = download_text(scriptlets::UBO_REDIRECT_MANIFEST_URL)?;
            let entries = scriptlets::parse_redirect_manifest(&manifest);
            if entries.len() < 30 {
                return Err(format!(
                    "manifest redirect hanya {} entri ({} byte)",
                    entries.len(),
                    manifest.len()
                ));
            }
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("gagal membuat folder {}: {e}", dir.display()))?;
            store::write_atomic(&manifest_path, manifest.as_bytes())
                .map_err(|e| format!("gagal menyimpan manifest redirect: {e}"))?;
            let mut resources = Vec::new();
            let mut failures = 0usize;
            for (name, aliases) in entries {
                // Nama berkas dari manifest resmi; tolak path aneh.
                if name.contains('/') || name.contains("..") {
                    failures += 1;
                    continue;
                }
                match download_bytes(&format!("{}{name}", scriptlets::UBO_WAR_BASE)) {
                    Ok(bytes) => {
                        if let Err(e) = store::write_atomic(&dir.join(&name), &bytes) {
                            let _ = tx.send(FilterEvent::Log(format!(
                                "Sumber daya redirect {name} gagal disimpan: {e}"
                            )));
                        }
                        if let Some(resource) =
                            scriptlets::redirect_resource(&name, aliases, &bytes)
                        {
                            resources.push(resource);
                        }
                    }
                    Err(e) => {
                        failures += 1;
                        let _ = tx.send(FilterEvent::Log(format!(
                            "Gagal mengunduh sumber daya redirect {name}: {e}"
                        )));
                    }
                }
            }
            if failures > 0 {
                let _ = tx.send(FilterEvent::Log(format!(
                    "Sumber daya redirect: {failures} berkas gagal diunduh, sisanya dipakai."
                )));
            }
            Ok(resources)
        })();
        match downloaded {
            Ok(resources) if valid(&resources) => {
                let _ = tx.send(FilterEvent::Log(format!(
                    "Sumber daya redirect uBlock Origin terunduh: {} sumber daya.",
                    resources.len()
                )));
                upsert_meta_raw(
                    metas,
                    def,
                    resources.len(),
                    &format!("{:?}", resources.len()),
                );
                result = Some(resources);
            }
            Ok(resources) => {
                let reason = format!("hasil unduhan hanya {} sumber daya", resources.len());
                let _ = tx.send(FilterEvent::Log(format!(
                    "Unduhan sumber daya redirect ditolak: {reason}."
                )));
                if valid(&existing) {
                    statuses[status_index].state = ListState::Stale(reason);
                    result = Some(existing);
                } else {
                    statuses[status_index].state = ListState::Failed(reason);
                }
            }
            Err(e) => {
                let _ = tx.send(FilterEvent::Log(format!(
                    "Gagal mengunduh sumber daya redirect uBlock Origin: {e}"
                )));
                if valid(&existing) {
                    statuses[status_index].state = ListState::Stale(e);
                    result = Some(existing);
                } else {
                    statuses[status_index].state = ListState::Failed(e);
                }
            }
        }
    } else {
        result = Some(existing);
    }
    let resources = result.unwrap_or_default();
    if !resources.is_empty() {
        statuses[status_index].note = format!("{} sumber daya", resources.len());
        statuses[status_index].updated_at = metas
            .iter()
            .find(|m| m.id == def.id)
            .map(|m| m.updated_at.clone())
            .filter(|s| !s.is_empty());
        if matches!(
            statuses[status_index].state,
            ListState::Unknown | ListState::Downloading
        ) {
            statuses[status_index].state = ListState::Active;
        }
    }
    let _ = tx.send(FilterEvent::Status(statuses.to_vec()));
    resources
}

/// Scriptlet kunci yang wajib ada, termasuk dependensi
/// bersama (arglist-parser/jsonpath dari berkas induk uBO)
/// dan scriptlet anti-adblock YouTube terkini. Bila salah
/// satu hilang, salinan dianggap tidak layak dan diunduh
/// ulang, bukan dipakai diam-diam (v0.1.1: dinding
/// anti-adblock YouTube lolos saat scriptlet kunci hilang).
const UBO_KEY_SCRIPTLETS: &[&str] = &[
    "json-prune.js",
    "set-constant.js",
    "safe-self.fn",
    "arglist-parser.fn",
    "jsonpath.fn",
    "trusted-edit-inbound-object.js",
    "json-prune-fetch-response.js",
    "trusted-replace-xhr-response.js",
];

fn missing_key_scriptlets(resources: &[Resource]) -> Vec<&'static str> {
    UBO_KEY_SCRIPTLETS
        .iter()
        .copied()
        .filter(|key| !resources.iter().any(|r| r.name == *key))
        .collect()
}

/// Scriptlet uBO hasil parse layak pakai: cukup banyak dan
/// semua scriptlet kunci anti-iklan YouTube ada.
fn ubo_resources_valid(resources: &[Resource]) -> bool {
    resources.len() >= 50 && missing_key_scriptlets(resources).is_empty()
}

/// Baca salinan lokal berkas scriptlet uBO bila ada.
fn read_ubo_files(ubo_dir: &Path) -> Option<Vec<(String, String)>> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(ubo_dir).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".js") {
            if let Ok(text) = std::fs::read_to_string(entry.path()) {
                files.push((name, text));
            }
        }
    }
    if files
        .iter()
        .any(|(n, _)| n == scriptlets::UBO_SCRIPTLETS_ENTRY)
    {
        files.sort_by(|a, b| a.0.cmp(&b.0));
        Some(files)
    } else {
        None
    }
}

/// Unduh berkas scriptlet uBO mengikuti graf import dari
/// `scriptlets.js`, simpan ke folder pengguna. URL sumber resmi:
/// raw.githubusercontent.com/gorhill/uBlock (master).
fn download_ubo_scriptlets(ubo_dir: &Path) -> Result<Vec<(String, String)>, String> {
    std::fs::create_dir_all(ubo_dir)
        .map_err(|e| format!("gagal membuat folder {}: {e}", ubo_dir.display()))?;
    let mut queue: Vec<String> = vec![scriptlets::UBO_SCRIPTLETS_ENTRY.to_string()];
    let mut visited: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut files: Vec<(String, String)> = Vec::new();
    while let Some(path) = queue.pop() {
        if !visited.insert(path.clone()) {
            continue;
        }
        if visited.len() > 64 {
            return Err("graf import scriptlet uBO terlalu besar".to_string());
        }
        let url = ubo_url_for(&path);
        let text = download_text(&url)?;
        let trimmed = text.trim_start();
        if trimmed.starts_with('<')
            || !(text.contains("registerScriptlet")
                || text.contains("builtinScriptlets")
                || text.contains("export "))
        {
            return Err(format!(
                "isi {path} tidak tampak seperti sumber scriptlet ({} byte, \
                 tanpa penanda registerScriptlet/builtinScriptlets/export)",
                text.len()
            ));
        }
        for spec in scriptlets::import_specifiers(&text) {
            queue.push(scriptlets::resolve_import(&path, &spec));
        }
        let local = ubo_dir.join(scriptlets::local_file_name(&path));
        store::write_atomic(&local, text.as_bytes())
            .map_err(|e| format!("gagal menyimpan {}: {e}", local.display()))?;
        files.push((scriptlets::local_file_name(&path), text));
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

/// URL unduhan untuk path relatif terhadap `src/js/resources/`.
fn ubo_url_for(path: &str) -> String {
    let mut base = scriptlets::UBO_SCRIPTLETS_BASE.to_string();
    let mut rest = path;
    while let Some(stripped) = rest.strip_prefix("../") {
        // Naik satu tingkat dari basis.
        let trimmed = base.trim_end_matches('/');
        base = match trimmed.rfind('/') {
            Some(pos) => format!("{}/", &trimmed[..pos]),
            None => base,
        };
        rest = stripped;
    }
    format!("{base}{rest}")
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
    upsert_meta_raw(metas, def, count_rules(text), text);
}

/// Metadata untuk sumber non-daftar (scriptlet): `count` adalah
/// jumlah sumber daya, `hash_source` teks untuk sidik jari SHA-256.
fn upsert_meta_raw(metas: &mut Vec<ListMeta>, def: &ListDef, count: usize, hash_source: &str) {
    let meta = ListMeta {
        id: def.id.to_string(),
        name: def.name.to_string(),
        url: def.url.to_string(),
        license: def.license.to_string(),
        updated_at: store::timestamp(),
        rule_count: count,
        sha256: sha256_hex(hash_source.as_bytes()),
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
    engine_from_rules_with_permissions(rules, PermissionMask::default())
}

#[cfg(test)]
pub fn engine_from_rules_with_permissions(rules: &str, permissions: PermissionMask) -> Engine {
    let mut filter_set = FilterSet::new(false);
    filter_set.add_filter_list(
        rules.to_string(),
        ParseOptions {
            permissions,
            ..ParseOptions::default()
        },
    );
    Engine::new_with_filter_set(filter_set)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared_with(rules: &str) -> AdblockShared {
        let shared = AdblockShared::new(true, Vec::new());
        shared.set_engine(engine_from_rules(rules), HashMap::new(), 0);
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
        shared.set_engine(engine_from_rules("||ads.example.com^\n"), HashMap::new(), 0);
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

    /// Uji live 3.1.1: berkas unduhan sungguhan ketiga daftar yang
    /// sempat ditolak (antiadblockfilters.txt, AdGuard 2.txt/3.txt)
    /// harus lolos validasi. Jalankan manual:
    /// `YUKISURF_LIVE_LISTS=/tmp/ys311 cargo test live_three -- --ignored --nocapture`
    /// dengan berkas bernama antiadblockfilters.txt, 2.txt, 3.txt.
    #[test]
    #[ignore]
    fn live_three_lists_without_trailing_newline_validate() {
        let dir = std::env::var("YUKISURF_LIVE_LISTS").expect("YUKISURF_LIVE_LISTS");
        for name in ["antiadblockfilters.txt", "2.txt", "3.txt"] {
            let path = std::path::Path::new(&dir).join(name);
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(!text.ends_with('\n'), "{name} ternyata berakhir newline");
            validate_filter_list(&text).unwrap_or_else(|e| panic!("{name} ditolak: {e}"));
            println!(
                "{name}: {} byte, {} aturan, lolos",
                text.len(),
                count_rules(&text)
            );
        }
    }

    fn rules_fixture(header: &str, eol: &str, trailing_eol: bool) -> String {
        let mut text = String::from(header);
        for i in 0..12 {
            text.push_str(&format!("||ads{i}.example.com^{eol}"));
        }
        if !trailing_eol {
            // Buang EOL terakhir: daftar sah tanpa newline akhir.
            while text.ends_with(['\n', '\r']) {
                text.pop();
            }
        }
        text
    }

    #[test]
    fn filter_list_without_trailing_newline_accepted() {
        // antiadblockfilters.txt: header ABP, berakhir komentar
        // penutup tanpa newline.
        let mut anti_adblock = rules_fixture(
            "[Adblock Plus 2.0]\n! Title: Adblock Warning Removal List\n\
             ! Checksum: abcdef\n",
            "\n",
            true,
        );
        anti_adblock.push_str("! *** antiadblockfilters.txt ***");
        assert!(
            validate_filter_list(&anti_adblock).is_ok(),
            "{anti_adblock:?}"
        );

        // AdGuard Base/Tracking: CRLF, baris aturan terakhir tanpa
        // newline.
        let adguard = rules_fixture(
            "! Title: AdGuard Base filter\n! Checksum: abcdef\n",
            "\r\n",
            false,
        );
        assert!(!adguard.ends_with('\n'));
        assert!(validate_filter_list(&adguard).is_ok());

        // LF biasa, aturan terakhir tanpa newline.
        let plain = rules_fixture("! Title: Contoh\n", "\n", false);
        assert!(validate_filter_list(&plain).is_ok());
    }

    #[test]
    fn filter_list_html_and_truncated_rejected() {
        let html = "<!DOCTYPE html>\n<html><body>404 Not Found</body></html>\n";
        let err = validate_filter_list(html).unwrap_err();
        assert!(err.contains("HTML"), "{err}");
        assert!(err.contains("byte"), "{err}");

        // Terpotong di tengah opsi aturan, tanpa newline akhir.
        let mut truncated = rules_fixture("! Title: Contoh\n", "\n", true);
        truncated.push_str("||ads.example.com^$third-par");
        let err = validate_filter_list(&truncated).unwrap_err();
        assert!(err.contains("terpotong"), "{err}");

        // Terpotong di tengah aturan kosmetik prosedural.
        let mut truncated = rules_fixture("! Title: Contoh\n", "\n", true);
        truncated.push_str("example.com##div:has-text(Iklan");
        assert!(validate_filter_list(&truncated).is_err());

        // Tanpa header daftar: JSON error berbaris banyak ditolak.
        let json = "{\n\"error\": \"not found\",\n\"code\": 404,\n\"a\": 1,\n\
                    \"b\": 2,\n\"c\": 3,\n\"d\": 4,\n\"e\": 5,\n\"f\": 6,\n\
                    \"g\": 7,\n\"h\": 8,\n\"i\": 9,\n\"j\": 10\n}\n";
        let err = validate_filter_list(json).unwrap_err();
        assert!(err.contains("header"), "{err}");

        // Header ada tapi aturan terlalu sedikit.
        let few = "! Title: Kecil\n||ads.example.com^\n";
        let err = validate_filter_list(few).unwrap_err();
        assert!(err.contains("minimum 10"), "{err}");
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

    /// Fixture scriptlet gaya uBO: json-prune + set-constant +
    /// trusted-set-cookie dengan dependensi safe-self.fn.
    fn scriptlet_fixture() -> (Vec<Resource>, HashMap<String, String>) {
        let files = vec![
            (
                "json-prune.js".to_string(),
                "export function jsonPrune(paths = '') { return safeSelf().prune(paths); }\n\
                 registerScriptlet(jsonPrune, {\n name: 'json-prune.js',\n\
                 dependencies: [safeSelf],\n});\n\
                 export function trustedSetCookie(name = '') { document.cookie = name; }\n\
                 registerScriptlet(trustedSetCookie, {\n name: 'trusted-set-cookie.js',\n\
                 requiresTrust: true,\n dependencies: [safeSelf],\n});\n"
                    .to_string(),
            ),
            (
                "safe-self.js".to_string(),
                "export function safeSelf() { return { prune: function(p) { return p; } }; }\n\
                 registerScriptlet(safeSelf, { name: 'safe-self.fn' });\n\
                 builtinScriptlets.push({\n name: 'set-constant.js',\n\
                 aliases: ['set'],\n fn: setConstant,\n\
                 dependencies: ['safe-self.fn'],\n});\n\
                 function setConstant(chain = '', value = '') { return chain; }\n"
                    .to_string(),
            ),
        ];
        let parsed = scriptlets::parse_ubo_scriptlets(&files);
        assert!(
            parsed.unresolved_deps.is_empty(),
            "{:?}",
            parsed.unresolved_deps
        );
        (parsed.resources, parsed.fn_names)
    }

    #[test]
    fn scriptlet_injection_youtube_rules() {
        let (resources, fn_names) = scriptlet_fixture();
        let rules = "music.youtube.com,www.youtube.com##+js(json-prune, adPlacements playerAds)\n\
                     music.youtube.com,www.youtube.com##+js(set, ytInitialPlayerResponse.adPlacements, undefined)\n\
                     www.youtube.com##+js(trusted-set-cookie, test, 1)\n";
        // Daftar tepercaya (gaya uBO): scriptlet tepercaya ikut.
        let mut engine = engine_from_rules_with_permissions(rules, scriptlets::TRUST_PERMISSION);
        let count = resources.len();
        engine.use_resources(resources.clone());
        let shared = AdblockShared::new(true, Vec::new());
        shared.set_engine(engine, fn_names.clone(), count);

        let cosmetic = shared
            .cosmetic("https://music.youtube.com/watch?v=x")
            .unwrap();
        assert!(
            cosmetic.script.contains("jsonPrune("),
            "{}",
            cosmetic.script
        );
        assert!(
            cosmetic.script.contains("setConstant("),
            "{}",
            cosmetic.script
        );
        // Dependensi safe-self.fn ikut terakit.
        assert!(cosmetic.script.contains("function safeSelf()"));
        let mut names = cosmetic.scriptlet_names.clone();
        names.sort();
        assert_eq!(
            names,
            vec!["json-prune.js".to_string(), "set-constant.js".to_string()]
        );

        let cosmetic = shared.cosmetic("https://www.youtube.com/").unwrap();
        assert!(cosmetic.script.contains("trustedSetCookie("));

        // Situs lain: tidak ada scriptlet.
        let cosmetic = shared.cosmetic("https://example.com/").unwrap();
        assert!(cosmetic.script.trim().is_empty());
        assert!(cosmetic.scriptlet_names.is_empty());

        // Whitelist mematikan injeksi sepenuhnya.
        let shared_wl = AdblockShared::new(true, vec!["youtube.com".to_string()]);
        let mut engine = engine_from_rules_with_permissions(rules, scriptlets::TRUST_PERMISSION);
        engine.use_resources(resources.clone());
        shared_wl.set_engine(engine, fn_names.clone(), count);
        assert!(shared_wl.cosmetic("https://music.youtube.com/").is_none());

        // Tanpa izin trust, scriptlet tepercaya tidak disuntik,
        // yang biasa tetap jalan.
        let mut engine = engine_from_rules(rules);
        engine.use_resources(resources);
        let shared_untrusted = AdblockShared::new(true, Vec::new());
        shared_untrusted.set_engine(engine, fn_names, count);
        let cosmetic = shared_untrusted
            .cosmetic("https://www.youtube.com/")
            .unwrap();
        assert!(cosmetic.script.contains("jsonPrune("));
        assert!(!cosmetic.script.contains("trustedSetCookie("));
    }

    #[test]
    fn ubo_key_scriptlets_wajib_lengkap() {
        let make = |names: &[&str]| -> Vec<Resource> {
            names
                .iter()
                .map(|name| Resource {
                    name: name.to_string(),
                    aliases: Vec::new(),
                    kind: adblock::resources::ResourceType::Mime(
                        adblock::resources::MimeType::ApplicationJavascript,
                    ),
                    content: String::new(),
                    dependencies: Vec::new(),
                    permission: PermissionMask::default(),
                })
                .collect()
        };
        // Salinan lama tanpa dependensi induk + scriptlet
        // anti-adblock terkini: tidak layak, disebut namanya.
        let old = make(&["json-prune.js", "set-constant.js", "safe-self.fn"]);
        assert!(!ubo_resources_valid(&old));
        let missing = missing_key_scriptlets(&old);
        assert!(missing.contains(&"arglist-parser.fn"));
        assert!(missing.contains(&"jsonpath.fn"));
        assert!(missing.contains(&"trusted-edit-inbound-object.js"));
        // Lengkap (ditambah pengisi sampai >= 50): layak.
        let mut names: Vec<String> = UBO_KEY_SCRIPTLETS.iter().map(|n| n.to_string()).collect();
        for i in 0..50 {
            names.push(format!("pengisi-{i}.js"));
        }
        let full = make(&names.iter().map(|n| n.as_str()).collect::<Vec<_>>());
        assert!(ubo_resources_valid(&full));
    }

    /// Verifikasi live dengan berkas sungguhan yang diunduh manual
    /// ke folder sementara (tidak jalan di CI):
    /// `YUKISURF_LIVE_DIR=/tmp/ys3 cargo test live_scriptlet -- --ignored --nocapture`
    /// Folder berisi `ubo/*.js`, `brave-resources.json`, dan daftar
    /// `filters.txt`/`privacy.txt`/`badware.txt`/`quick-fixes.txt`
    /// (+ daftar lain bila ada).
    #[test]
    #[ignore]
    fn live_scriptlet_resources() {
        let dir = std::env::var("YUKISURF_LIVE_DIR").expect("YUKISURF_LIVE_DIR");
        let dir = std::path::Path::new(&dir);
        let mut files = Vec::new();
        for entry in std::fs::read_dir(dir.join("ubo")).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".js") {
                files.push((name, std::fs::read_to_string(entry.path()).unwrap()));
            }
        }
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let parsed = scriptlets::parse_ubo_scriptlets(&files);
        println!(
            "uBO: {} berkas, {} sumber daya, {} dependensi tak teratasi: {:?}",
            files.len(),
            parsed.resources.len(),
            parsed.unresolved_deps.len(),
            parsed.unresolved_deps
        );
        assert!(ubo_resources_valid(&parsed.resources));

        let brave_text = std::fs::read_to_string(dir.join("brave-resources.json")).unwrap();
        let brave = scriptlets::parse_brave_resources(&brave_text).unwrap();
        println!("Brave: {} sumber daya", brave.len());

        let mut resources = parsed.resources;
        let names: std::collections::HashSet<String> =
            resources.iter().map(|r| r.name.clone()).collect();
        resources.extend(brave.into_iter().filter(|r| !names.contains(&r.name)));
        // Sumber daya redirect uBO (milestone 3.1).
        let redirect_dir = dir.join("redirect");
        if let Ok(manifest) = std::fs::read_to_string(redirect_dir.join("redirect-resources.js")) {
            let entries = scriptlets::parse_redirect_manifest(&manifest);
            let mut redirect_count = 0;
            for (name, aliases) in entries {
                if let Ok(bytes) = std::fs::read(redirect_dir.join(&name)) {
                    if let Some(resource) = scriptlets::redirect_resource(&name, aliases, &bytes) {
                        if !resources.iter().any(|r| r.name == resource.name) {
                            resources.push(resource);
                            redirect_count += 1;
                        }
                    }
                }
            }
            println!("Redirect uBO: {redirect_count} sumber daya");
        }
        println!("Total sumber daya: {}", resources.len());

        let mut filter_set = FilterSet::new(false);
        for (file, trusted) in [
            ("filters.txt", true),
            ("privacy.txt", true),
            ("badware.txt", true),
            ("quick-fixes.txt", true),
            ("easylist.txt", false),
            ("easyprivacy.txt", false),
            ("fanboy-annoyance.txt", false),
            ("abpindo.txt", false),
            // Milestone 3.1: daftar tambahan yang menyala bawaan.
            ("annoyances-others.txt", true),
            ("annoyances-cookies.txt", true),
            ("antiadblockfilters.txt", false),
            // AdGuard (bawaan mati) tetap diuji kompilasinya.
            ("adguard-base.txt", false),
            ("adguard-tracking.txt", false),
        ] {
            if let Ok(text) = std::fs::read_to_string(dir.join(file)) {
                println!("{file}: {} aturan", count_rules(&text));
                filter_set.add_filter_list(
                    text,
                    ParseOptions {
                        permissions: if trusted {
                            scriptlets::TRUST_PERMISSION
                        } else {
                            PermissionMask::default()
                        },
                        ..ParseOptions::default()
                    },
                );
            }
        }
        let mut engine = Engine::new_with_filter_set(filter_set);
        let count = resources.len();
        engine.use_resources(resources);
        let shared = AdblockShared::new(true, Vec::new());
        shared.set_engine(engine, parsed.fn_names, count);

        for url in [
            "https://music.youtube.com/watch?v=x",
            "https://www.youtube.com/watch?v=x",
            "https://open.spotify.com/track/x",
            "https://github.com/GedeBayu/yukisurf",
            "https://indiatimes.com/",
            "https://sport1.de/",
        ] {
            let cosmetic = shared.cosmetic(url).unwrap();
            println!(
                "{url}: {} scriptlet {:?}, script {} byte, css {} byte, prosedural {}",
                cosmetic.scriptlet_names.len(),
                cosmetic.scriptlet_names,
                cosmetic.script.len(),
                cosmetic.css.len(),
                cosmetic.procedural.len()
            );
            if !cosmetic.procedural.is_empty() {
                let proc_dump = dir.join(format!(
                    "procedural-{}.js",
                    url.split('/').nth(2).unwrap_or("page")
                ));
                std::fs::write(
                    &proc_dump,
                    procedural_script(&host_of(url), &cosmetic.procedural),
                )
                .unwrap();
            }
            let dump = dir.join(format!(
                "assembled-{}.js",
                url.split('/').nth(2).unwrap_or("page")
            ));
            std::fs::write(&dump, &cosmetic.script).unwrap();
            if url.contains("youtube") {
                assert!(
                    cosmetic
                        .scriptlet_names
                        .iter()
                        .any(|n| n == "json-prune.js"),
                    "{url} tanpa json-prune: {:?}",
                    cosmetic.scriptlet_names
                );
                assert!(cosmetic.script.contains("adPlacements"));
                for key in [
                    "trusted-edit-inbound-object.js",
                    "json-prune-fetch-response.js",
                    "trusted-replace-xhr-response.js",
                ] {
                    assert!(
                        cosmetic.scriptlet_names.iter().any(|n| n == key),
                        "{url} tanpa {key}: {:?}",
                        cosmetic.scriptlet_names
                    );
                }
            }
        }

        // Situs penting pengguna tidak boleh rusak.
        for (url, source) in [
            (
                "https://www.youtube.com/youtubei/v1/player",
                "https://www.youtube.com/watch?v=x",
            ),
            (
                "https://open.spotify.com/api/token",
                "https://open.spotify.com/",
            ),
            (
                "https://github.githubassets.com/assets/app.js",
                "https://github.com/",
            ),
            (
                "https://discord.com/api/v9/users/@me",
                "https://discord.com/channels/@me",
            ),
        ] {
            let decision = shared.check(url, source, "xmlhttprequest", "get");
            println!("esensial {url}: {}", decision_name(&decision));
            assert!(
                matches!(decision, Decision::Allow | Decision::Rewrite(_)),
                "endpoint esensial terblokir: {url}"
            );
        }
        // Probe $redirect dari aturan sungguhan (diisi berkas
        // redirect-probes.txt: url<TAB>source<TAB>type per baris).
        if let Ok(probes) = std::fs::read_to_string(dir.join("redirect-probes.txt")) {
            let mut redirects = 0;
            for line in probes.lines() {
                let parts: Vec<&str> = line.split('\t').collect();
                if parts.len() != 3 {
                    continue;
                }
                let decision = shared.check(parts[0], parts[1], parts[2], "get");
                println!("probe {}: {}", parts[0], decision_name(&decision));
                if matches!(decision, Decision::Redirect { .. }) {
                    redirects += 1;
                }
            }
            println!("redirect jinak terakit: {redirects}");
            assert!(redirects > 0, "tidak ada $redirect yang terakit");
        }
        let india = shared.cosmetic("https://mercenaryenrollment.com/").unwrap();
        println!("mercenaryenrollment prosedural: {}", india.procedural.len());
        assert!(
            !india.procedural.is_empty(),
            "filter prosedural harus terakit"
        );
        std::fs::write(
            dir.join("procedural-mercenaryenrollment.com.js"),
            procedural_script("mercenaryenrollment.com", &india.procedural),
        )
        .unwrap();
        // Prosedural untuk situs contoh Indonesia.
        let detik = shared.cosmetic("https://www.detik.com/").unwrap();
        println!(
            "detik.com: css {} byte, prosedural {}",
            detik.css.len(),
            detik.procedural.len()
        );
        if !detik.procedural.is_empty() {
            std::fs::write(
                dir.join("procedural-www.detik.com.js"),
                procedural_script("www.detik.com", &detik.procedural),
            )
            .unwrap();
        }
    }

    #[cfg(test)]
    fn decision_name(decision: &Decision) -> String {
        match decision {
            Decision::Allow => "allow".to_string(),
            Decision::Block => "block".to_string(),
            Decision::Rewrite(url) => format!("rewrite {url}"),
            Decision::Redirect { content_type, body } => {
                format!("redirect {content_type} {} byte", body.len())
            }
        }
    }

    #[test]
    fn default_disabled_lists_match_config() {
        let config = store::Config::default();
        for def in LISTS {
            assert_eq!(
                config.disabled_lists.iter().any(|id| id == def.id),
                !def.default_enabled,
                "{}",
                def.id
            );
        }
        // Scriptlet tepercaya hanya daftar uBO.
        for def in LISTS.iter().filter(|d| !d.id.starts_with("ubo-")) {
            assert!(!def.id.starts_with("ubo-"));
        }
    }

    #[test]
    fn tracking_params_stripped() {
        assert_eq!(
            strip_tracking_params("https://detik.com/a?utm_source=x&id=3&fbclid=abc#top")
                .as_deref(),
            Some("https://detik.com/a?id=3#top")
        );
        assert_eq!(
            strip_tracking_params("https://x.com/?gclid=1").as_deref(),
            Some("https://x.com/")
        );
        assert_eq!(strip_tracking_params("https://x.com/?id=3&q=halo"), None);
        assert_eq!(strip_tracking_params("https://x.com/tanpa-query"), None);
        // Parameter fungsional YouTube tidak disentuh.
        assert_eq!(
            strip_tracking_params("https://www.youtube.com/watch?v=abc&t=30"),
            None
        );
    }

    #[test]
    fn redirect_data_uri_decoded() {
        // "noop" base64 = bm9vcA==
        let (mime, body) = decode_data_uri("data:application/javascript;base64,bm9vcA==").unwrap();
        assert_eq!(mime, "application/javascript");
        assert_eq!(body, b"noop");
        let (mime, body) = decode_data_uri("data:image/gif;base64,R0lGODlh").unwrap();
        assert_eq!(mime, "image/gif");
        assert_eq!(&body[..4], b"GIF8");
        assert!(decode_data_uri("https://example.com/x.js").is_none());
        assert_eq!(base64_decode("").unwrap(), Vec::<u8>::new());
        assert!(base64_decode("!!!").is_none());
    }

    #[test]
    fn redirect_rule_serves_neutered_resource() {
        let mut engine = engine_from_rules(
            "||ads.example.com/*.js$redirect=noop.js
",
        );
        engine.use_resources(vec![Resource {
            name: "noop.js".to_string(),
            aliases: Vec::new(),
            kind: adblock::resources::ResourceType::Mime(
                adblock::resources::MimeType::ApplicationJavascript,
            ),
            // Isi sumber daya disimpan base64 oleh adblock-rust.
            content: "KGZ1bmN0aW9uKCl7fSkoKTs=".to_string(),
            dependencies: Vec::new(),
            permission: PermissionMask::default(),
        }]);
        let shared = AdblockShared::new(true, Vec::new());
        shared.set_engine(engine, HashMap::new(), 1);
        match shared.check(
            "https://ads.example.com/banner.js",
            "https://detik.com/",
            "script",
            "get",
        ) {
            Decision::Redirect { content_type, body } => {
                assert!(content_type.contains("javascript"));
                assert_eq!(body, b"(function(){})();");
            }
            _ => panic!("harusnya redirect jinak, bukan blokir kosong"),
        }
    }

    #[test]
    fn custom_rule_validation() {
        assert!(validate_custom_rule("||ads.example.com^").is_ok());
        assert!(validate_custom_rule("detik.com##.iklan").is_ok());
        assert!(validate_custom_rule("@@||detik.com^$generichide").is_ok());
        assert!(validate_custom_rule("").is_err());
        assert!(validate_custom_rule("! komentar").is_err());
        assert!(validate_custom_rule("[Adblock Plus 2.0]").is_err());
    }

    #[test]
    fn blocked_log_merges_repeats() {
        let mut log = BlockedLog::default();
        let key = blocked_log_key(
            "www.youtube.com",
            "https://www.youtube.com/api/stats/qoe?fmt=399&cpn=a",
            "xmlhttprequest",
        );
        let key2 = blocked_log_key(
            "www.youtube.com",
            "https://www.youtube.com/api/stats/qoe?fmt=140&cpn=b",
            "xmlhttprequest",
        );
        assert_eq!(key, key2);
        log.push(&key, "baris qoe".to_string(), 300);
        log.push(&key2, "baris qoe lain".to_string(), 300);
        log.push(&key, "baris qoe lagi".to_string(), 300);
        assert_eq!(log.lines.len(), 1);
        assert_eq!(log.lines[0], "baris qoe (×3)");
        log.push("lain", "baris lain".to_string(), 300);
        assert_eq!(log.lines.len(), 2);
        log.clear();
        assert!(log.lines.is_empty());
    }

    #[test]
    fn filter_auto_update_schedule() {
        assert!(filter_update_due(0, 1_000_000));
        assert!(!filter_update_due(1_000_000, 1_000_000 + 3600));
        assert!(filter_update_due(1_000_000, 1_000_000 + 24 * 3600));
    }

    #[test]
    fn picker_selector_stability() {
        assert!(is_stable_token("ad-banner"));
        assert!(is_stable_token("promo_box"));
        assert!(is_stable_token("banner2"));
        assert!(!is_stable_token("a1b2c3d4e5"));
        assert!(!is_stable_token("x"));
        let node = PickerNode {
            tag: "DIV".to_string(),
            id: "iklan-utama".to_string(),
            classes: vec!["a1b2c3d4".to_string()],
            nth: 2,
        };
        assert_eq!(build_picker_selector(&node, &[]), "#iklan-utama");
        let node2 = PickerNode {
            tag: "div".to_string(),
            id: "a1b2c3d4e5f6".to_string(),
            classes: vec!["ad-slot".to_string(), "z9y8x7w6".to_string()],
            nth: 3,
        };
        let ancestors = vec![PickerNode {
            tag: "section".to_string(),
            id: "konten".to_string(),
            classes: Vec::new(),
            nth: 1,
        }];
        assert_eq!(
            build_picker_selector(&node2, &ancestors),
            "#konten > div.ad-slot:nth-of-type(3)"
        );
    }

    #[test]
    fn permission_decision_and_cookie_strip() {
        let shared = AdblockShared::new(true, Vec::new());
        shared.set_site_permissions(vec![("detik.com".to_string(), 2, true)]);
        assert_eq!(shared.permission_decision("www.detik.com", 2), Some(true));
        assert_eq!(shared.permission_decision("www.detik.com", 1), None);
        assert_eq!(shared.permission_decision("kompas.com", 2), None);
        // Cookie pihak ketiga: mati secara bawaan.
        assert!(
            !shared.should_strip_cookies("https://tracker.example.net/p.gif", "https://detik.com/")
        );
        shared.set_privacy(true, true);
        assert!(
            shared.should_strip_cookies("https://tracker.example.net/p.gif", "https://detik.com/")
        );
        assert!(!shared.should_strip_cookies("https://www.detik.com/img.png", "https://detik.com/"));
    }

    #[test]
    fn procedural_filters_collected() {
        let shared = shared_with("detik.com##div:has-text(Iklan)\ndetik.com##.promo:remove()\n");
        let cosmetic = shared.cosmetic("https://www.detik.com/").unwrap();
        assert!(
            !cosmetic.procedural.is_empty(),
            "filter prosedural harus terkumpul: css={}",
            cosmetic.css
        );
    }
    #[test]
    fn popup_policy_table() {
        // Kendaraan popunder: diblokir walau hasil klik.
        for url in [
            "about:blank",
            "about:srcdoc",
            "data:text/html,<script>1</script>",
            "javascript:window.open()",
            "blob:https://youtube.com/abc",
            "",
        ] {
            assert!(
                popup_policy(url, true, true, false, false).is_some(),
                "{url}"
            );
        }
        // Popup https tanpa klik: diblokir.
        assert!(popup_policy("https://shopee.co.id/", false, true, false, false).is_some());
        // Klik pengguna ke https: boleh (tautan/OAuth/bayar),
        // termasuk Shopee yang memang diklik sendiri.
        assert!(popup_policy("https://shopee.co.id/", true, true, false, false).is_none());
        // Aturan $popup mengalahkan klik.
        assert!(popup_policy("https://ads.example.com/", true, true, false, true).is_some());
        // Toggle mati / situs whitelist: bebas semua.
        assert!(popup_policy("about:blank", false, false, false, true).is_none());
        assert!(popup_policy("about:blank", false, true, true, true).is_none());
    }

    #[test]
    fn popup_rule_engine() {
        let shared = shared_with(
            "||popads.example.com^$popup\n@@||popads.example.com/ok^$popup\n||plain.example.com^\n",
        );
        let src = "https://www.youtube.com/watch?v=x";
        // $popup cocok walau hasil klik.
        assert!(shared
            .check_popup("https://popads.example.com/land", src, true)
            .is_some());
        // Pengecualian $popup dihormati.
        assert!(shared
            .check_popup("https://popads.example.com/ok", src, true)
            .is_none());
        // Aturan jaringan tanpa tipe tidak memblokir popup
        // (semantik adblock-rust/uBO), hanya $popup/$all.
        assert!(shared
            .check_popup("https://plain.example.com/", src, true)
            .is_none());
        // about:blank dari YouTube: diblokir di sumber, jadi
        // tidak pernah sempat diarahkan ke Shopee.
        assert!(shared.check_popup("about:blank", src, true).is_some());
        // Whitelist situs sumber membebaskan.
        let shared = AdblockShared::new(true, vec!["youtube.com".to_string()]);
        assert!(shared.check_popup("about:blank", src, false).is_none());
    }

    #[test]
    fn popup_navigation_guard() {
        // Rantai perantara -> Shopee tanpa klik: tutup.
        assert!(popup_navigation_blocked(
            "www.youtube.com",
            "ads.example.net",
            "https://shopee.co.id/affiliate",
            false,
            false,
            2
        ));
        // Awal kosong (about) -> Shopee: tutup.
        assert!(popup_navigation_blocked(
            "www.youtube.com",
            "",
            "https://shopee.co.id/",
            false,
            false,
            1
        ));
        // Callback OAuth balik ke host pembuka: boleh.
        assert!(!popup_navigation_blocked(
            "www.detik.com",
            "accounts.google.com",
            "https://www.detik.com/auth/callback",
            false,
            false,
            5
        ));
        // Gerbang masuk lanjut ke domain ketiga: boleh.
        assert!(!popup_navigation_blocked(
            "www.detik.com",
            "accounts.google.com",
            "https://www.youtube.com/",
            false,
            false,
            5
        ));
        // Klik pengguna di dalam popup / sudah interaksi /
        // lewat 60 detik / host sama: boleh.
        assert!(!popup_navigation_blocked(
            "www.youtube.com",
            "ads.example.net",
            "https://shopee.co.id/",
            true,
            false,
            2
        ));
        assert!(!popup_navigation_blocked(
            "www.youtube.com",
            "ads.example.net",
            "https://shopee.co.id/",
            false,
            true,
            2
        ));
        assert!(!popup_navigation_blocked(
            "www.youtube.com",
            "ads.example.net",
            "https://shopee.co.id/",
            false,
            false,
            61
        ));
        assert!(!popup_navigation_blocked(
            "www.youtube.com",
            "shopee.co.id",
            "https://shopee.co.id/produk",
            false,
            false,
            2
        ));
    }
}
