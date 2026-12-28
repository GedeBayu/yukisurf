//! Registrasi browser default Windows (milestone 6).
//!
//! Windows 11 tidak mengizinkan aplikasi menjadikan dirinya
//! default secara diam-diam: pilihan akhir selalu di tangan
//! pengguna di Pengaturan > Aplikasi default. Yang bisa (dan
//! harus) dilakukan YukiSurf adalah mendaftarkan dirinya
//! dengan benar di HKCU supaya muncul sebagai pilihan di sana:
//!
//! - `Software\Clients\StartMenuInternet\YukiSurf` + Capabilities
//!   (URLAssociations http/https, FileAssociations .htm/.html)
//! - `Software\Classes\YukiSurfHTML` (ProgId dokumen HTML)
//! - `Software\RegisteredApplications` nilai YukiSurf
//! - OpenWithProgids untuk .htm/.html
//!
//! Installer menulis kunci yang sama (installer/YukiSurf.iss);
//! modul ini menulisnya juga dari tombol Pengaturan > Umum dan
//! menyegarkan path exe saat start bila registrasi sudah ada
//! (exe hasil update tetap di folder yang sama). Status default
//! dibaca dari UserChoice http/https — kunci yang hanya boleh
//! ditulis Windows sendiri saat pengguna memilih.

use std::path::Path;

/// ProgId dokumen HTML YukiSurf.
#[cfg_attr(not(windows), allow(dead_code))]
pub const PROG_ID: &str = "YukiSurfHTML";

/// Satu entri registry yang harus ada: (subkey HKCU, nama nilai
/// — None berarti nilai default kunci, isi). Daftar ini sumber
/// kebenaran tunggal untuk penulisan dari aplikasi; installer
/// menulis daftar yang sama, jaga keduanya tetap sinkron.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn registry_entries(exe_path: &Path) -> Vec<(String, Option<String>, String)> {
    let exe = exe_path.to_string_lossy().into_owned();
    let icon = format!("\"{exe}\",0");
    let command = format!("\"{exe}\" \"%1\"");
    let client = r"Software\Clients\StartMenuInternet\YukiSurf";
    let capabilities = format!(r"{client}\Capabilities");
    let progid = format!(r"Software\Classes\{PROG_ID}");
    let entry = |key: &str, name: Option<&str>, value: &str| {
        (key.to_string(), name.map(str::to_string), value.to_string())
    };
    vec![
        entry(client, None, "YukiSurf"),
        entry(&format!(r"{client}\DefaultIcon"), None, &icon),
        entry(
            &format!(r"{client}\shell\open\command"),
            None,
            &format!("\"{exe}\""),
        ),
        entry(&capabilities, Some("ApplicationName"), "YukiSurf"),
        entry(
            &capabilities,
            Some("ApplicationDescription"),
            "Browser ringan dengan adblock kuat dan Mode Beku.",
        ),
        entry(&capabilities, Some("ApplicationIcon"), &icon),
        entry(
            &format!(r"{capabilities}\URLAssociations"),
            Some("http"),
            PROG_ID,
        ),
        entry(
            &format!(r"{capabilities}\URLAssociations"),
            Some("https"),
            PROG_ID,
        ),
        entry(
            &format!(r"{capabilities}\FileAssociations"),
            Some(".htm"),
            PROG_ID,
        ),
        entry(
            &format!(r"{capabilities}\FileAssociations"),
            Some(".html"),
            PROG_ID,
        ),
        entry(&progid, None, "YukiSurf HTML Document"),
        entry(&format!(r"{progid}\DefaultIcon"), None, &icon),
        entry(&format!(r"{progid}\shell\open\command"), None, &command),
        entry(
            r"Software\RegisteredApplications",
            Some("YukiSurf"),
            &capabilities,
        ),
        entry(r"Software\Classes\.htm\OpenWithProgids", Some(PROG_ID), ""),
        entry(r"Software\Classes\.html\OpenWithProgids", Some(PROG_ID), ""),
    ]
}

/// Status browser default menurut Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum DefaultStatus {
    /// http dan https sama-sama YukiSurf.
    Default,
    /// Terdaftar sebagai pilihan, tetapi default saat ini
    /// browser lain (atau belum dipilih).
    RegisteredNotDefault,
    /// Belum terdaftar; tombol akan mendaftarkan lalu membuka
    /// Pengaturan Aplikasi default.
    NotRegistered,
    /// Tidak bisa dibaca (bukan Windows / registry gagal).
    #[cfg_attr(windows, allow(dead_code))]
    Unknown,
}

