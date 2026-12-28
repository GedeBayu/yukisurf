//! Satu instance saja (milestone 6): mutex bernama per sesi
//! pengguna mencegah dua YukiSurf berjalan bersamaan. Peluncuran
//! kedua (klik link di aplikasi lain sebagai browser default,
//! buka berkas .html dari Explorer, atau klik shortcut lagi)
//! meneruskan URL/berkasnya lewat named pipe ke instance yang
//! berjalan, yang membuka tab baru dan memfokuskan jendelanya,
//! lalu proses kedua keluar diam.
//!
//! Nama mutex yang sama dipakai `AppMutex` di installer Inno
//! Setup (installer/YukiSurf.iss) supaya installer tahu YukiSurf
//! sedang berjalan dan bisa meminta menutupnya sebelum memasang
//! — termasuk salinan lama di folder Downloads. Jangan ganti
//! nama ini tanpa mengganti di installer juga.
//!
//! Serah-terima updater: proses lama membuka exe baru lalu
//! keluar. Updater memberi argumen `--after-update`; instance
//! baru dengan argumen itu menunggu mutex bebas (proses lama
//! sedang keluar) alih-alih menyerah sebagai instance kedua.
//! Peluncuran biasa yang menemukan mutex langsung meneruskan
//! targetnya + keluar. Pola sama seperti YukiType, ditambah
//! payload URL lewat pipe (event saja tidak cukup untuk itu).

use std::sync::mpsc::Sender;

/// Nama mutex single-instance (namespace sesi pengguna; tanpa
/// awalan `Local\` artinya memang namespace sesi itu). Harus
/// sama persis dengan `AppMutex` di installer/YukiSurf.iss.
#[cfg_attr(not(windows), allow(dead_code))]
pub const MUTEX_NAME: &str = "YukiSurf.SingleInstance.7c1d9a42-3b6e-4f58-9d21-5a8e0c4b6f17";

/// Named pipe tempat peluncuran kedua menitipkan URL/berkas.
#[cfg_attr(not(windows), allow(dead_code))]
pub const PIPE_NAME: &str =
    r"\\.\pipe\YukiSurf.SingleInstance.7c1d9a42-3b6e-4f58-9d21-5a8e0c4b6f17";

/// Argumen yang diberikan updater saat membuka ulang exe baru.
pub const AFTER_UPDATE_ARG: &str = "--after-update";

/// Apakah proses ini dibuka ulang oleh updater setelah tukar exe?
pub fn wants_after_update<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter().any(|a| a.as_ref() == AFTER_UPDATE_ARG)
}

/// Keputusan peluncuran dari keadaan mutex. Logika murni supaya
/// bisa dites tanpa Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum LaunchDecision {
    /// Mutex bebas: proses ini instance utama, jalan seperti biasa.
    Primary,
    /// Instance lain berjalan, peluncuran biasa: teruskan target
    /// lewat pipe, lalu keluar.
    SecondaryForward,
    /// Instance lain berjalan tapi proses ini dibuka updater:
    /// tunggu mutex bebas (proses lama sedang keluar), coba lagi.
    WaitForPredecessor,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn decide(mutex_already_exists: bool, after_update: bool) -> LaunchDecision {
    if !mutex_already_exists {
        LaunchDecision::Primary
    } else if after_update {
        LaunchDecision::WaitForPredecessor
    } else {
        LaunchDecision::SecondaryForward
    }
}

/// Ubah argumen baris perintah (tanpa argv[0]) menjadi daftar
/// target yang siap dibuka sebagai tab: URL http/https/file
/// (skema eksplisit lain yang masuk akal juga diterima, sama
/// seperti address bar) dan berkas lokal .html/.htm menjadi
/// URL file://. Flag (`--...`) dan argumen lain diabaikan —
/// browser default Windows meneruskan tepat satu URL atau path
/// berkas sebagai argumen.
pub fn parse_targets<I, S>(args: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut targets = Vec::new();
    for arg in args {
        let text = arg.as_ref().trim().trim_matches('"');
        if text.is_empty() || text.starts_with('-') {
            continue;
        }
        if let Some(url) = explicit_scheme_url(text) {
            targets.push(url);
        } else if is_html_path(text) {
            targets.push(file_url(text));
        }
        // Argumen lain (path berkas non-HTML, teks bebas) sengaja
        // tidak dibuka: YukiSurf bukan pembuka berkas umum.
    }
    targets
}

