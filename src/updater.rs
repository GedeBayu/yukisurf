//! Updater dalam aplikasi berbasis GitHub Releases.
//!
//! Memeriksa rilis repo publik (termasuk prerelease selama YukiSurf
//! masih milestone), mengunduh aset `YukiSurf.exe`, memverifikasi
//! SHA-256 terhadap aset `.sha256` pendampingnya, lalu menukar exe
//! yang berjalan dan membuka ulang aplikasi. Tidak ada unduhan atau
//! pemasangan tanpa pengguna menekan tombolnya: update cukup dua
//! klik — "Periksa pembaruan", lalu "Unduh dan pasang".
//!
//! Pola diadaptasi dari updater FerraTune yang sudah terbukti di
//! laptop pemilik, termasuk fallback Atom feed agar tahan rate
//! limit API GitHub tanpa autentikasi (60/jam, gampang kena 403
//! saat tes milestone). Semua tahap dikirim sebagai `UpdateEvent`
//! ke shell supaya log pembaruan live dan jendela tidak membeku.

use std::cmp::Ordering;
use std::io::Read;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

/// Versi build ini. Naikkan bersamaan dengan tag GitHub Release
/// (lihat docs/RELEASING.md). Hanya tampil di bagian Pembaruan pada
/// Pengaturan — pengecualian aturan tanpa-nomor-versi Yukino Glass,
/// sama seperti FerraTune.
pub const CURRENT_VERSION: &str = "0.1.3";

const RELEASES_API: &str = "https://api.github.com/repos/GedeBayu/yukisurf/releases?per_page=10";
const RELEASES_ATOM: &str = "https://github.com/GedeBayu/yukisurf/releases.atom";
const DOWNLOAD_BASE: &str = "https://github.com/GedeBayu/yukisurf/releases/download";

/// Kejadian updater yang dikirim worker thread ke shell.
#[derive(Debug)]
pub enum UpdateEvent {
    /// Satu baris log pembaruan (juga masuk log diagnostik utama).
    Log(String),
    /// Progres unduhan exe.
    Progress { downloaded: u64, total: Option<u64> },
    /// Hasil pemeriksaan: rilis lebih baru bila ada.
    CheckDone(Result<Option<Release>, String>),
    /// Hasil unduh+pasang. Ok berarti instance baru sudah dibuka
    /// dan proses ini harus segera keluar.
    InstallDone(Result<(), String>),
}

#[derive(Debug, Clone, Deserialize)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    pub tag_name: String,
    pub name: String,
    pub body: Option<String>,
    pub assets: Vec<Asset>,
}

impl Release {
    pub fn version(&self) -> &str {
        self.tag_name.trim_start_matches('v')
    }
    pub fn exe_asset(&self) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == "YukiSurf.exe")
    }
    pub fn sha_asset(&self) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == "YukiSurf.exe.sha256")
    }
}

/// Bandingkan versi gaya "0.1.0-milestone.1.1": inti numerik dulu,
/// rilis polos mengalahkan prerelease inti yang sama, segmen
/// prerelease dibandingkan numerik bila bisa. Urutan yang harus
/// benar: milestone.1 < milestone.1.1 < milestone.2 < milestone.10.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let (core_a, pre_a) = split_version(a);
    let (core_b, pre_b) = split_version(b);
    for i in 0..3 {
        match core_a[i].cmp(&core_b[i]) {
            Ordering::Equal => {}
            other => return other,
        }
    }
    match (pre_a.is_empty(), pre_b.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => {
            for i in 0..pre_a.len().max(pre_b.len()) {
                let x = pre_a.get(i).map(|s| s.as_str()).unwrap_or("");
                let y = pre_b.get(i).map(|s| s.as_str()).unwrap_or("");
                let ord = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(n), Ok(m)) => n.cmp(&m),
                    // Segmen hilang ("milestone.1" vs "milestone.1.1")
                    // kalah dari segmen yang ada.
                    (Err(_), Ok(_)) if x.is_empty() => Ordering::Less,
                    (Ok(_), Err(_)) if y.is_empty() => Ordering::Greater,
                    _ => x.cmp(y),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            Ordering::Equal
        }
    }
}