impl DefaultStatus {
    pub fn label(self) -> &'static str {
        match self {
            DefaultStatus::Default => "YukiSurf adalah browser default Windows.",
            DefaultStatus::RegisteredNotDefault => {
                "YukiSurf terdaftar, tetapi browser default saat ini bukan YukiSurf."
            }
            DefaultStatus::NotRegistered => {
                "YukiSurf belum terdaftar sebagai pilihan browser default."
            }
            DefaultStatus::Unknown => "Status browser default tidak terbaca di sistem ini.",
        }
    }
}

/// Tulis/segarkan semua kunci registrasi untuk exe saat ini.
/// Ok berisi pesan log jujur.
#[cfg(windows)]
pub fn register() -> Result<String, String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("Browser default: path exe tidak terbaca: {e}"))?;
    for (subkey, name, value) in registry_entries(&exe) {
        win::set_string(&subkey, name.as_deref(), &value)?;
    }
    Ok(format!(
        "YukiSurf didaftarkan sebagai pilihan browser default ({}).",
        exe.display()
    ))
}

#[cfg(not(windows))]
pub fn register() -> Result<String, String> {
    Err("Browser default: registrasi Windows tidak tersedia di sistem ini".to_string())
}

/// Saat start: bila registrasi sudah ada dan menunjuk folder
/// yang sama dengan exe berjalan (atau exe terdaftar sudah
/// hilang), segarkan path-nya. Salinan portabel di folder lain
/// tidak merebut registrasi milik salinan terpasang. Mengembalikan
/// pesan log bila ada yang dilakukan/gagal, None bila diam saja.
#[cfg(windows)]
pub fn refresh_if_registered() -> Option<String> {
    let registered = win::get_string(
        &format!(r"Software\Classes\{PROG_ID}\shell\open\command"),
        None,
    )?;
    let exe = std::env::current_exe().ok()?;
    let registered_exe = parse_command_exe(&registered)?;
    let same_dir = registered_exe.parent() == exe.parent();
    if !same_dir && registered_exe.exists() {
        return None;
    }
    if registered_exe == exe {
        return None;
    }
    match register() {
        Ok(message) => Some(format!("{message} (path disegarkan saat start)")),
        Err(e) => Some(e),
    }
}

#[cfg(not(windows))]
pub fn refresh_if_registered() -> Option<String> {
    None
}

/// Ambil path exe dari perintah shell `"C:\...\YukiSurf.exe" "%1"`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_command_exe(command: &str) -> Option<std::path::PathBuf> {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"') {
        let (exe, _) = rest.split_once('"')?;
        if exe.is_empty() {
            return None;
        }
        return Some(std::path::PathBuf::from(exe));
    }
    let exe = command.split_whitespace().next()?;
    Some(std::path::PathBuf::from(exe))
}

/// Baca status default dari UserChoice Windows.
#[cfg(windows)]
pub fn status() -> DefaultStatus {
    let registered =
        win::get_string(r"Software\RegisteredApplications", Some("YukiSurf")).is_some();
    if !registered {
        return DefaultStatus::NotRegistered;
    }
    let is_default = |scheme: &str| {
        win::get_string(
            &format!(
                r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\{scheme}\UserChoice"
            ),
            Some("ProgId"),
        )
        .is_some_and(|progid| progid == PROG_ID)
    };
    if is_default("http") && is_default("https") {
        DefaultStatus::Default
    } else {
        DefaultStatus::RegisteredNotDefault
    }
}

#[cfg(not(windows))]
pub fn status() -> DefaultStatus {
    DefaultStatus::Unknown
}

/// Buka Pengaturan Windows > Aplikasi default, langsung ke
/// entri YukiSurf bila Windows mendukung deep link-nya
/// (`registeredAppUser`), cadangan halaman umumnya. Pilihan
/// akhir tetap klik pengguna — itu aturan Windows 11.
pub fn open_default_apps_settings() -> Result<(), String> {
    crate::web::open_external("ms-settings:defaultapps?registeredAppUser=YukiSurf")
        .or_else(|_| crate::web::open_external("ms-settings:defaultapps"))
}

