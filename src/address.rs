//! Parsing teks address bar menjadi URL atau pencarian.
//! Logika murni tanpa dependensi platform supaya bisa dites di Linux.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchEngine {
    #[default]
    DuckDuckGo,
    Google,
    Bing,
}

impl SearchEngine {
    pub fn label(self) -> &'static str {
        match self {
            SearchEngine::DuckDuckGo => "DuckDuckGo",
            SearchEngine::Google => "Google",
            SearchEngine::Bing => "Bing",
        }
    }

    pub fn search_url(self, query: &str) -> String {
        let q = percent_encode(query);
        match self {
            SearchEngine::DuckDuckGo => format!("https://duckduckgo.com/?q={q}"),
            SearchEngine::Google => format!("https://www.google.com/search?q={q}"),
            SearchEngine::Bing => format!("https://www.bing.com/search?q={q}"),
        }
    }
}

/// URL internal halaman tab baru (digambar egui, bukan WebView2).
pub const NEW_TAB_URL: &str = "about:newtab";

/// Ubah teks yang diketik pengguna menjadi URL yang siap dinavigasi.
/// Mengembalikan `None` untuk teks kosong.
pub fn resolve_input(input: &str, engine: SearchEngine) -> Option<String> {
    let text = input.trim();
    if text.is_empty() {
        return None;
    }
    if text == NEW_TAB_URL || text == "about:blank" {
        return Some(NEW_TAB_URL.to_string());
    }
    // Skema eksplisit: https://, http://, file://, dan skema lain yang
    // masuk akal (huruf/angka/+/-/. diakhiri "://").
    if let Some((scheme, rest)) = text.split_once("://") {
        if !rest.is_empty()
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
            && scheme
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
        {
            return Some(text.to_string());
        }
    }
    // Tanpa spasi dan terlihat seperti host: domain, IP, atau localhost,
    // boleh diikuti port dan/atau path/query/fragment.
    if !text.contains(char::is_whitespace) && looks_like_host(text) {
        let host = host_part(text);
        if is_local_host(host) {
            return Some(format!("http://{text}"));
        }
        return Some(format!("https://{text}"));
    }
    Some(engine.search_url(text))
}

fn host_part(text: &str) -> &str {
    let end = text.find(['/', '?', '#']).unwrap_or(text.len());
    let authority = &text[..end];
    // Buang userinfo dan port.
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => host,
        _ => authority,
    }
}

fn is_local_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host == "127.0.0.1"
        || host == "[::1]"
        || host.ends_with(".local")
}

fn looks_like_host(text: &str) -> bool {
    let host = host_part(text);
    if host.is_empty() {
        return false;
    }
    if is_local_host(host) {
        return true;
    }
    // IPv4 sederhana.
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() == 4
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
    {
        return true;
    }
    // Domain: minimal satu titik, label valid, TLD huruf minimal 2.
    if parts.len() < 2 {
        return false;
    }
    let tld = parts[parts.len() - 1];
    if tld.len() < 2 || !tld.chars().all(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    parts.iter().all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    })
}

/// Percent-encode query pencarian (spasi menjadi %20).
pub fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Judul cadangan dari URL bila halaman belum memberi judul.
pub fn fallback_title(url: &str) -> String {
    if url.is_empty() || url == NEW_TAB_URL {
        return "Tab baru".to_string();
    }
    let without_scheme = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let host = host_part(without_scheme);
    if host.is_empty() {
        url.to_string()
    } else {
        host.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_is_none() {
        assert_eq!(resolve_input("", SearchEngine::DuckDuckGo), None);
        assert_eq!(resolve_input("   ", SearchEngine::DuckDuckGo), None);
    }

    #[test]
    fn explicit_scheme_kept() {
        assert_eq!(
            resolve_input("https://github.com/GedeBayu", SearchEngine::DuckDuckGo).as_deref(),
            Some("https://github.com/GedeBayu")
        );
        assert_eq!(
            resolve_input("http://example.com/a?b=c", SearchEngine::Google).as_deref(),
            Some("http://example.com/a?b=c")
        );
    }

    #[test]
    fn bare_domain_gets_https() {
        assert_eq!(
            resolve_input("youtube.com", SearchEngine::DuckDuckGo).as_deref(),
            Some("https://youtube.com")
        );
        assert_eq!(
            resolve_input("music.youtube.com/watch?v=abc", SearchEngine::DuckDuckGo).as_deref(),
            Some("https://music.youtube.com/watch?v=abc")
        );
        assert_eq!(
            resolve_input("open.spotify.com:443/intl-id", SearchEngine::DuckDuckGo).as_deref(),
            Some("https://open.spotify.com:443/intl-id")
        );
    }

    #[test]
    fn local_hosts_get_http() {
        assert_eq!(
            resolve_input("localhost:8080/dev", SearchEngine::DuckDuckGo).as_deref(),
            Some("http://localhost:8080/dev")
        );
        assert_eq!(
            resolve_input("127.0.0.1:3000", SearchEngine::DuckDuckGo).as_deref(),
            Some("http://127.0.0.1:3000")
        );
        assert_eq!(
            resolve_input("192.168.1.1", SearchEngine::DuckDuckGo).as_deref(),
            Some("https://192.168.1.1")
        );
    }

    #[test]
    fn words_become_search() {
        assert_eq!(
            resolve_input("cara main valorant", SearchEngine::DuckDuckGo).as_deref(),
            Some("https://duckduckgo.com/?q=cara%20main%20valorant")
        );
        assert_eq!(
            resolve_input("autocad", SearchEngine::Google).as_deref(),
            Some("https://www.google.com/search?q=autocad")
        );
        assert_eq!(
            resolve_input("revit & autocad", SearchEngine::Bing).as_deref(),
            Some("https://www.bing.com/search?q=revit%20%26%20autocad")
        );
        // Satu kata bertitik tapi TLD tidak valid tetap pencarian.
        assert_eq!(
            resolve_input("file.txt1", SearchEngine::DuckDuckGo).as_deref(),
            Some("https://duckduckgo.com/?q=file.txt1")
        );
    }

    #[test]
    fn new_tab_and_fallback_title() {
        assert_eq!(
            resolve_input("about:newtab", SearchEngine::DuckDuckGo).as_deref(),
            Some(NEW_TAB_URL)
        );
        assert_eq!(fallback_title(""), "Tab baru");
        assert_eq!(fallback_title(NEW_TAB_URL), "Tab baru");
        assert_eq!(
            fallback_title("https://www.youtube.com/watch?v=x"),
            "www.youtube.com"
        );
    }
}