fn split_version(v: &str) -> ([u64; 3], Vec<String>) {
    let v = v.trim().trim_start_matches('v');
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, p),
        None => (v, ""),
    };
    let mut nums = [0u64; 3];
    for (i, part) in core.split('.').take(3).enumerate() {
        nums[i] = part.parse().unwrap_or(0);
    }
    let pre_parts = if pre.is_empty() {
        Vec::new()
    } else {
        pre.split('.').map(|s| s.to_string()).collect()
    };
    (nums, pre_parts)
}

fn log(tx: &Sender<UpdateEvent>, message: impl Into<String>) {
    let _ = tx.send(UpdateEvent::Log(message.into()));
}

fn get(url: &str) -> Result<ureq::http::Response<ureq::Body>, String> {
    // Provider ring: cross-compile bersih ke Windows MSVC.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .into();
    agent
        .get(url)
        .header("User-Agent", "YukiSurf")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    let mut resp = get(url)?;
    let mut buf = Vec::new();
    resp.body_mut()
        .as_reader()
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    Ok(buf)
}

/// Unduh dengan laporan progres berkala ke shell.
fn download_with_progress(url: &str, tx: &Sender<UpdateEvent>) -> Result<Vec<u8>, String> {
    let mut resp = get(url)?;
    let total = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    let mut reader = resp.body_mut().as_reader();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 64 * 1024];
    let mut last_reported = 0u64;
    loop {
        let n = reader.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        let downloaded = buf.len() as u64;
        // Laporkan tiap ~256 KB supaya kanal tidak banjir.
        if downloaded - last_reported >= 256 * 1024 {
            last_reported = downloaded;
            let _ = tx.send(UpdateEvent::Progress { downloaded, total });
        }
    }
    let _ = tx.send(UpdateEvent::Progress {
        downloaded: buf.len() as u64,
        total,
    });
    Ok(buf)
}

/// Rilis terbaru yang lebih baru dari build ini, bila ada. Jalur
/// utama API GitHub; bila gagal (termasuk 403 rate limit), fallback
/// Atom feed. Setiap tahap dicatat ke log pembaruan.
pub fn check_for_update(tx: &Sender<UpdateEvent>) -> Result<Option<Release>, String> {
    log(tx, "Memeriksa pembaruan ke GitHub Releases…");
    let found = match check_via_api(tx) {
        Ok(found) => found,
        Err(api_err) => {
            log(
                tx,
                format!("Jalur API gagal ({api_err}); mencoba jalur cadangan Atom feed…"),
            );
            check_via_atom(tx)?
        }
    };
    match &found {
        Some(release) => {
            log(
                tx,
                format!(
                    "Pembaruan ditemukan: {} (versi {}).",
                    release.name,
                    release.version()
                ),
            );
            if release
                .body
                .as_deref()
                .is_some_and(|b| !b.trim().is_empty())
            {
                log(tx, "Catatan rilis dimuat, tampil di bagian Pembaruan.");
            } else {
                log(tx, "Catatan rilis tidak tersedia untuk versi ini.");
            }
        }
        None => {
            log(
                tx,
                format!("Tidak ada pembaruan; versi {CURRENT_VERSION} sudah yang terbaru."),
            );
        }
    }
    Ok(found)
}

fn check_via_api(tx: &Sender<UpdateEvent>) -> Result<Option<Release>, String> {
    let bytes = download(RELEASES_API)?;
    let releases = parse_api_releases(&bytes)?;
    log(
        tx,
        format!("API menjawab: {} rilis terbaca.", releases.len()),
    );
    Ok(newest_update(releases, CURRENT_VERSION))
}

fn check_via_atom(tx: &Sender<UpdateEvent>) -> Result<Option<Release>, String> {
    // Atom feed rilis tidak kena rate limit API tanpa autentikasi
    // (60/jam) yang gampang habis saat tes milestone.
    let bytes = download(RELEASES_ATOM)?;
    let text = String::from_utf8_lossy(&bytes);
    let releases = parse_atom(&text);
    if releases.is_empty() {
        return Err("Atom feed tidak memuat rilis yang terbaca.".to_string());
    }
    log(
        tx,
        format!("Atom feed menjawab: {} rilis terbaca.", releases.len()),
    );
    Ok(newest_update(releases, CURRENT_VERSION))
}

