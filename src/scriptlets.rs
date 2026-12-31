//! Sumber daya scriptlet untuk adblock (milestone 3).
//!
//! Aturan `##+js(...)` di daftar filter hanya bekerja bila mesin
//! adblock-rust diberi `Resource` scriptlet lewat
//! `Engine::use_resources`; `url_cosmetic_resources().injected_script`
//! lalu berisi dependensi + invokasi yang siap disuntik sejak dokumen
//! dibuat. Sumber dayanya TIDAK dibundel di repo/rilis (lisensi):
//!
//! - Scriptlet uBlock Origin (GPL-3.0): berkas sumber ES module di
//!   `src/js/resources/` repo gorhill/uBlock diunduh apa adanya,
//!   lalu di-parse di sini menjadi `Resource` (nama, alias,
//!   dependensi, requiresTrust). Format barunya berupa
//!   `registerScriptlet(fn, {...})` / `builtinScriptlets.push({...})`
//!   dengan deklarasi fungsi di berkas yang sama atau berkas
//!   tetangga; `resource_assembler` bawaan crate hanya mendukung
//!   format lama, jadi parser kecil ini yang menjembatani.
//! - Sumber daya kustom Brave (MPL-2.0): `dist/resources.json` repo
//!   brave/adblock-resources, sudah dalam format `Resource`
//!   adblock-rust persis.
//!
//! Keduanya diunduh dari sumber resminya saat pertama jalan (dan
//! saat pengguna menekan "Perbarui daftar filter") ke folder
//! `filters/scriptlets/` pengguna. Gagal unduh tidak mematikan
//! adblock jaringan/kosmetik; kegagalannya tercatat dan tampil di
//! Pengaturan.

use std::collections::{HashMap, HashSet};

use adblock::resources::{MimeType, PermissionMask, Resource, ResourceType};

/// Bit izin untuk scriptlet `requiresTrust` uBlock Origin. Hanya
/// daftar uBlock Origin yang diberi izin ini saat parsing (lihat
/// `adblock::prepare`); daftar lain tidak bisa menyuntik scriptlet
/// tepercaya seperti `trusted-set-cookie`.
pub const TRUST_PERMISSION: PermissionMask = PermissionMask::from_bits(0b0000_0001);

/// Basis URL berkas sumber scriptlet uBlock Origin. Berkas awal
/// `scriptlets.js`; sisanya ditemukan mengikuti graf import-nya.
pub const UBO_SCRIPTLETS_BASE: &str =
    "https://raw.githubusercontent.com/gorhill/uBlock/master/src/js/resources/";
pub const UBO_SCRIPTLETS_ENTRY: &str = "scriptlets.js";
pub const UBO_SCRIPTLETS_LICENSE: &str = "GPL-3.0";
pub const UBO_SCRIPTLETS_ATTRIBUTION: &str = "uBlock Origin scriptlets — github.com/gorhill/uBlock";

/// Sumber daya kustom Brave, format Resource adblock-rust.
pub const BRAVE_RESOURCES_URL: &str =
    "https://raw.githubusercontent.com/brave/adblock-resources/master/dist/resources.json";
pub const BRAVE_RESOURCES_LICENSE: &str = "MPL-2.0";
pub const BRAVE_RESOURCES_ATTRIBUTION: &str =
    "Brave adblock-resources — github.com/brave/adblock-resources";

/// Hasil parse sumber scriptlet uBlock Origin.
pub struct ParsedScriptlets {
    pub resources: Vec<Resource>,
    /// Nama fungsi JS -> nama sumber daya, untuk diagnostik log
    /// (invokasi di script terakit memakai nama fungsi).
    pub fn_names: HashMap<String, String>,
    /// Dependensi yang tidak ketemu sumber dayanya (diagnostik).
    pub unresolved_deps: Vec<String>,
}

/// Specifier import relatif (`./x.js`, `../x.js`) dalam satu berkas
/// ES module, untuk mengikuti graf import dari `scriptlets.js`.
pub fn import_specifiers(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let spec = if let Some(rest) = line.strip_prefix("import ") {
            // import './x.js';  atau  import {..} from './x.js';
            rest.split("from ")
                .last()
                .and_then(|s| s.trim().strip_prefix('\''))
                .and_then(|s| s.split('\'').next())
        } else if line.starts_with("} from '") {
            line.split('\'').nth(1)
        } else {
            None
        };
        if let Some(spec) = spec {
            if (spec.starts_with("./") || spec.starts_with("../")) && spec.ends_with(".js") {
                out.push(spec.to_string());
            }
        }
    }
    out
}

