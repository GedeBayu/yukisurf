//! Toolbar atas sembunyi otomatis (milestone 4.1).
//!
//! Logika tampil/sembunyi murni (tanpa Win32/egui) supaya teruji
//! di Linux; shell memberi zona mouse + keadaan paksa-tampil dan
//! waktu monoton milidetik. Lapisan Windows hanya membaca posisi
//! kursor relatif area klien jendela: mouse di atas halaman
//! WebView2 (jendela anak) tidak sampai ke egui, jadi hover tepi
//! atas tidak bisa dideteksi dari event egui saja.
//!
//! Keputusan animasi: muncul/hilang INSTAN, tanpa geser. Toolbar
//! adalah panel egui sedangkan halaman adalah HWND anak WebView2
//! (airspace terpisah); menganimasikan tinggi panel berarti
//! me-resize bounds WebView2 tiap frame dan halaman ikut reflow/
//! berkedip. Instan bersih lebih baik daripada glitch.

/// Zona hover tepi atas jendela (poin egui) untuk memunculkan
/// toolbar yang sembunyi. Tipis supaya klik website di tepi atas
/// tidak terlalu terganggu, ditambah jeda singkat di bawah.
pub const TOP_EDGE_POINTS: f32 = 6.0;
/// Mouse harus bertahan di zona tepi atas selama ini sebelum
/// toolbar muncul (menghindari muncul tak sengaja saat mouse
/// melintas menuju title bar).
pub const REVEAL_DWELL_MS: u64 = 120;
/// Toolbar sembunyi setelah mouse meninggalkannya selama ini
/// (dan masa tenggang shortcut habis). Cukup lama untuk tidak
/// berkedip saat mouse di perbatasan.
pub const HIDE_DELAY_MS: u64 = 1_200;
/// Masa toolbar tetap tampil setelah dimunculkan shortcut
/// (Ctrl+L/tab baru/pindah tab) walau mouse tidak di toolbar.
pub const SHORTCUT_GRACE_MS: u64 = 1_600;

/// Di mana mouse berada relatif toolbar/jendela.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseZone {
    /// Di dalam toolbar yang sedang tampil (atau di title bar
    /// tepat di atasnya — drag jendela tidak boleh menyembunyikan
    /// toolbar di tengah gerakan).
    Toolbar,
    /// Di zona tipis tepi atas saat toolbar sembunyi.
    TopEdge,
    /// Di dalam jendela tapi di luar toolbar/zona tepi.
    Elsewhere,
    /// Di luar jendela / jendela tidak fokus / posisi tak terbaca.
    Outside,
}

/// Klasifikasikan posisi mouse (poin egui relatif sudut kiri-atas
/// area klien; y negatif = title bar di atas area klien).
pub fn classify_zone(
    pos: Option<(f32, f32)>,
    window_width: f32,
    window_height: f32,
    toolbar_visible: bool,
    toolbar_height: f32,
) -> MouseZone {
    let Some((x, y)) = pos else {
        return MouseZone::Outside;
    };
    if x < 0.0 || x > window_width || y > window_height {
        return MouseZone::Outside;
    }
    if y < 0.0 {
        // Title bar (drag/minimize/maximize/close): perlakukan
        // seperti toolbar supaya tidak sembunyi di tengah drag.
        return if y >= -56.0 {
            MouseZone::Toolbar
        } else {
            MouseZone::Outside
        };
    }
    if toolbar_visible && y <= toolbar_height {
        MouseZone::Toolbar
    } else if !toolbar_visible && y <= TOP_EDGE_POINTS {
        MouseZone::TopEdge
    } else {
        MouseZone::Elsewhere
    }
}

/// Masukan satu evaluasi tampil/sembunyi dari shell.
#[derive(Clone, Copy, Debug)]
pub struct ToolbarInput {
    /// Toggle pengguna menyala.
    pub enabled: bool,
    /// Tab website aktif yang boleh memakai seluruh jendela
    /// (bukan tab baru, bukan halaman bantuan runtime).
    pub eligible: bool,
    /// Keadaan yang memaksa toolbar tampil: panel Pengaturan/
    /// Log/perisai/izin/picker terbuka, address bar diedit,
    /// menu konteks terbuka.
    pub force_visible: bool,
    pub zone: MouseZone,
}

/// Keadaan toolbar sembunyi otomatis. `locked` = kunci tampil
/// Ctrl+Shift+H (sesi ini saja, tidak persisten: penyelamat
/// harus selalu bisa kembali ke otomatis setelah restart).
#[derive(Clone, Debug)]
pub struct ToolbarAutoHide {
    visible: bool,
    locked: bool,
    top_since: Option<u64>,
    away_since: Option<u64>,
    grace_until: u64,
}

impl Default for ToolbarAutoHide {
    fn default() -> Self {
        ToolbarAutoHide {
            visible: true,
            locked: false,
            top_since: None,
            away_since: None,
            grace_until: 0,
        }
    }
}

