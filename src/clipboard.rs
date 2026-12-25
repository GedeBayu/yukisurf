//! Clipboard sistem + logika tempel murni untuk address bar.
//!
//! Akar bug milestone <= 2: eframe dibangun tanpa feature
//! `clipboard`, sehingga egui-winit hanya memakai clipboard internal
//! aplikasi — Ctrl+V dari aplikasi lain kosong dan `copy_text`
//! tidak pernah sampai ke clipboard Windows. Feature itu kini
//! diaktifkan (arboard), dan tombol "Salin log" memakai jalur
//! native Windows di bawah ini sebagai jalur utama yang bisa
//! melaporkan sukses/gagal (pola FerraTune), dengan `copy_text`
//! sebagai cadangan.

/// Bersihkan teks tempelan untuk kolom satu baris ala browser:
/// baris baru dibuang (URL hasil salin sering membawa `\r\n`).
pub fn sanitize_paste(text: &str) -> String {
    text.chars().filter(|c| *c != '\r' && *c != '\n').collect()
}

/// Ganti rentang seleksi (indeks karakter, urutan bebas, di-clamp)
/// dengan `insert`. Mengembalikan teks baru dan posisi kursor
/// (indeks karakter) tepat di akhir teks yang disisipkan.
pub fn apply_edit(text: &str, start: usize, end: usize, insert: &str) -> (String, usize) {
    let chars: Vec<char> = text.chars().collect();
    let lo = start.min(end).min(chars.len());
    let hi = start.max(end).min(chars.len());
    let mut out: String = chars[..lo].iter().collect();
    out.push_str(insert);
    let cursor = lo + insert.chars().count();
    out.extend(&chars[hi..]);
    (out, cursor)
}

/// Teks pada rentang seleksi (indeks karakter, urutan bebas).
pub fn selection_text(text: &str, start: usize, end: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let lo = start.min(end).min(chars.len());
    let hi = start.max(end).min(chars.len());
    chars[lo..hi].iter().collect()
}

#[cfg(windows)]
const CF_UNICODETEXT: u32 = 13;

/// Buka clipboard dengan beberapa percobaan: aplikasi lain bisa
/// memegangnya sesaat (mis. pengelola clipboard).
#[cfg(windows)]
unsafe fn open_clipboard_retry() -> bool {
    use windows::Win32::System::DataExchange::OpenClipboard;
    for attempt in 0..5 {
        if OpenClipboard(None).is_ok() {
            return true;
        }
        if attempt < 4 {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    false
}

/// Salin teks ke clipboard Windows secara native.
/// Mengembalikan `false` bila gagal di tahap mana pun.
#[cfg(windows)]
pub fn copy_text(text: &str) -> bool {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    unsafe {
        if !open_clipboard_retry() {
            return false;
        }
        let _ = EmptyClipboard();
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let bytes = wide.len() * 2;
        let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, bytes) else {
            let _ = CloseClipboard();
            return false;
        };
        let ptr = GlobalLock(mem) as *mut u16;
        if ptr.is_null() {
            let _ = GlobalFree(Some(mem));
            let _ = CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = GlobalUnlock(mem);
        // Setelah SetClipboardData sukses, kepemilikan memori pindah
        // ke sistem; bila gagal, kita yang membebaskannya.
        let ok = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(mem.0))).is_ok();
        if !ok {
            let _ = GlobalFree(Some(mem));
        }
        let _ = CloseClipboard();
        ok
    }
}

#[cfg(not(windows))]
pub fn copy_text(_text: &str) -> bool {
    false
}

/// Baca teks dari clipboard Windows (untuk menu klik-kanan Tempel).
#[cfg(windows)]
pub fn read_text() -> Option<String> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT).is_err() {
            return None;
        }
        if !open_clipboard_retry() {
            return None;
        }
        let result = (|| {
            let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
            let mem = HGLOBAL(handle.0);
            let ptr = GlobalLock(mem) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let max_units = GlobalSize(mem) / 2;
            let mut len = 0usize;
            while len < max_units && *ptr.add(len) != 0 {
                len += 1;
            }
            let units = std::slice::from_raw_parts(ptr, len);
            let text = String::from_utf16_lossy(units);
            let _ = GlobalUnlock(mem);
            Some(text)
        })();
        let _ = CloseClipboard();
        result
    }
}

#[cfg(not(windows))]
pub fn read_text() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_removes_newlines() {
        assert_eq!(
            sanitize_paste("https://youtube.com/\r\n"),
            "https://youtube.com/"
        );
        assert_eq!(sanitize_paste("a\nb\rc"), "abc");
        assert_eq!(sanitize_paste("tetap sama"), "tetap sama");
    }

    #[test]
    fn paste_replaces_selection_cursor_at_end() {
        // Seleksi seluruh URL lama ditimpa tempelan (kasus pengguna:
        // Ctrl+L lalu Ctrl+V ID channel).
        let (text, cursor) = apply_edit(
            "https://www.youtube.com/",
            0,
            24,
            "UCjYFr_oAtZluwaf4y7j4tbw",
        );
        assert_eq!(text, "UCjYFr_oAtZluwaf4y7j4tbw");
        assert_eq!(cursor, 24);
        // Sisip di tengah tanpa seleksi.
        let (text, cursor) = apply_edit("youtube.com", 7, 7, "music.");
        assert_eq!(text, "youtubemusic..com");
        assert_eq!(cursor, 13);
        // Rentang terbalik (seleksi dari kanan ke kiri) tetap benar.
        let (text, cursor) = apply_edit("abcdef", 4, 1, "X");
        assert_eq!(text, "aXef");
        assert_eq!(cursor, 2);
        // Indeks di luar batas di-clamp, unicode dihitung per karakter.
        let (text, cursor) = apply_edit("❄a", 99, 99, "b");
        assert_eq!(text, "❄ab");
        assert_eq!(cursor, 3);
    }

    #[test]
    fn selection_slice() {
        assert_eq!(selection_text("abcdef", 1, 4), "bcd");
        assert_eq!(selection_text("abcdef", 4, 1), "bcd");
        assert_eq!(selection_text("abcdef", 2, 2), "");
        assert_eq!(selection_text("❄abc", 1, 3), "ab");
    }
}