/// Selesaikan specifier import relatif terhadap direktori berkas
/// pengimpor (relatif terhadap `src/js/resources/`). Mengembalikan
/// path relatif terhadap direktori yang sama, mis. `../jsonpath.js`
/// dari `shared.js` tetap `../jsonpath.js`, dan `./utils.js` dari
/// `../jsonpath.js` menjadi `../utils.js` bila ada.
pub fn resolve_import(importer: &str, spec: &str) -> String {
    let mut parts: Vec<&str> = importer.split('/').collect();
    parts.pop(); // buang nama berkas pengimpor
    for segment in spec.split('/') {
        match segment {
            "." | "" => {}
            ".." => {
                if parts.last() == Some(&"..") || parts.is_empty() {
                    parts.push("..");
                } else {
                    parts.pop();
                }
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

/// Nama berkas aman untuk disimpan lokal dari path relatif
/// (`../jsonpath.js` -> `jsonpath.js`; nama berkas uBO unik).
pub fn local_file_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

/// Parse kumpulan berkas sumber scriptlet uBO menjadi Resource.
/// `files` adalah (nama berkas, isi). Berkas yang tidak dikenali
/// formatnya dilewati; pemanggil memvalidasi jumlah + scriptlet
/// kunci (json-prune, set-constant) sebelum memakai hasilnya.
pub fn parse_ubo_scriptlets(files: &[(String, String)]) -> ParsedScriptlets {
    // Deklarasi fungsi/kelas tingkat atas dari semua berkas:
    // nama identifier -> teks sumber deklarasinya.
    let mut declarations: HashMap<String, String> = HashMap::new();
    // Alias `const Nama = IdentifierLain;` (shared.js).
    let mut aliases_const: HashMap<String, String> = HashMap::new();
    for (_, text) in files {
        for (name, source) in top_level_declarations(text) {
            declarations.entry(name).or_insert(source);
        }
        for (name, target) in const_aliases(text) {
            aliases_const.entry(name).or_insert(target);
        }
    }

    // Registrasi scriptlet dari semua berkas.
    struct Registration {
        ident: String,
        name: String,
        aliases: Vec<String>,
        deps: Vec<String>, // identifier atau nama sumber daya
        requires_trust: bool,
    }
    let mut registrations: Vec<Registration> = Vec::new();
    for (_, text) in files {
        for reg in registrations_in(text) {
            registrations.push(Registration {
                ident: reg.ident,
                name: reg.name,
                aliases: reg.aliases,
                deps: reg.deps,
                requires_trust: reg.requires_trust,
            });
        }
    }

    // Identifier fungsi -> nama sumber daya terdaftar.
    let mut ident_to_name: HashMap<String, String> = HashMap::new();
    for reg in &registrations {
        ident_to_name
            .entry(reg.ident.clone())
            .or_insert_with(|| reg.name.clone());
    }

    let mut resources: Vec<Resource> = Vec::new();
    let mut seen_names: HashSet<String> = HashSet::new();
    let mut fn_names: HashMap<String, String> = HashMap::new();
    let mut unresolved: Vec<String> = Vec::new();

    for reg in &registrations {
        if !seen_names.insert(reg.name.clone()) {
            continue;
        }
        // Sumber deklarasi: langsung, atau lewat alias const.
        let source = declarations.get(&reg.ident).cloned().or_else(|| {
            aliases_const
                .get(&reg.ident)
                .and_then(|target| declarations.get(target).cloned())
        });
        let Some(source) = source else {
            unresolved.push(format!(
                "{} (fungsi {} tidak ditemukan)",
                reg.name, reg.ident
            ));
            continue;
        };
        fn_names.insert(reg.ident.clone(), reg.name.clone());

        let mut dependencies: Vec<String> = Vec::new();
        for dep in &reg.deps {
            let resolved = if dep.ends_with(".fn") || dep.ends_with(".js") {
                Some(dep.clone())
            } else {
                ident_to_name.get(dep).cloned()
            };
            match resolved {
                Some(name) => {
                    if !dependencies.contains(&name) {
                        dependencies.push(name);
                    }
                }
                None => unresolved.push(format!("{} -> {}", reg.name, dep)),
            }
        }

        let kind = if reg.name.ends_with(".fn") {
            ResourceType::Mime(MimeType::FnJavascript)
        } else {
            ResourceType::Mime(MimeType::ApplicationJavascript)
        };
        // Alias tanpa ekstensi (mis. 'set') juga didaftarkan dengan
        // '.js', karena mesin mencari scriptlet sebagai 'set.js'.
        let mut aliases = reg.aliases.clone();
        for alias in &reg.aliases {
            if !alias.ends_with(".js") && !alias.ends_with(".fn") {
                let with_js = format!("{alias}.js");
                if !aliases.contains(&with_js) {
                    aliases.push(with_js);
                }
            }
        }
        resources.push(Resource {
            name: reg.name.clone(),
            aliases,
            kind,
            content: base64_encode(source.as_bytes()),
            dependencies,
            permission: if reg.requires_trust {
                TRUST_PERMISSION
            } else {
                PermissionMask::default()
            },
        });
    }

    ParsedScriptlets {
        resources,
        fn_names,
        unresolved_deps: unresolved,
    }
}

/// Bungkus script scriptlet terakit dengan cek host + marker
/// per host (v0.1.1): script untuk satu situs tidak pernah
/// berjalan di situs lain, dan injeksi jaminan lewat
/// ExecuteScript sesudah navigasi selesai tidak menggandakan
/// scriptlet yang sudah jalan sejak dokumen dibuat (marker
/// sama = lewati). SPA pindah host (youtube -> music.youtube)
/// marker beda, jadi scriptlet host baru tetap disuntik.
///
/// `scriptletGlobals` WAJIB didefinisikan di sini: scriptlet uBO
/// mengharapkannya dari penyuntik (uBO mengisinya dengan bcSecret/
/// warOrigin/logLevel). Tanpa itu, pemanggil pertama `safeSelf()`
/// melempar ReferenceError dan invokasi pertamanya mati — di
/// YouTube itu json-prune utama `playerResponse.adPlacements...`
/// (terbukti di Node VM 2026-12-31: 36 invokasi, yang pertama
/// gagal, sisanya jalan karena safeSelf.safe sudah ter-cache;
/// prevent-xhr juga mati membaca warOrigin). Objek kosong cukup:
/// bcSecret/warOrigin undefined = jalur tanpa logger/WAR, persis
/// perilaku uBO saat logger tertutup.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn wrap_scriptlet_script(host: &str, script: &str) -> String {
    let host_json = serde_json::to_string(host).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        "(function(){{try{{var h={host_json};var loc=location.hostname.toLowerCase();\
         if(loc!==h&&!loc.endsWith('.'+h))return;\
         if(window.__yukisurfScriptlets===h)return;\
         window.__yukisurfScriptlets=h;}}catch(e){{return;}}\
         var scriptletGlobals={{}};\
         {script}\n}})();"
    )
}

/// Parse `dist/resources.json` Brave (array Resource adblock-rust).
pub fn parse_brave_resources(text: &str) -> Result<Vec<Resource>, String> {
    let resources: Vec<Resource> =
        serde_json::from_str(text).map_err(|e| format!("resources.json tidak terbaca: {e}"))?;
    if resources.len() < 10 {
        return Err(format!(
            "resources.json hanya berisi {} sumber daya",
            resources.len()
        ));
    }
    Ok(resources)
}

/// Nama scriptlet yang benar-benar diinvokasi dalam script terakit
/// `injected_script`, untuk log diagnostik. Invokasi fungsi bernama
/// dipetakan kembali ke nama sumber dayanya; invokasi template
/// (sumber daya Brave) dihitung tanpa nama.
pub fn invoked_scriptlet_names(
    injected_script: &str,
    fn_names: &HashMap<String, String>,
) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut lines = injected_script.lines().peekable();
    while let Some(line) = lines.next() {
        if line.trim() != "try {" {
            continue;
        }
        // Baris pertama setelah "try {" adalah awal invokasi.
        let Some(first) = lines.next() else { break };
        let first = first.trim();
        let ident: String = first
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$')
            .collect();
        let rest = &first[ident.len()..];
        if !ident.is_empty() && rest.starts_with('(') {
            let name = fn_names.get(&ident).cloned().unwrap_or(ident);
            if !names.contains(&name) {
                names.push(name);
            }
        } else {
            // Template/IIFE tanpa nama fungsi yang jelas.
            let label = "scriptlet".to_string();
            if !names.contains(&label) {
                names.push(label);
            }
        }
    }
    names
}

/// Base64 standar (tanpa dependensi tambahan; isi Resource memang
/// harus base64 menurut format adblock-rust).
pub fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0] as u32,
            *chunk.get(1).unwrap_or(&0) as u32,
            *chunk.get(2).unwrap_or(&0) as u32,
        ];
        let n = (b[0] << 16) | (b[1] << 8) | b[2];
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