fn explicit_scheme_url(text: &str) -> Option<String> {
    let (scheme, rest) = text.split_once("://")?;
    if rest.is_empty()
        || !scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    Some(text.to_string())
}

fn is_html_path(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.ends_with(".html") || lower.ends_with(".htm")
}

/// Path berkas lokal -> URL file:// dengan percent-encoding
/// karakter yang tidak aman di URL (spasi, #, %, non-ASCII).
/// Path relatif diselesaikan terhadap folder kerja saat ini.
pub fn file_url(path: &str) -> String {
    let absolute = if is_absolute_path(path) {
        path.to_string()
    } else {
        match std::env::current_dir() {
            Ok(cwd) => cwd.join(path).to_string_lossy().into_owned(),
            Err(_) => path.to_string(),
        }
    };
    let normalized = absolute.replace('\\', "/");
    let mut url = String::from("file:///");
    for byte in normalized.trim_start_matches('/').bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'.'
            | b'_'
            | b'~'
            | b'/'
            | b':'
            | b'@'
            | b'!'
            | b'$'
            | b'&'
            | b'\''
            | b'('
            | b')'
            | b'*'
            | b'+'
            | b','
            | b';'
            | b'=' => url.push(byte as char),
            _ => url.push_str(&format!("%{byte:02X}")),
        }
    }
    url
}

fn is_absolute_path(path: &str) -> bool {
    // Windows: C:\... atau \\server\...; Unix: /...
    path.starts_with('/')
        || path.starts_with("\\\\")
        || (path.len() >= 3
            && path.as_bytes()[0].is_ascii_alphabetic()
            && path.as_bytes()[1] == b':'
            && matches!(path.as_bytes()[2], b'\\' | b'/'))
}

/// Pesan dari pendengar pipe ke shell.
#[derive(Debug)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum InstanceEvent {
    /// Peluncuran kedua menitipkan target (kosong = cukup
    /// fokuskan jendela).
    Open(Vec<String>),
    /// Pendengar pipe gagal; dicatat di log diagnostik sekali.
    ListenerError(String),
}

/// Penjaga instance utama: memegang handle mutex selama proses
/// hidup. Di platform selain Windows selalu "utama"
/// (pengembangan/tes saja).
pub struct InstanceGuard {
    #[cfg(windows)]
    _mutex: isize,
}

/// Coba menjadi instance utama. `Some(guard)` = jalan seperti
/// biasa (target awal dibuka shell sebagai tab). `None` =
/// instance lain sudah berjalan dan target sudah diteruskan
/// ke sana (atau dicoba diteruskan), proses ini keluar diam.
pub fn acquire(targets: &[String], after_update: bool) -> Option<InstanceGuard> {
    #[cfg(windows)]
    {
        win::acquire(targets, after_update)
    }
    #[cfg(not(windows))]
    {
        let _ = (targets, after_update);
        Some(InstanceGuard {})
    }
}

/// Thread pendengar pipe: menerima target dari peluncuran kedua
/// dan meneruskannya ke shell. Dipanggil sekali dari shell
/// setelah UI siap.
pub fn spawn_listener(tx: Sender<InstanceEvent>, ctx: eframe::egui::Context) {
    #[cfg(windows)]
    win::spawn_listener(tx, ctx);
    #[cfg(not(windows))]
    {
        let _ = (tx, ctx);
    }
}

/// Bawa jendela utama ke depan (pulihkan bila diminimalkan).
/// Dipanggil shell saat peluncuran kedua menitipkan target.
pub fn focus_window(hwnd: isize) {
    #[cfg(windows)]
    win::focus_window(hwnd);
    #[cfg(not(windows))]
    {
        let _ = hwnd;
    }
}