impl ToolbarAutoHide {
    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn locked(&self) -> bool {
        self.locked
    }

    /// Munculkan sekarang dan tahan selama `grace_ms` walau mouse
    /// tidak berada di toolbar (shortcut/pindah tab).
    pub fn reveal(&mut self, now_ms: u64, grace_ms: u64) {
        self.visible = true;
        self.top_since = None;
        self.away_since = Some(now_ms);
        self.grace_until = self.grace_until.max(now_ms.saturating_add(grace_ms));
    }

    /// Ctrl+Shift+H: kunci tampil <-> kembali otomatis.
    /// Mengembalikan keadaan kunci baru.
    pub fn toggle_lock(&mut self, now_ms: u64) -> bool {
        self.locked = !self.locked;
        if self.locked {
            self.reveal(now_ms, 0);
        } else {
            // Kembali otomatis: beri tenggang singkat supaya
            // toolbar tidak hilang seketika di bawah mouse yang
            // sedang membaca labelnya; mouse di toolbar tetap
            // menahannya lewat zona Toolbar.
            self.reveal(now_ms, 800);
        }
        self.locked
    }

    /// Evaluasi satu tick; mengembalikan toolbar tampil atau tidak.
    pub fn update(&mut self, input: ToolbarInput, now_ms: u64) -> bool {
        if !input.enabled || self.locked || !input.eligible || input.force_visible {
            self.visible = true;
            self.top_since = None;
            self.away_since = None;
            return true;
        }
        match input.zone {
            MouseZone::Toolbar => {
                self.visible = true;
                self.top_since = None;
                self.away_since = None;
            }
            MouseZone::TopEdge => {
                // Hanya berarti saat sembunyi; saat tampil zona ini
                // terklasifikasi Toolbar oleh classify_zone.
                let since = *self.top_since.get_or_insert(now_ms);
                if now_ms.saturating_sub(since) >= REVEAL_DWELL_MS {
                    self.visible = true;
                    self.top_since = None;
                    self.away_since = None;
                }
            }
            MouseZone::Elsewhere | MouseZone::Outside => {
                self.top_since = None;
                if self.visible {
                    let since = *self.away_since.get_or_insert(now_ms);
                    if now_ms.saturating_sub(since) >= HIDE_DELAY_MS && now_ms >= self.grace_until {
                        self.visible = false;
                        self.away_since = None;
                    }
                } else {
                    self.away_since = None;
                }
            }
        }
        self.visible
    }
}

/// Posisi kursor dalam poin egui relatif sudut kiri-atas area
/// klien jendela utama. Windows: GetCursorPos + ClientToScreen
/// (read-only). Platform lain: None, shell memakai posisi
/// pointer egui.
#[cfg(windows)]
pub fn cursor_client_points(hwnd: isize, pixels_per_point: f32) -> Option<(f32, f32)> {
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    if hwnd == 0 || pixels_per_point <= 0.0 {
        return None;
    }
    unsafe {
        let mut cursor = POINT::default();
        GetCursorPos(&mut cursor).ok()?;
        let mut origin = POINT::default();
        if !ClientToScreen(HWND(hwnd as *mut core::ffi::c_void), &mut origin).as_bool() {
            return None;
        }
        Some((
            (cursor.x - origin.x) as f32 / pixels_per_point,
            (cursor.y - origin.y) as f32 / pixels_per_point,
        ))
    }
}