// ---------------------------------------------------------------------
// Pemindai JS kecil: cukup untuk format sumber scriptlet uBO.
// Menangani string, template literal (termasuk ${...}), komentar,
// dan literal regex (heuristik karakter signifikan sebelumnya).
// ---------------------------------------------------------------------

fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c == b'$'
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}

/// Lewati string/komentar/regex mulai di `i` bila ada; kembalikan
/// indeks sesudahnya, atau None bila `i` bukan awal ketiganya.
/// `prev_significant` adalah byte signifikan terakhir sebelum `i`
/// (untuk membedakan regex dari pembagian).
fn skip_literal(bytes: &[u8], i: usize, prev_significant: u8, prev_word: &str) -> Option<usize> {
    match bytes[i] {
        b'\'' | b'"' => Some(skip_quoted(bytes, i, bytes[i])),
        b'`' => Some(skip_template(bytes, i)),
        b'/' if bytes.get(i + 1) == Some(&b'/') => {
            let mut j = i + 2;
            while j < bytes.len() && bytes[j] != b'\n' {
                j += 1;
            }
            Some(j)
        }
        b'/' if bytes.get(i + 1) == Some(&b'*') => {
            let mut j = i + 2;
            while j + 1 < bytes.len() && !(bytes[j] == b'*' && bytes[j + 1] == b'/') {
                j += 1;
            }
            Some((j + 2).min(bytes.len()))
        }
        b'/' if regex_allowed(prev_significant, prev_word) => Some(skip_regex(bytes, i)),
        _ => None,
    }
}