#[cfg(windows)]
mod win {
    use super::{decide, InstanceEvent, InstanceGuard, LaunchDecision, MUTEX_NAME, PIPE_NAME};
    use std::sync::mpsc::Sender;
    use std::time::{Duration, Instant};
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, ERROR_PIPE_CONNECTED, HANDLE, HWND,
        INVALID_HANDLE_VALUE,
    };
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, ReadFile, WriteFile, FILE_FLAGS_AND_ATTRIBUTES, FILE_GENERIC_WRITE,
        FILE_SHARE_NONE, OPEN_EXISTING, PIPE_ACCESS_INBOUND,
    };
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_TYPE_BYTE, PIPE_WAIT,
    };
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };

    /// Berapa lama instance hasil update menunggu proses lama keluar.
    const PREDECESSOR_WAIT: Duration = Duration::from_secs(10);
    /// Peluncuran kedua mencoba pipe beberapa kali: instance
    /// utama mungkin baru saja memegang mutex tetapi pendengar
    /// pipe-nya belum siap.
    const FORWARD_RETRY: Duration = Duration::from_secs(3);

    pub fn acquire(targets: &[String], after_update: bool) -> Option<InstanceGuard> {
        let deadline = Instant::now() + PREDECESSOR_WAIT;
        loop {
            let (handle, already_exists) = unsafe {
                match CreateMutexW(None, false, &HSTRING::from(MUTEX_NAME)) {
                    Ok(h) => (h, GetLastError() == ERROR_ALREADY_EXISTS),
                    // Gagal membuat mutex sama sekali: jangan blokir
                    // aplikasi karena itu; jalan tanpa penjaga.
                    Err(_) => return Some(InstanceGuard { _mutex: 0 }),
                }
            };
            match decide(already_exists, after_update) {
                LaunchDecision::Primary => {
                    return Some(InstanceGuard {
                        _mutex: handle.0 as isize,
                    });
                }
                LaunchDecision::WaitForPredecessor => {
                    unsafe {
                        let _ = CloseHandle(handle);
                    }
                    if Instant::now() >= deadline {
                        // Proses lama tidak kunjung keluar:
                        // perlakukan seperti peluncuran kedua biasa.
                        forward(targets);
                        return None;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                LaunchDecision::SecondaryForward => {
                    unsafe {
                        let _ = CloseHandle(handle);
                    }
                    forward(targets);
                    return None;
                }
            }
        }
    }

    /// Kirim target (satu per baris; payload kosong = fokus saja)
    /// ke pipe instance utama. Gagal kirim tidak bisa dicatat ke
    /// log instance utama; proses kedua keluar diam apa pun
    /// hasilnya, tetapi dicoba ulang sampai batas waktu supaya
    /// klik link tidak hilang hanya karena pendengar belum siap.
    fn forward(targets: &[String]) {
        let payload = targets.join("\n");
        let deadline = Instant::now() + FORWARD_RETRY;
        loop {
            if send_once(&payload) || Instant::now() >= deadline {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn send_once(payload: &str) -> bool {
        unsafe {
            let pipe = CreateFileW(
                &HSTRING::from(PIPE_NAME),
                FILE_GENERIC_WRITE.0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            );
            let Ok(pipe) = pipe else {
                return false;
            };
            let mut written = 0u32;
            let ok = WriteFile(pipe, Some(payload.as_bytes()), Some(&mut written), None).is_ok()
                && written as usize == payload.len();
            let _ = CloseHandle(pipe);
            ok
        }
    }

    pub fn spawn_listener(tx: Sender<InstanceEvent>, ctx: eframe::egui::Context) {
        let listener_tx = tx.clone();
        let spawned = std::thread::Builder::new()
            .name("yukisurf-instance-listener".into())
            .spawn(move || loop {
                let tx = &listener_tx;
                let pipe = unsafe {
                    CreateNamedPipeW(
                        &HSTRING::from(PIPE_NAME),
                        PIPE_ACCESS_INBOUND,
                        PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                        1,
                        0,
                        64 * 1024,
                        0,
                        None,
                    )
                };
                if pipe == INVALID_HANDLE_VALUE {
                    let _ = tx.send(InstanceEvent::ListenerError(
                        "Pendengar instance kedua gagal membuat named pipe; klik link dari \
                         aplikasi lain mungkin membuka jendela baru."
                            .to_string(),
                    ));
                    ctx.request_repaint();
                    return;
                }
                // ConnectNamedPipe memblokir sampai klien datang;
                // ERROR_PIPE_CONNECTED berarti klien sudah
                // tersambung sebelum panggilan ini.
                let connected = unsafe {
                    ConnectNamedPipe(pipe, None).is_ok() || GetLastError() == ERROR_PIPE_CONNECTED
                };
                if connected {
                    let payload = read_all(pipe);
                    let targets: Vec<String> = payload
                        .lines()
                        .map(str::trim)
                        .filter(|line| !line.is_empty())
                        .map(str::to_string)
                        .collect();
                    if tx.send(InstanceEvent::Open(targets)).is_err() {
                        unsafe {
                            let _ = DisconnectNamedPipe(pipe);
                            let _ = CloseHandle(pipe);
                        }
                        return;
                    }
                    ctx.request_repaint();
                }
                unsafe {
                    let _ = DisconnectNamedPipe(pipe);
                    let _ = CloseHandle(pipe);
                }
            });
        if let Err(e) = spawned {
            let _ = tx.send(InstanceEvent::ListenerError(format!(
                "Pendengar instance kedua gagal dimulai: {e}"
            )));
        }
    }

    fn read_all(pipe: HANDLE) -> String {
        let mut data = Vec::new();
        let mut buffer = [0u8; 8192];
        loop {
            let mut read = 0u32;
            let ok = unsafe { ReadFile(pipe, Some(&mut buffer), Some(&mut read), None) };
            if ok.is_err() || read == 0 {
                break;
            }
            data.extend_from_slice(&buffer[..read as usize]);
            // Payload sah hanya beberapa URL; batasi supaya pipe
            // tidak bisa membanjiri memori.
            if data.len() > 1024 * 1024 {
                break;
            }
        }
        String::from_utf8_lossy(&data).into_owned()
    }

    pub fn focus_window(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        let hwnd = HWND(hwnd as *mut _);
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            } else {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_mutex_is_primary() {
        assert_eq!(decide(false, false), LaunchDecision::Primary);
        assert_eq!(decide(false, true), LaunchDecision::Primary);
    }

    #[test]
    fn second_launch_forwards_and_updater_waits() {
        assert_eq!(decide(true, false), LaunchDecision::SecondaryForward);
        assert_eq!(decide(true, true), LaunchDecision::WaitForPredecessor);
    }

    #[test]
    fn after_update_arg_detected() {
        assert!(wants_after_update(["YukiSurf.exe", "--after-update"]));
        assert!(!wants_after_update(["YukiSurf.exe"]));
        assert!(!wants_after_update(["YukiSurf.exe", "--after-updatex"]));
    }

    #[test]
    fn parse_targets_accepts_urls_and_html_files() {
        assert_eq!(
            parse_targets(["https://example.com/a?b=c"]),
            vec!["https://example.com/a?b=c"]
        );
        assert_eq!(
            parse_targets([r"C:\Users\Gede\Dokumen Saya\halaman.html"]),
            vec!["file:///C:/Users/Gede/Dokumen%20Saya/halaman.html"]
        );
        assert_eq!(
            parse_targets(["--after-update", "https://example.com"]),
            vec!["https://example.com"]
        );
        // Bukan target: flag, berkas non-HTML, teks bebas.
        assert!(parse_targets(["--minimized"]).is_empty());
        assert!(parse_targets([r"C:\data\berkas.zip"]).is_empty());
        assert!(parse_targets(["halo dunia"]).is_empty());
        assert!(parse_targets(Vec::<&str>::new()).is_empty());
    }

    #[test]
    fn file_url_encodes_special_characters() {
        assert_eq!(
            file_url(r"D:\web\a#b%c.htm"),
            "file:///D:/web/a%23b%25c.htm"
        );
        assert_eq!(
            file_url("/home/gede/ü.html"),
            "file:///home/gede/%C3%BC.html"
        );
    }

    #[test]
    fn mutex_name_session_scoped_and_pipe_distinct() {
        // Tanpa backslash: namespace sesi pengguna, sama seperti
        // yang diperiksa AppMutex installer.
        assert!(!MUTEX_NAME.contains('\\'));
        assert!(PIPE_NAME.starts_with(r"\\.\pipe\"));
        assert_ne!(MUTEX_NAME, PIPE_NAME);
    }
}