#[cfg(not(windows))]
pub fn cursor_client_points(_hwnd: isize, _pixels_per_point: f32) -> Option<(f32, f32)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(zone: MouseZone) -> ToolbarInput {
        ToolbarInput {
            enabled: true,
            eligible: true,
            force_visible: false,
            zone,
        }
    }

    fn hidden_toolbar() -> ToolbarAutoHide {
        let mut toolbar = ToolbarAutoHide::default();
        assert!(toolbar.update(input(MouseZone::Elsewhere), 0));
        assert!(!toolbar.update(input(MouseZone::Elsewhere), HIDE_DELAY_MS));
        toolbar
    }

    #[test]
    fn hides_after_delay_and_hysteresis_at_border() {
        let mut toolbar = ToolbarAutoHide::default();
        // Mouse pergi: belum sembunyi sebelum jeda habis.
        assert!(toolbar.update(input(MouseZone::Elsewhere), 1_000));
        assert!(toolbar.update(input(MouseZone::Elsewhere), 1_000 + HIDE_DELAY_MS - 1));
        // Kembali ke toolbar di perbatasan: timer batal, tidak
        // berkedip.
        assert!(toolbar.update(input(MouseZone::Toolbar), 1_000 + HIDE_DELAY_MS));
        assert!(toolbar.update(input(MouseZone::Elsewhere), 3_000));
        assert!(toolbar.update(input(MouseZone::Elsewhere), 3_000 + HIDE_DELAY_MS - 1));
        assert!(!toolbar.update(input(MouseZone::Elsewhere), 3_000 + HIDE_DELAY_MS));
    }

    #[test]
    fn top_edge_hover_reveals_after_short_dwell() {
        let mut toolbar = hidden_toolbar();
        // Melintas sebentar di tepi atas: tidak muncul.
        assert!(!toolbar.update(input(MouseZone::TopEdge), 5_000));
        assert!(!toolbar.update(input(MouseZone::TopEdge), 5_000 + REVEAL_DWELL_MS - 1));
        assert!(!toolbar.update(input(MouseZone::Elsewhere), 5_200));
        // Bertahan di tepi atas: muncul setelah jeda singkat.
        assert!(!toolbar.update(input(MouseZone::TopEdge), 6_000));
        assert!(toolbar.update(input(MouseZone::TopEdge), 6_000 + REVEAL_DWELL_MS));
        // Mouse naik ke toolbar: tetap tampil tanpa batas waktu.
        assert!(toolbar.update(input(MouseZone::Toolbar), 60_000));
    }

    #[test]
    fn force_visible_and_ineligible_never_hide() {
        for (eligible, force) in [(false, false), (true, true), (false, true)] {
            let mut toolbar = hidden_toolbar();
            let shown = toolbar.update(
                ToolbarInput {
                    enabled: true,
                    eligible,
                    force_visible: force,
                    zone: MouseZone::Elsewhere,
                },
                100_000,
            );
            assert!(shown, "eligible={eligible} force={force}");
            // Dan tetap tampil selama keadaan itu berlangsung.
            assert!(toolbar.update(
                ToolbarInput {
                    enabled: true,
                    eligible,
                    force_visible: force,
                    zone: MouseZone::Outside,
                },
                200_000,
            ));
        }
        // Toggle mati: selalu tampil.
        let mut toolbar = hidden_toolbar();
        assert!(toolbar.update(
            ToolbarInput {
                enabled: false,
                ..input(MouseZone::Elsewhere)
            },
            300_000,
        ));
    }

    #[test]
    fn lock_keeps_visible_until_unlocked() {
        let mut toolbar = hidden_toolbar();
        assert!(toolbar.toggle_lock(10_000));
        assert!(toolbar.update(input(MouseZone::Elsewhere), 100_000));
        // Lepas kunci: tenggang singkat lalu sembunyi lagi bila
        // mouse tetap jauh.
        assert!(!toolbar.toggle_lock(100_000));
        assert!(toolbar.update(input(MouseZone::Elsewhere), 100_000 + 800));
        assert!(!toolbar.update(input(MouseZone::Elsewhere), 100_000 + HIDE_DELAY_MS));
    }

    #[test]
    fn shortcut_reveal_holds_for_grace() {
        let mut toolbar = hidden_toolbar();
        toolbar.reveal(10_000, SHORTCUT_GRACE_MS);
        // Mouse di website: jeda sembunyi biasa sudah lewat tapi
        // tenggang shortcut masih menahan.
        assert!(toolbar.update(input(MouseZone::Elsewhere), 10_000 + HIDE_DELAY_MS));
        assert!(!toolbar.update(input(MouseZone::Elsewhere), 10_000 + SHORTCUT_GRACE_MS));
    }

    #[test]
    fn classify_zone_edges_and_title_bar() {
        // Sembunyi: 6px teratas zona hover, di bawahnya website.
        assert_eq!(
            classify_zone(Some((100.0, 3.0)), 1280.0, 720.0, false, 78.0),
            MouseZone::TopEdge
        );
        assert_eq!(
            classify_zone(Some((100.0, 7.0)), 1280.0, 720.0, false, 78.0),
            MouseZone::Elsewhere
        );
        // Tampil: seluruh tinggi toolbar zona Toolbar.
        assert_eq!(
            classify_zone(Some((100.0, 70.0)), 1280.0, 720.0, true, 78.0),
            MouseZone::Toolbar
        );
        assert_eq!(
            classify_zone(Some((100.0, 90.0)), 1280.0, 720.0, true, 78.0),
            MouseZone::Elsewhere
        );
        // Title bar di atas area klien: jangan sembunyi saat drag.
        assert_eq!(
            classify_zone(Some((100.0, -20.0)), 1280.0, 720.0, true, 78.0),
            MouseZone::Toolbar
        );
        // Luar jendela / tidak terbaca.
        assert_eq!(
            classify_zone(Some((-5.0, 3.0)), 1280.0, 720.0, false, 78.0),
            MouseZone::Outside
        );
        assert_eq!(
            classify_zone(Some((100.0, 800.0)), 1280.0, 720.0, false, 78.0),
            MouseZone::Outside
        );
        assert_eq!(
            classify_zone(None, 1280.0, 720.0, false, 78.0),
            MouseZone::Outside
        );
    }
}