fn regex_allowed(prev: u8, prev_word: &str) -> bool {
    // Setelah identifier/angka/)/]/} garis miring adalah pembagian;
    // di posisi lain hampir selalu awal regex. Kata kunci seperti
    // `return` juga membuka regex meski bentuknya identifier.
    if matches!(
        prev_word,
        "return"
            | "typeof"
            | "case"
            | "in"
            | "of"
            | "new"
            | "delete"
            | "void"
            | "instanceof"
            | "yield"
            | "await"
            | "else"
            | "do"
    ) {
        return true;
    }
    !(is_ident(prev) || prev == b')' || prev == b']' || prev == b'}')
}

fn skip_quoted(bytes: &[u8], i: usize, quote: u8) -> usize {
    let mut j = i + 1;
    while j < bytes.len() {
        match bytes[j] {
            b'\\' => j += 2,
            c if c == quote => return j + 1,
            b'\n' => return j,
            _ => j += 1,
        }
    }
    bytes.len()
}

fn skip_template(bytes: &[u8], i: usize) -> usize {
    let mut j = i + 1;
    while j < bytes.len() {
        match bytes[j] {
            b'\\' => j += 2,
            b'`' => return j + 1,
            b'$' if bytes.get(j + 1) == Some(&b'{') => {
                // Ekspresi di dalam ${...} adalah kode biasa.
                j = matching_brace(bytes, j + 1).unwrap_or(bytes.len());
            }
            _ => j += 1,
        }
    }
    bytes.len()
}

fn skip_regex(bytes: &[u8], i: usize) -> usize {
    let mut j = i + 1;
    let mut in_class = false;
    while j < bytes.len() {
        match bytes[j] {
            b'\\' => j += 2,
            b'[' => {
                in_class = true;
                j += 1;
            }
            b']' => {
                in_class = false;
                j += 1;
            }
            b'/' if !in_class => {
                j += 1;
                while j < bytes.len() && is_ident(bytes[j]) {
                    j += 1; // flag
                }
                return j;
            }
            b'\n' => return j,
            _ => j += 1,
        }
    }
    bytes.len()
}

/// Indeks sesudah `}` penutup untuk `{` di `open`.
fn matching_brace(bytes: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = open;
    let mut prev = b'{';
    let mut prev_word = String::new();
    while i < bytes.len() {
        if let Some(next) = skip_literal(bytes, i, prev, &prev_word) {
            prev = b'x'; // literal berperilaku seperti nilai
            prev_word.clear();
            i = next;
            continue;
        }
        match bytes[i] {
            b'{' => {
                depth += 1;
                prev = b'{';
                prev_word.clear();
                i += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
                prev = b'}';
                prev_word.clear();
                i += 1;
            }
            c if is_ident_start(c) => {
                let (word, after) = read_ident(bytes, i).unwrap();
                prev_word = word;
                prev = b'x';
                i = after;
            }
            c => {
                if !c.is_ascii_whitespace() {
                    prev = c;
                    prev_word.clear();
                }
                i += 1;
            }
        }
    }
    None
}

/// Baca identifier mulai di/ sesudah `i` (lewati spasi/komentar).
fn read_ident(bytes: &[u8], mut i: usize) -> Option<(String, usize)> {
    loop {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if bytes.get(i) == Some(&b'/') {
            if let Some(next) = skip_literal(bytes, i, b' ', "") {
                i = next;
                continue;
            }
        }
        break;
    }
    if i >= bytes.len() || !is_ident_start(bytes[i]) {
        return None;
    }
    let start = i;
    while i < bytes.len() && is_ident(bytes[i]) {
        i += 1;
    }
    Some((String::from_utf8_lossy(&bytes[start..i]).into_owned(), i))
}