#[cfg(windows)]
mod win {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
        REG_VALUE_TYPE,
    };

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    pub fn set_string(subkey: &str, name: Option<&str>, value: &str) -> Result<(), String> {
        let subkey_w = wide(subkey);
        let mut key = HKEY::default();
        let created = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey_w.as_ptr()),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut key,
                None,
            )
        };
        if created != ERROR_SUCCESS {
            return Err(format!(
                "Browser default: gagal membuat kunci {subkey} (kode {})",
                created.0
            ));
        }
        let name_w = name.map(wide);
        let value_w = wide(value);
        let bytes: Vec<u8> = value_w.iter().flat_map(|u| u.to_le_bytes()).collect();
        let set = unsafe {
            RegSetValueExW(
                key,
                name_w
                    .as_ref()
                    .map(|n| PCWSTR(n.as_ptr()))
                    .unwrap_or(PCWSTR::null()),
                None,
                REG_SZ,
                Some(&bytes),
            )
        };
        unsafe {
            let _ = RegCloseKey(key);
        }
        if set == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!(
                "Browser default: gagal menulis {subkey} (kode {})",
                set.0
            ))
        }
    }

    pub fn get_string(subkey: &str, name: Option<&str>) -> Option<String> {
        let subkey_w = wide(subkey);
        let mut key = HKEY::default();
        let opened = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey_w.as_ptr()),
                None,
                KEY_READ,
                &mut key,
            )
        };
        if opened != ERROR_SUCCESS {
            return None;
        }
        let name_w = name.map(wide);
        let name_ptr = name_w
            .as_ref()
            .map(|n| PCWSTR(n.as_ptr()))
            .unwrap_or(PCWSTR::null());
        let mut kind = REG_VALUE_TYPE::default();
        let mut size = 0u32;
        let sized = unsafe {
            RegQueryValueExW(key, name_ptr, None, Some(&mut kind), None, Some(&mut size))
        };
        if sized != ERROR_SUCCESS || size == 0 || size > 64 * 1024 {
            unsafe {
                let _ = RegCloseKey(key);
            }
            return None;
        }
        let mut buffer = vec![0u8; size as usize];
        let read = unsafe {
            RegQueryValueExW(
                key,
                name_ptr,
                None,
                Some(&mut kind),
                Some(buffer.as_mut_ptr()),
                Some(&mut size),
            )
        };
        unsafe {
            let _ = RegCloseKey(key);
        }
        if read != ERROR_SUCCESS {
            return None;
        }
        let units: Vec<u16> = buffer[..size as usize]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .take_while(|unit| *unit != 0)
            .collect();
        Some(String::from_utf16_lossy(&units))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn registry_entries_cover_capabilities_and_progid() {
        let entries = registry_entries(&PathBuf::from(
            r"C:\Users\Gede\AppData\Local\Programs\YukiSurf\YukiSurf.exe",
        ));
        let find = |key: &str, name: Option<&str>| {
            entries
                .iter()
                .find(|(k, n, _)| k == key && n.as_deref() == name)
                .map(|(_, _, v)| v.clone())
        };
        assert_eq!(
            find(
                r"Software\Clients\StartMenuInternet\YukiSurf\Capabilities\URLAssociations",
                Some("https")
            )
            .as_deref(),
            Some(PROG_ID)
        );
        assert_eq!(
            find(
                r"Software\Clients\StartMenuInternet\YukiSurf\Capabilities\FileAssociations",
                Some(".html")
            )
            .as_deref(),
            Some(PROG_ID)
        );
        assert_eq!(
            find(r"Software\Classes\YukiSurfHTML\shell\open\command", None).as_deref(),
            Some(r#""C:\Users\Gede\AppData\Local\Programs\YukiSurf\YukiSurf.exe" "%1""#)
        );
        assert_eq!(
            find(r"Software\RegisteredApplications", Some("YukiSurf")).as_deref(),
            Some(r"Software\Clients\StartMenuInternet\YukiSurf\Capabilities")
        );
        // Semua kunci di HKCU (relatif, tanpa hive) dan tidak ada
        // yang menyentuh UserChoice — itu wilayah Windows.
        assert!(entries.iter().all(|(k, _, _)| !k.contains("UserChoice")));
        assert!(entries.iter().all(|(k, _, _)| k.starts_with("Software\\")));
    }

    #[test]
    fn parse_command_exe_reads_quoted_path() {
        assert_eq!(
            parse_command_exe(r#""C:\My Apps\YukiSurf.exe" "%1""#),
            Some(PathBuf::from(r"C:\My Apps\YukiSurf.exe"))
        );
        assert_eq!(parse_command_exe(""), None);
    }
}