/// Parsing respons API GitHub (dipisah agar bisa dites fixture lokal
/// tanpa jaringan).
pub fn parse_api_releases(bytes: &[u8]) -> Result<Vec<Release>, String> {
    serde_json::from_slice(bytes).map_err(|e| format!("respons rilis tidak terbaca: {e}"))
}

/// Rilis paling baru yang punya kedua aset updater dan versinya di
/// atas `current`.
pub fn newest_update(releases: Vec<Release>, current: &str) -> Option<Release> {
    releases
        .into_iter()
        .filter(|r| r.exe_asset().is_some() && r.sha_asset().is_some())
        .filter(|r| compare_versions(r.version(), current) == Ordering::Greater)
        .max_by(|a, b| compare_versions(a.version(), b.version()))
}

/// Parsing Atom feed rilis GitHub: judul, tag, dan catatan rilis
/// (HTML dibersihkan jadi teks terbaca) per `<entry>`. Aset updater
/// dibangun dari pola URL unduhan rilis yang baku.
pub fn parse_atom(text: &str) -> Vec<Release> {
    let mut releases = Vec::new();
    for entry in text.split("<entry>").skip(1) {
        let Some(tag) = extract_tag(entry) else {
            continue;
        };
        if releases.iter().any(|r: &Release| r.tag_name == tag) {
            continue;
        }
        let title = extract_between(entry, "<title>", "</title>")
            .map(|t| unescape_html(t.trim()))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| format!("YukiSurf {tag}"));
        let body = extract_between(entry, "<content type=\"html\">", "</content>")
            .map(|html| html_to_text(&unescape_html(html)))
            .filter(|b| !b.trim().is_empty());
        let base = format!("{DOWNLOAD_BASE}/{tag}");
        releases.push(Release {
            name: title,
            body,
            assets: vec![
                Asset {
                    name: "YukiSurf.exe".to_string(),
                    browser_download_url: format!("{base}/YukiSurf.exe"),
                },
                Asset {
                    name: "YukiSurf.exe.sha256".to_string(),
                    browser_download_url: format!("{base}/YukiSurf.exe.sha256"),
                },
            ],
            tag_name: tag,
        });
    }
    releases
}

fn extract_tag(entry: &str) -> Option<String> {
    let after = entry.split("/releases/tag/").nth(1)?;
    let tag: String = after
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    if tag.is_empty() {
        None
    } else {
        Some(tag)
    }
}

fn extract_between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = text.find(start)? + start.len();
    let to = text[from..].find(end)? + from;
    Some(&text[from..to])
}