/// Deklarasi `function nama(...) {...}` / `class Nama ... {...}`
/// tingkat atas (boleh diawali `export`/`async`).
fn top_level_declarations(text: &str) -> Vec<(String, String)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut depth = 0usize;
    let mut prev = b' ';
    let mut prev_word = String::new();
    while i < bytes.len() {
        if let Some(next) = skip_literal(bytes, i, prev, &prev_word) {
            prev = b'x';
            prev_word.clear();
            i = next;
            continue;
        }
        match bytes[i] {
            b'{' => {
                depth += 1;
                prev = b'{';
                prev_word.clear();
                i += 1;
            }
            b'}' => {
                depth = depth.saturating_sub(1);
                prev = b'}';
                prev_word.clear();
                i += 1;
            }
            c if is_ident_start(c) => {
                if depth > 0 {
                    // Di dalam badan: cukup lacak kata terakhir
                    // untuk heuristik regex.
                    let (word, after) = read_ident(bytes, i).unwrap();
                    prev_word = word;
                    prev = b'x';
                    i = after;
                    continue;
                }
                let (word, after) = read_ident(bytes, i).unwrap();
                if word == "function" || word == "class" {
                    if let Some((name, _)) = read_ident(bytes, after) {
                        // Cari '{' pembuka badan: untuk function
                        // lewati daftar parameter (boleh berisi
                        // default object), untuk class lewati
                        // klausa extends.
                        if let Some(open) = find_body_open(bytes, after) {
                            if let Some(end) = matching_brace(bytes, open) {
                                out.push((name, text[i..end].trim_end().to_string()));
                                i = end;
                                prev = b'}';
                                prev_word.clear();
                                continue;
                            }
                        }
                    }
                }
                prev_word = word;
                prev = b'x';
                i = after;
            }
            c => {
                if !c.is_ascii_whitespace() {
                    prev = c;
                    prev_word.clear();
                }
                i += 1;
            }
        }
    }
    out
}

/// `{` pembuka badan fungsi/kelas sesudah kata kunci + nama:
/// kurung parameter dan kurung siku harus seimbang dulu.
fn find_body_open(bytes: &[u8], mut i: usize) -> Option<usize> {
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut prev = b' ';
    let mut prev_word = String::new();
    while i < bytes.len() {
        if let Some(next) = skip_literal(bytes, i, prev, &prev_word) {
            prev = b'x';
            prev_word.clear();
            i = next;
            continue;
        }
        if is_ident_start(bytes[i]) {
            let (word, after) = read_ident(bytes, i).unwrap();
            prev_word = word;
            prev = b'x';
            i = after;
            continue;
        }
        match bytes[i] {
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            b'{' if paren == 0 && bracket == 0 => return Some(i),
            b';' if paren == 0 => return None,
            c if !c.is_ascii_whitespace() => prev = c,
            _ => {}
        }
        i += 1;
    }
    None
}

/// Alias `const Nama = IdentifierLain;` tingkat atas.
fn const_aliases(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some(rest) = line.strip_prefix("const ") else {
            continue;
        };
        let Some((name, target)) = rest.split_once('=') else {
            continue;
        };
        let name = name.trim();
        let target = target.trim().trim_end_matches(';').trim();
        if !name.is_empty()
            && name.bytes().all(is_ident)
            && !target.is_empty()
            && target.bytes().all(is_ident)
        {
            out.push((name.to_string(), target.to_string()));
        }
    }
    out
}

struct RawRegistration {
    ident: String,
    name: String,
    aliases: Vec<String>,
    deps: Vec<String>,
    requires_trust: bool,
}

/// Semua `registerScriptlet(fn, {...})` dan
/// `builtinScriptlets.push({...})` dalam satu berkas.
fn registrations_in(text: &str) -> Vec<RawRegistration> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    for marker in ["registerScriptlet(", "builtinScriptlets.push("] {
        let mut search_from = 0usize;
        while let Some(pos) = text[search_from..].find(marker) {
            let start = search_from + pos + marker.len();
            search_from = start;
            // Lewati baris import: sesudah '(' harus identifier
            // atau '{', bukan '}' / "from".
            let mut i = start;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let (ident, object_open) = if bytes.get(i) == Some(&b'{') {
                (String::new(), i)
            } else if let Some((ident, after)) = read_ident(bytes, i) {
                // Cari '{' objek sesudah koma.
                let mut j = after;
                while j < bytes.len() && bytes[j] != b'{' && bytes[j] != b';' {
                    j += 1;
                }
                if bytes.get(j) != Some(&b'{') {
                    continue;
                }
                (ident, j)
            } else {
                continue;
            };
            let Some(object_end) = matching_brace(bytes, object_open) else {
                continue;
            };
            let object = &text[object_open..object_end];
            let fields = object_fields(object);
            let Some(name) = fields.get("name").and_then(|v| string_value(v)) else {
                continue;
            };
            let ident = if ident.is_empty() {
                match fields.get("fn").and_then(|v| {
                    let v = v.trim();
                    if !v.is_empty() && v.bytes().all(is_ident) {
                        Some(v.to_string())
                    } else {
                        None
                    }
                }) {
                    Some(ident) => ident,
                    None => continue,
                }
            } else {
                ident
            };
            out.push(RawRegistration {
                ident,
                name,
                aliases: fields
                    .get("aliases")
                    .map(|v| array_items(v))
                    .unwrap_or_default(),
                deps: fields
                    .get("dependencies")
                    .map(|v| array_items(v))
                    .unwrap_or_default(),
                requires_trust: fields
                    .get("requiresTrust")
                    .map(|v| v.trim() == "true")
                    .unwrap_or(false),
            });
        }
    }
    out
}

/// Pasangan kunci:nilai tingkat atas dalam teks objek `{...}`.
fn object_fields(object: &str) -> HashMap<String, String> {
    let bytes = object.as_bytes();
    let mut fields = HashMap::new();
    // Isi di antara kurung kurawal terluar.
    let inner = object
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(object);
    let inner_bytes = inner.as_bytes();
    let mut i = 0usize;
    while i < inner_bytes.len() {
        // Lewati koma/spasi/komentar antar-field.
        while i < inner_bytes.len()
            && (inner_bytes[i].is_ascii_whitespace() || inner_bytes[i] == b',')
        {
            i += 1;
        }
        if i >= inner_bytes.len() {
            break;
        }
        if let Some(next) = skip_literal(inner_bytes, i, b',', "") {
            // Komentar antar-field; string tak terduga dilewati.
            i = next;
            continue;
        }
        let Some((key, after_key)) = read_ident(inner_bytes, i) else {
            break;
        };
        let mut j = after_key;
        while j < inner_bytes.len() && inner_bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if inner_bytes.get(j) != Some(&b':') {
            break;
        }
        j += 1;
        // Nilai sampai koma tingkat atas berikutnya.
        let value_start = j;
        let mut depth = 0usize;
        let mut prev = b':';
        let mut prev_word = String::new();
        while j < inner_bytes.len() {
            if let Some(next) = skip_literal(inner_bytes, j, prev, &prev_word) {
                prev = b'x';
                prev_word.clear();
                j = next;
                continue;
            }
            if is_ident_start(inner_bytes[j]) {
                let (word, after) = read_ident(inner_bytes, j).unwrap();
                prev_word = word;
                prev = b'x';
                j = after;
                continue;
            }
            match inner_bytes[j] {
                b'{' | b'[' | b'(' => depth += 1,
                b'}' | b']' | b')' => depth = depth.saturating_sub(1),
                b',' if depth == 0 => break,
                c if !c.is_ascii_whitespace() => prev = c,
                _ => {}
            }
            j += 1;
        }
        fields.insert(key, inner[value_start..j].trim().to_string());
        i = j;
        let _ = bytes;
    }
    fields
}

/// Nilai string literal `'...'` / `"..."` sederhana.
fn string_value(value: &str) -> Option<String> {
    let value = value.trim();
    let quote = value.chars().next()?;
    if quote != '\'' && quote != '"' {
        return None;
    }
    let inner = value[1..].strip_suffix(quote)?;
    Some(inner.replace("\\'", "'").replace("\\\"", "\""))
}