fn unescape_html(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// HTML catatan rilis -> teks polos terbaca: elemen blok jadi baris
/// baru, tag lain dibuang, baris kosong beruntun dirapikan.
fn html_to_text(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('>') else {
            break;
        };
        let tag = rest[open + 1..open + close]
            .trim()
            .trim_start_matches('/')
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(
            tag.as_str(),
            "p" | "br" | "li" | "h1" | "h2" | "h3" | "h4" | "tr" | "div"
        ) {
            out.push('\n');
            if tag == "li" {
                out.push_str("- ");
            }
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    let mut lines: Vec<&str> = Vec::new();
    for line in out.lines() {
        let line = line.trim();
        if line.is_empty() && lines.last().is_some_and(|l: &&str| l.is_empty()) {
            continue;
        }
        lines.push(line);
    }
    lines.join("\n").trim().to_string()
}

/// Unduh, verifikasi SHA-256, tukar exe, buka ulang. Sukses berarti
/// instance baru sudah jalan dan proses ini harus segera keluar.
/// Gagal di tahap mana pun: exe lama tidak disentuh (atau dipulihkan)
/// dan sebabnya tercatat di log pembaruan.
pub fn download_and_install(release: &Release, tx: &Sender<UpdateEvent>) -> Result<(), String> {
    let result = install_inner(release, tx);
    if let Err(e) = &result {
        log(tx, format!("Pembaruan gagal: {e}"));
    }
    result
}

fn install_inner(release: &Release, tx: &Sender<UpdateEvent>) -> Result<(), String> {
    let exe_asset = release
        .exe_asset()
        .ok_or("Aset YukiSurf.exe tidak ada di rilis.")?;
    let sha_asset = release
        .sha_asset()
        .ok_or("Aset SHA-256 tidak ada di rilis.")?;

    log(
        tx,
        format!(
            "Mengunduh berkas verifikasi SHA-256 untuk versi {}…",
            release.version()
        ),
    );
    let expected = String::from_utf8_lossy(&download(&sha_asset.browser_download_url)?)
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_lowercase();
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Berkas SHA-256 dari rilis tidak terbaca; pemasangan dibatalkan.".into());
    }

    log(tx, "Mengunduh YukiSurf.exe versi baru…");
    let bytes = download_with_progress(&exe_asset.browser_download_url, tx)?;
    log(
        tx,
        format!(
            "Unduhan selesai: {:.2} MB.",
            bytes.len() as f64 / 1_048_576.0
        ),
    );

    log(tx, "Memverifikasi SHA-256 unduhan…");
    let actual = format!("{:x}", Sha256::digest(&bytes));
    if actual != expected {
        return Err(
            "Verifikasi SHA-256 gagal; pemasangan dibatalkan, exe lama tidak disentuh.".into(),
        );
    }
    log(tx, "Verifikasi SHA-256 cocok.");

    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let staging: PathBuf = std::env::temp_dir().join("YukiSurf-update.exe");
    std::fs::write(&staging, &bytes).map_err(|e| e.to_string())?;

    log(tx, "Memasang versi baru (menukar exe yang berjalan)…");
    let old = current.with_extension("exe.old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&current, &old).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::copy(&staging, &current) {
        let _ = std::fs::rename(&old, &current); // pulihkan exe lama
        return Err(format!(
            "gagal menyalin exe baru ({e}); exe lama dipulihkan"
        ));
    }
    let _ = std::fs::remove_file(&staging);

    log(tx, "Membuka ulang YukiSurf versi baru…");
    // --after-update: instance baru menunggu mutex
    // single-instance bebas (proses ini sedang keluar),
    // bukan menyerah sebagai peluncuran kedua. Lihat
    // instance.rs.
    std::process::Command::new(&current)
        .arg(crate::instance::AFTER_UPDATE_ARG)
        .spawn()
        .map_err(|e| e.to_string())?;
    log(
        tx,
        "Pembaruan terpasang. Sesi tab dan pengaturan tetap utuh.",
    );
    Ok(())
}

/// Hapus exe lama sisa pembaruan sebelumnya. Mengembalikan true bila
/// ada yang dibersihkan (untuk dicatat di log).
pub fn cleanup_old_exe() -> bool {
    if let Ok(current) = std::env::current_exe() {
        return std::fs::remove_file(current.with_extension("exe.old")).is_ok();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_ordering() {
        // Urutan milestone yang wajib benar.
        assert_eq!(
            compare_versions("0.1.0-milestone.1.1", "0.1.0-milestone.1"),
            Ordering::Greater
        );
        assert_eq!(
            compare_versions("0.1.0-milestone.2", "0.1.0-milestone.1.1"),
            Ordering::Greater
        );
        assert_eq!(
            compare_versions("0.1.0-milestone.10", "0.1.0-milestone.2"),
            Ordering::Greater
        );
        // Updater milestone 2 harus menawarkan 2.1.
        assert_eq!(
            compare_versions("0.1.0-milestone.2.1", "0.1.0-milestone.2"),
            Ordering::Greater
        );
        // Updater milestone 2.1 harus menawarkan milestone 3.
        assert_eq!(
            compare_versions("0.1.0-milestone.3", "0.1.0-milestone.2.1"),
            Ordering::Greater
        );
        assert_eq!(
            compare_versions("0.1.0-milestone.1", "0.1.0-milestone.1.1"),
            Ordering::Less
        );
        // Perbaikan 3.1.1 harus ditawarkan ke pengguna 3.1.
        assert_eq!(
            compare_versions("0.1.0-milestone.3.1.1", "0.1.0-milestone.3.1"),
            Ordering::Greater
        );
        // Layout 3.1.4 harus ditawarkan ke pengguna 3.1.3.
        assert_eq!(
            compare_versions("0.1.0-milestone.3.1.4", "0.1.0-milestone.3.1.3"),
            Ordering::Greater
        );
        // Mode Beku milestone 4 harus ditawarkan ke pengguna 3.1.4.
        assert_eq!(
            compare_versions("0.1.0-milestone.4", "0.1.0-milestone.3.1.4"),
            Ordering::Greater
        );
        // Toolbar otomatis 4.1 harus ditawarkan ke pengguna 4.
        assert_eq!(
            compare_versions("0.1.0-milestone.4.1", "0.1.0-milestone.4"),
            Ordering::Greater
        );
        // Layout panel 5.1 harus ditawarkan ke pengguna 5.
        assert_eq!(
            compare_versions("0.1.0-milestone.5.1", "0.1.0-milestone.5"),
            Ordering::Greater
        );
        // Rata kiri judul daftar 5.1.1 harus ditawarkan ke 5.1.
        assert_eq!(
            compare_versions("0.1.0-milestone.5.1.1", "0.1.0-milestone.5.1"),
            Ordering::Greater
        );
        // Strip tab banyak tab 5.1.2 harus ditawarkan ke 5.1.1.
        assert_eq!(
            compare_versions("0.1.0-milestone.5.1.2", "0.1.0-milestone.5.1.1"),
            Ordering::Greater
        );
        // Layout dialog/notifikasi 5.2.1 harus ditawarkan ke 5.2.
        assert_eq!(
            compare_versions("0.1.0-milestone.5.2.1", "0.1.0-milestone.5.2"),
            Ordering::Greater
        );
        // Unduhan gaya IDM 5.2 harus ditawarkan ke 5.1.2.
        assert_eq!(
            compare_versions("0.1.0-milestone.5.2", "0.1.0-milestone.5.1.2"),
            Ordering::Greater
        );
        assert_eq!(
            compare_versions("0.1.0-milestone.6", "0.1.0-milestone.5.2.1"),
            Ordering::Greater
        );
        assert_eq!(
            compare_versions("0.1.0-milestone.6.1", "0.1.0-milestone.6"),
            Ordering::Greater
        );
        assert_eq!(
            compare_versions(CURRENT_VERSION, CURRENT_VERSION),
            Ordering::Equal
        );
        // Rilis penuh v0.1.0 harus ditawarkan ke pengguna 6.1.
        assert_eq!(
            compare_versions("0.1.0", "0.1.0-milestone.6.1"),
            Ordering::Greater
        );
        // v0.1.1 (auto-scroll Shorts + anti-adblock YouTube)
        // harus ditawarkan ke pengguna 0.1.0.
        assert_eq!(
            compare_versions("0.1.1", "0.1.0"),
            std::cmp::Ordering::Greater
        );
        // v0.1.2 (timing injeksi scriptlet) harus ditawarkan
        // ke pengguna 0.1.1.
        assert_eq!(
            compare_versions("0.1.2", "0.1.1"),
            std::cmp::Ordering::Greater
        );
        // v0.1.3 (scriptletGlobals) harus ditawarkan ke
        // pengguna 0.1.2.
        assert_eq!(
            compare_versions("0.1.3", "0.1.2"),
            std::cmp::Ordering::Greater
        );
        assert_eq!(
            compare_versions("0.1.0", "0.1.0-milestone.10"),
            Ordering::Greater
        );
        assert_eq!(compare_versions("v0.2.0", "0.1.9"), Ordering::Greater);
    }

    const API_FIXTURE: &str = r#"[
      {
        "tag_name": "v0.1.0-milestone.1",
        "name": "YukiSurf v0.1.0-milestone.1 — Fondasi",
        "body": "Milestone 1.",
        "assets": [
          {"name": "YukiSurf.exe", "browser_download_url": "https://example.invalid/1/YukiSurf.exe"},
          {"name": "YukiSurf.exe.sha256", "browser_download_url": "https://example.invalid/1/YukiSurf.exe.sha256"}
        ]
      },
      {
        "tag_name": "v0.1.0-milestone.5",
        "name": "YukiSurf v0.1.0-milestone.5 — Adblock inti",
        "body": "Adblock.\n- Network blocking",
        "assets": [
          {"name": "YukiSurf-v0.1.0-milestone.5-windows-x64.zip", "browser_download_url": "https://example.invalid/2/zip"},
          {"name": "YukiSurf.exe", "browser_download_url": "https://example.invalid/2/YukiSurf.exe"},
          {"name": "YukiSurf.exe.sha256", "browser_download_url": "https://example.invalid/2/YukiSurf.exe.sha256"}
        ]
      },
      {
        "tag_name": "v0.1.0-milestone.10",
        "name": "Tanpa aset updater",
        "body": null,
        "assets": []
      }
    ]"#;

    #[test]
    fn api_fixture_parses_and_picks_newest_with_assets() {
        let releases = parse_api_releases(API_FIXTURE.as_bytes()).unwrap();
        assert_eq!(releases.len(), 3);
        // milestone.10 dilewati (tidak ada aset updater), jadi yang
        // terpilih milestone.5 di atas versi lama 4.1.1.
        let update = newest_update(releases, "0.1.0-milestone.4.1.1").unwrap();
        assert_eq!(update.version(), "0.1.0-milestone.5");
        assert_eq!(
            update.exe_asset().unwrap().browser_download_url,
            "https://example.invalid/2/YukiSurf.exe"
        );
        assert!(update.body.as_deref().unwrap().contains("Adblock."));
    }

    #[test]
    fn api_fixture_no_update_when_current_is_newest() {
        let releases = parse_api_releases(API_FIXTURE.as_bytes()).unwrap();
        assert!(newest_update(releases, "0.1.0-milestone.5").is_none());
    }

    const ATOM_FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <entry>
    <id>tag:github.com,2008:Repository/1/v0.1.0-milestone.5</id>
    <link type="text/html" href="https://github.com/GedeBayu/yukisurf/releases/tag/v0.1.0-milestone.5"/>
    <title>YukiSurf v0.1.0-milestone.5 — Adblock inti</title>
    <content type="html">&lt;p&gt;Adblock inti.&lt;/p&gt;&lt;ul&gt;&lt;li&gt;Network blocking&lt;/li&gt;&lt;li&gt;Cosmetic filtering&lt;/li&gt;&lt;/ul&gt;</content>
  </entry>
  <entry>
    <id>tag:github.com,2008:Repository/1/v0.1.0-milestone.1.1</id>
    <link type="text/html" href="https://github.com/GedeBayu/yukisurf/releases/tag/v0.1.0-milestone.1.1"/>
    <title>YukiSurf v0.1.0-milestone.1.1 — Updater</title>
    <content type="html">&lt;p&gt;Updater dua klik.&lt;/p&gt;</content>
  </entry>
</feed>"#;

    #[test]
    fn atom_fixture_parses_title_notes_and_assets() {
        let releases = parse_atom(ATOM_FIXTURE);
        assert_eq!(releases.len(), 2);
        let update = newest_update(releases, "0.1.0-milestone.4.1.1").unwrap();
        assert_eq!(update.version(), "0.1.0-milestone.5");
        assert_eq!(update.name, "YukiSurf v0.1.0-milestone.5 — Adblock inti");
        let body = update.body.as_deref().unwrap();
        assert!(body.contains("Adblock inti."));
        assert!(body.contains("- Network blocking"));
        assert!(!body.contains('<'));
        assert_eq!(
            update.exe_asset().unwrap().browser_download_url,
            "https://github.com/GedeBayu/yukisurf/releases/download/v0.1.0-milestone.5/YukiSurf.exe"
        );
        assert!(update.sha_asset().is_some());
    }

    #[test]
    fn atom_fixture_no_update_at_current_version() {
        let releases = parse_atom(ATOM_FIXTURE);
        assert!(newest_update(releases, "0.1.0-milestone.5").is_none());
    }
}