/// Item array `['a', ident, 'b']`: string dibuka kutipnya,
/// identifier apa adanya.
fn array_items(value: &str) -> Vec<String> {
    let value = value.trim();
    let Some(inner) = value.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for part in inner.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some(s) = string_value(part) {
            items.push(s);
        } else if part.bytes().all(is_ident) {
            items.push(part.to_string());
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE_A: &str = r#"
import { registerScriptlet } from './base.js';
import { safeSelf } from './safe-self.js';

export function jsonPrune(paths = '') {
    const safe = safeSelf();
    const re = /ad{1,3}Placements/;
    const tpl = `x${ {a:1}.a }y`;
    if ( paths ) { safe.uboLog('prune } not brace'); }
    return re.test(tpl);
}
registerScriptlet(jsonPrune, {
    name: 'json-prune.js',
    aliases: [
        'json-prune',
    ],
    dependencies: [
        safeSelf,
    ],
});

export function trustedSetCookie(name = '', value = '') {
    document.cookie = name + '=' + value;
}
registerScriptlet(trustedSetCookie, {
    name: 'trusted-set-cookie.js',
    requiresTrust: true,
    world: 'ISOLATED',
    dependencies: [
        safeSelf,
    ],
});
"#;

    const FIXTURE_B: &str = r#"
import { registerScriptlet } from './base.js';

export function safeSelf() {
    return { uboLog: function() {} };
}
registerScriptlet(safeSelf, {
    name: 'safe-self.fn',
});

builtinScriptlets.push({
    name: 'set-constant.js',
    aliases: [
        'set',
    ],
    fn: setConstant,
    dependencies: [
        'safe-self.fn',
    ],
});
function setConstant(chain = '', value = '') {
    return chain + value;
}
"#;

    #[test]
    fn parse_ubo_fixture() {
        let files = vec![
            ("json-prune.js".to_string(), FIXTURE_A.to_string()),
            ("safe-self.js".to_string(), FIXTURE_B.to_string()),
        ];
        let parsed = parse_ubo_scriptlets(&files);
        assert_eq!(parsed.resources.len(), 4, "{:?}", parsed.unresolved_deps);
        let by_name = |n: &str| parsed.resources.iter().find(|r| r.name == n).unwrap();

        let prune = by_name("json-prune.js");
        assert_eq!(
            prune.aliases,
            vec!["json-prune".to_string(), "json-prune.js".to_string()]
        );
        assert_eq!(prune.dependencies, vec!["safe-self.fn".to_string()]);
        assert_eq!(prune.permission.to_bits(), 0);

        let cookie = by_name("trusted-set-cookie.js");
        assert_eq!(cookie.permission.to_bits(), TRUST_PERMISSION.to_bits());

        let set = by_name("set-constant.js");
        assert_eq!(set.aliases, vec!["set".to_string(), "set.js".to_string()]);
        assert_eq!(set.dependencies, vec!["safe-self.fn".to_string()]);

        let safe = by_name("safe-self.fn");
        assert_eq!(safe.kind, ResourceType::Mime(MimeType::FnJavascript));

        assert_eq!(
            parsed.fn_names.get("jsonPrune").map(|s| s.as_str()),
            Some("json-prune.js")
        );
        assert!(
            parsed.unresolved_deps.is_empty(),
            "{:?}",
            parsed.unresolved_deps
        );
    }

    #[test]
    fn import_graph_helpers() {
        let text =
            "import './a.js';\nimport { x } from './b.js';\nimport {\n    y,\n} from '../c.js';\n";
        assert_eq!(import_specifiers(text), vec!["./a.js", "./b.js", "../c.js"]);
        assert_eq!(resolve_import("scriptlets.js", "./utils.js"), "utils.js");
        assert_eq!(
            resolve_import("shared.js", "../jsonpath.js"),
            "../jsonpath.js"
        );
        assert_eq!(resolve_import("../jsonpath.js", "./x.js"), "../x.js");
        assert_eq!(local_file_name("../jsonpath.js"), "jsonpath.js");
    }

    #[test]
    fn wrap_scriptlet_marker_per_host() {
        let wrapped = wrap_scriptlet_script("www.youtube.com", "jsonPrune('adPlacements');");
        assert!(wrapped.contains("window.__yukisurfScriptlets===h"));
        assert!(wrapped.contains("window.__yukisurfScriptlets=h;"));
        assert!(wrapped.contains("loc.endsWith('.'+h)"));
        assert!(wrapped.contains("jsonPrune('adPlacements');"));
        // scriptletGlobals harus terdefinisi SEBELUM script
        // terakit: safeSelf/prevent-xhr uBO membacanya, tanpa itu
        // invokasi pertama (json-prune utama YouTube) mati.
        let globals_pos = wrapped.find("var scriptletGlobals={};").unwrap();
        let script_pos = wrapped.find("jsonPrune('adPlacements');").unwrap();
        assert!(globals_pos < script_pos);
    }

    #[test]
    fn base64_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn invoked_names_extraction() {
        let script = "function safeSelf() {}\ntry {\njsonPrune(\"adPlacements\")\n} catch ( e ) { }\ntry {\n(function(){})();\n} catch ( e ) { }\n";
        let mut fn_names = HashMap::new();
        fn_names.insert("jsonPrune".to_string(), "json-prune.js".to_string());
        assert_eq!(
            invoked_scriptlet_names(script, &fn_names),
            vec!["json-prune.js".to_string(), "scriptlet".to_string()]
        );
    }
}

/// Sumber daya redirect uBlock Origin (milestone 3.1, $redirect):
/// manifest `redirect-resources.js` + berkas jinak di
/// `src/web_accessible_resources/` (noop.js, 1x1.gif, google-ima.js,
/// fuckadblock.js-3.2.0, dst.). Diunduh dari sumber resmi, tidak
/// dibundel (GPL-3.0).
pub const UBO_REDIRECT_MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/gorhill/uBlock/master/src/js/redirect-resources.js";
pub const UBO_WAR_BASE: &str =
    "https://raw.githubusercontent.com/gorhill/uBlock/master/src/web_accessible_resources/";

/// Parse manifest redirect uBO: daftar (nama berkas, alias).
/// Formatnya `export default new Map([ [ 'noop.js', { alias:
/// 'noopjs', data: 'text' } ], ... ])`.
pub fn parse_redirect_manifest(text: &str) -> Vec<(String, Vec<String>)> {
    let mut entries = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("[ '") {
        let after = &rest[start + 3..];
        let Some(end_quote) = after.find('\'') else {
            break;
        };
        let name = &after[..end_quote];
        // Nama berkas sumber daya: tanpa spasi, ada titik ekstensi.
        if name.is_empty() || name.contains(char::is_whitespace) || !name.contains('.') {
            rest = &after[end_quote + 1..];
            continue;
        }
        let body_start = end_quote + 1;
        let body_end = after[body_start..]
            .find("} ]")
            .map(|pos| body_start + pos)
            .unwrap_or(after.len());
        let body = &after[body_start..body_end];
        let mut aliases = Vec::new();
        if let Some(alias_pos) = body.find("alias:") {
            let alias_part = &body[alias_pos + 6..];
            // Alias berupa string tunggal atau array string; ambil
            // semua string berkutip sebelum properti berikutnya.
            let alias_end = alias_part.find("data:").unwrap_or(alias_part.len());
            let alias_text = &alias_part[..alias_end];
            let mut scan = alias_text;
            while let Some(q1) = scan.find('\'') {
                let after_q = &scan[q1 + 1..];
                let Some(q2) = after_q.find('\'') else { break };
                let alias = &after_q[..q2];
                if !alias.is_empty() {
                    aliases.push(alias.to_string());
                }
                scan = &after_q[q2 + 1..];
            }
        }
        entries.push((name.to_string(), aliases));
        rest = &after[body_end.min(after.len())..];
    }
    entries
}

/// Bangun Resource redirect dari berkas WAR yang terunduh.
/// Mime ditentukan ekstensi; ekstensi tak dikenal dilewati.
pub fn redirect_resource(name: &str, aliases: Vec<String>, bytes: &[u8]) -> Option<Resource> {
    let mime = match name.rsplit('.').next().unwrap_or("") {
        "js" => MimeType::ApplicationJavascript,
        "css" => MimeType::TextCss,
        "gif" => MimeType::ImageGif,
        "png" => MimeType::ImagePng,
        "html" => MimeType::TextHtml,
        "json" => MimeType::ApplicationJson,
        "mp3" => MimeType::AudioMp3,
        "mp4" => MimeType::VideoMp4,
        "txt" | "xml" => MimeType::TextPlain,
        _ => return None,
    };
    Some(Resource {
        name: name.to_string(),
        aliases,
        kind: ResourceType::Mime(mime),
        content: base64_encode(bytes),
        dependencies: Vec::new(),
        permission: PermissionMask::default(),
    })
}
#[cfg(test)]
mod redirect_tests {
    use super::*;

    #[test]
    fn parse_redirect_manifest_fixture() {
        let text = "export default new Map([\n [ 'noop.js', { alias: 'noopjs', data: 'text' } ],\n [ '1x1.gif', { alias: '1x1-transparent.gif', data: 'blob' } ],\n [ 'google-ima.js', { alias: [ 'google-ima3', 'ima3' ], data: 'text' } ],\n]);";
        let entries = parse_redirect_manifest(text);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].0, "noop.js");
        assert_eq!(entries[0].1, vec!["noopjs".to_string()]);
        assert_eq!(entries[2].1.len(), 2);
        let resource =
            redirect_resource("noop.js", entries[0].1.clone(), b"(function(){})();").unwrap();
        assert_eq!(resource.name, "noop.js");
        assert_eq!(base64_encode(b"noop"), "bm9vcA==");
        assert!(redirect_resource("aneh.xyz", Vec::new(), b"x").is_none());
    }
}
