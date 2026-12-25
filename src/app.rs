//! Shell egui YukiSurf: tab strip, toolbar, halaman tab baru,
//! pengaturan, dan log. Halaman web dirender WebView2 sebagai jendela
//! anak di bawah toolbar; panel egui menyembunyikan controller aktif
//! supaya tidak ada masalah airspace (panel tertutup halaman web).

use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use crate::address::{fallback_title, resolve_input, SearchEngine, NEW_TAB_URL};
use crate::store::{Config, Session, SessionTab, Store};
use crate::theme;
use crate::updater::{self, Release, UpdateEvent};
use crate::web::{Engine, EventTx, Shortcut, TabView, WebEvent};

const RUNTIME_DOWNLOAD_URL: &str = "https://developer.microsoft.com/en-us/microsoft-edge/webview2/";

struct Tab {
    id: u64,
    url: String,
    title: String,
    loading: bool,
    can_back: bool,
    can_forward: bool,
    view: Option<TabView>,
    favicon: Option<egui::TextureHandle>,
    last_bounds: Option<(i32, i32, i32, i32)>,
    last_visible: bool,
}

impl Tab {
    fn new(id: u64, url: String, title: String) -> Tab {
        Tab {
            id,
            title: if title.trim().is_empty() {
                fallback_title(&url)
            } else {
                title
            },
            url,
            loading: false,
            can_back: false,
            can_forward: false,
            view: None,
            favicon: None,
            last_bounds: None,
            last_visible: false,
        }
    }

    fn is_new_tab(&self) -> bool {
        self.url.is_empty() || self.url == NEW_TAB_URL
    }
}

#[derive(PartialEq)]
enum Panel {
    None,
    Settings,
}

enum RuntimeState {
    Unknown,
    Ready,
    Missing(String),
    Failed(String),
}

pub struct YukiSurfApp {
    store: Store,
    config: Config,
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
    address_text: String,
    address_id: egui::Id,
    new_tab_address_id: egui::Id,
    focus_address: bool,
    panel: Panel,
    log: Vec<String>,
    engine: Option<Engine>,
    runtime: RuntimeState,
    hwnd: Option<isize>,
    tx: EventTx,
    rx: Receiver<WebEvent>,
    session_dirty_since: Option<Instant>,
    window_title: String,
    // Updater (milestone 1.1): dua klik, log live, worker thread.
    update_rx: Option<Receiver<UpdateEvent>>,
    checking_update: bool,
    installing_update: bool,
    update_available: Option<Release>,
    update_status: Option<String>,
    update_log: Vec<String>,
    update_progress: Option<(u64, Option<u64>)>,
    notes_expanded: bool,
    last_update_check: Option<Instant>,
}

impl YukiSurfApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> YukiSurfApp {
        theme::apply(&cc.egui_ctx);
        let (store, notes) = Store::open();
        let (config, config_notes) = store.load_config();
        let (session, session_notes) = store.load_session();
        let (tx, rx) = mpsc::channel();

        let mut app = YukiSurfApp {
            store,
            config,
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
            address_text: String::new(),
            address_id: egui::Id::unique("yukisurf-address"),
            new_tab_address_id: egui::Id::unique("yukisurf-new-tab-address"),
            focus_address: false,
            panel: Panel::None,
            log: Vec::new(),
            engine: None,
            runtime: RuntimeState::Unknown,
            hwnd: None,
            tx,
            rx,
            session_dirty_since: None,
            window_title: String::new(),
            update_rx: None,
            checking_update: false,
            installing_update: false,
            update_available: None,
            update_status: None,
            update_log: Vec::new(),
            update_progress: None,
            notes_expanded: false,
            last_update_check: None,
        };
        for note in notes.into_iter().chain(config_notes).chain(session_notes) {
            app.log_line(note);
        }
        app.log_line(format!(
            "YukiSurf dibuka. Folder data: {}",
            app.store.dir.display()
        ));
        if updater::cleanup_old_exe() {
            app.update_log_line("Exe versi lama sisa pembaruan dibersihkan.".to_string());
        }

        if app.config.restore_session && !session.tabs.is_empty() {
            for tab in session.tabs {
                let id = app.alloc_id();
                // Controller dibuat malas saat tab pertama diaktifkan:
                // hemat RAM dan siap untuk tab tidur / Mode Beku nanti.
                app.tabs.push(Tab::new(id, tab.url, tab.title));
            }
            app.active = session.active.min(app.tabs.len() - 1);
            app.log_line(format!("Sesi dipulihkan: {} tab.", app.tabs.len()));
        } else {
            let id = app.alloc_id();
            app.tabs.push(Tab::new(id, String::new(), String::new()));
            app.focus_address = true;
        }
        app.sync_address_text();
        if app.config.auto_update_check {
            app.start_update_check(&cc.egui_ctx, true);
        }
        app
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn log_line(&mut self, message: String) {
        let line = format!("[{}] {}", crate::store::timestamp(), message);
        self.store.append_log(&line);
        push_capped(&mut self.log, line, 600);
    }

    /// Baris log pembaruan: tampil di bagian Pembaruan sekaligus
    /// masuk log diagnostik utama dan berkas log.
    fn update_log_line(&mut self, message: String) {
        let line = format!("[{}] {}", crate::store::timestamp(), message);
        self.store.append_log(&line);
        push_capped(&mut self.log, line.clone(), 600);
        push_capped(&mut self.update_log, line, 300);
    }

    /// Klik pertama: periksa pembaruan di worker thread. Hasil cek
    /// yang masih segar (<1 menit) dipakai ulang dari cache supaya
    /// klik beruntun tidak membakar kuota API GitHub.
    fn start_update_check(&mut self, ctx: &egui::Context, automatic: bool) {
        if self.checking_update || self.installing_update {
            return;
        }
        if !automatic {
            if let Some(last) = self.last_update_check {
                if last.elapsed() < Duration::from_secs(60) {
                    self.update_log_line(
                        "Hasil pemeriksaan terakhir masih segar (kurang dari 1 menit), \
                         memakai hasil tersimpan."
                            .to_string(),
                    );
                    return;
                }
            }
        }
        self.checking_update = true;
        if automatic {
            self.update_log_line("Memeriksa pembaruan otomatis saat aplikasi dibuka…".into());
        }
        let (tx, rx) = mpsc::channel::<UpdateEvent>();
        self.update_rx = Some(rx);
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("yukisurf-update-check".into())
            .spawn(move || {
                let result = updater::check_for_update(&tx);
                let _ = tx.send(UpdateEvent::CheckDone(result));
                ctx.request_repaint();
            });
        if let Err(e) = spawned {
            self.checking_update = false;
            self.update_status = Some(format!("Gagal memulai pemeriksaan: {e}"));
            self.update_log_line(format!("Gagal memulai pemeriksaan pembaruan: {e}"));
        }
    }

    /// Klik kedua: unduh dan pasang di worker thread. Tidak ada
    /// unduhan sebelum klik ini.
    fn start_update_install(&mut self, ctx: &egui::Context) {
        let Some(release) = self.update_available.clone() else {
            return;
        };
        if self.installing_update || self.checking_update {
            return;
        }
        self.installing_update = true;
        self.update_progress = None;
        self.update_log_line(format!(
            "Pengguna menekan \"Unduh dan pasang\" untuk versi {}.",
            release.version()
        ));
        let (tx, rx) = mpsc::channel::<UpdateEvent>();
        self.update_rx = Some(rx);
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("yukisurf-update-install".into())
            .spawn(move || {
                let result = updater::download_and_install(&release, &tx);
                let _ = tx.send(UpdateEvent::InstallDone(result));
                ctx.request_repaint();
            });
        if let Err(e) = spawned {
            self.installing_update = false;
            self.update_status = Some(format!("Gagal memulai pemasangan: {e}"));
            self.update_log_line(format!("Gagal memulai pemasangan pembaruan: {e}"));
        }
    }

    fn drain_update_events(&mut self) {
        let Some(rx) = self.update_rx.take() else {
            return;
        };
        let mut keep_rx = true;
        while let Ok(event) = rx.try_recv() {
            match event {
                UpdateEvent::Log(message) => self.update_log_line(message),
                UpdateEvent::Progress { downloaded, total } => {
                    self.update_progress = Some((downloaded, total));
                }
                UpdateEvent::CheckDone(result) => {
                    self.checking_update = false;
                    keep_rx = false;
                    match result {
                        Ok(Some(release)) => {
                            self.last_update_check = Some(Instant::now());
                            self.update_status =
                                Some(format!("Pembaruan tersedia: {}", release.name));
                            self.update_available = Some(release);
                            self.notes_expanded = false;
                        }
                        Ok(None) => {
                            self.last_update_check = Some(Instant::now());
                            self.update_status = Some(format!(
                                "Sudah versi terbaru ({})",
                                updater::CURRENT_VERSION
                            ));
                            self.update_available = None;
                        }
                        Err(e) => {
                            self.update_status = Some(format!("Gagal memeriksa pembaruan: {e}"));
                            self.update_log_line(format!("Pemeriksaan pembaruan gagal: {e}"));
                        }
                    }
                }
                UpdateEvent::InstallDone(result) => {
                    self.installing_update = false;
                    self.update_progress = None;
                    keep_rx = false;
                    match result {
                        Ok(()) => {
                            // Instance baru sudah dibuka updater;
                            // simpan sesi/pengaturan lalu keluar.
                            self.save_session();
                            self.save_config();
                            self.update_log_line(
                                "Menutup versi lama; YukiSurf versi baru sudah berjalan."
                                    .to_string(),
                            );
                            std::process::exit(0);
                        }
                        Err(e) => {
                            self.update_status = Some(format!("Pembaruan gagal: {e}"));
                        }
                    }
                }
            }
        }
        if keep_rx {
            self.update_rx = Some(rx);
        }
    }

    fn save_config(&mut self) {
        if let Err(e) = self.store.save_config(&self.config) {
            self.log_line(format!("Gagal menyimpan pengaturan: {e}"));
        }
    }

    fn mark_session_dirty(&mut self) {
        if self.session_dirty_since.is_none() {
            self.session_dirty_since = Some(Instant::now());
        }
    }

    fn save_session(&mut self) {
        let session = Session {
            tabs: self
                .tabs
                .iter()
                .map(|t| SessionTab {
                    url: if t.is_new_tab() {
                        String::new()
                    } else {
                        t.url.clone()
                    },
                    title: t.title.clone(),
                })
                .collect(),
            active: self.active,
        };
        if let Err(e) = self.store.save_session(&session) {
            self.log_line(format!("Gagal menyimpan sesi: {e}"));
        }
        self.session_dirty_since = None;
    }

    fn sync_address_text(&mut self) {
        if let Some(tab) = self.tabs.get(self.active) {
            self.address_text = if tab.is_new_tab() {
                String::new()
            } else {
                tab.url.clone()
            };
        }
    }

    fn active_tab(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    /// Buat controller tab bila belum ada (lazy). Mengembalikan true
    /// bila tab siap dinavigasi.
    fn ensure_view(&mut self, index: usize) -> bool {
        if self.tabs[index].view.is_some() {
            return true;
        }
        let Some(engine) = self.engine.as_ref() else {
            return false;
        };
        let id = self.tabs[index].id;
        // Controller dibuat kosong; navigasi dilakukan pemanggil supaya
        // urutan handler terpasang dulu sebelum halaman dimuat.
        match engine.create_tab(id, "") {
            Ok(view) => {
                self.tabs[index].view = Some(view);
                self.tabs[index].last_visible = false;
                self.tabs[index].last_bounds = None;
                true
            }
            Err(e) => {
                self.log_line(format!("Gagal membuat tab web: {e}"));
                false
            }
        }
    }

    fn activate(&mut self, index: usize, focus_web: bool) {
        if index >= self.tabs.len() {
            return;
        }
        self.active = index;
        self.panel = Panel::None;
        self.sync_address_text();
        self.mark_session_dirty();
        let needs_load = !self.tabs[index].is_new_tab() && self.tabs[index].view.is_none();
        if needs_load && self.ensure_view(index) {
            let url = self.tabs[index].url.clone();
            self.navigate_tab(index, &url);
        }
        if focus_web {
            if let Some(view) = self.tabs[index].view.as_ref() {
                if !self.tabs[index].is_new_tab() {
                    view.focus();
                }
            }
        }
    }

    fn new_tab(&mut self, url: Option<String>) {
        let id = self.alloc_id();
        let url = url.unwrap_or_default();
        let is_empty = url.is_empty();
        self.tabs.push(Tab::new(id, url, String::new()));
        let index = self.tabs.len() - 1;
        self.activate(index, !is_empty);
        if is_empty {
            self.focus_address = true;
        }
        self.mark_session_dirty();
    }

    fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        // Drop TabView menutup controller WebView2-nya.
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            let id = self.alloc_id();
            self.tabs.push(Tab::new(id, String::new(), String::new()));
            self.active = 0;
            self.focus_address = true;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        } else if index < self.active {
            self.active -= 1;
        }
        let active = self.active;
        self.activate(active, true);
        self.mark_session_dirty();
    }

    fn navigate_tab(&mut self, index: usize, url: &str) {
        if !self.ensure_view(index) {
            self.log_line(format!("Navigasi ditunda, mesin web belum siap: {url}"));
            return;
        }
        let tab = &mut self.tabs[index];
        tab.url = url.to_string();
        tab.loading = true;
        if let Some(view) = tab.view.as_ref() {
            if let Err(e) = view.navigate(url) {
                self.log_line(format!("Gagal navigasi: {e}"));
            }
        }
        if index == self.active {
            self.address_text = url.to_string();
        }
        self.mark_session_dirty();
    }

    fn submit_address(&mut self) {
        let input = self.address_text.clone();
        let Some(url) = resolve_input(&input, self.config.search_engine) else {
            return;
        };
        if url == NEW_TAB_URL {
            let index = self.active;
            let tab = &mut self.tabs[index];
            tab.url = String::new();
            tab.title = "Tab baru".to_string();
            tab.loading = false;
            self.address_text = String::new();
            self.focus_address = true;
            self.mark_session_dirty();
            return;
        }
        let index = self.active;
        self.navigate_tab(index, &url);
        if let Some(view) = self.tabs[index].view.as_ref() {
            view.focus();
        }
    }

    fn handle_shortcut(&mut self, shortcut: Shortcut) {
        match shortcut {
            Shortcut::NewTab => self.new_tab(None),
            Shortcut::CloseTab => {
                let index = self.active;
                self.close_tab(index);
            }
            Shortcut::FocusAddress => {
                self.panel = Panel::None;
                self.focus_address = true;
            }
            Shortcut::Reload => {
                if let Some(tab) = self.active_tab() {
                    if let Some(view) = tab.view.as_ref() {
                        view.reload();
                    }
                }
            }
            Shortcut::NextTab => {
                if !self.tabs.is_empty() {
                    let next = (self.active + 1) % self.tabs.len();
                    self.activate(next, true);
                }
            }
            Shortcut::PrevTab => {
                if !self.tabs.is_empty() {
                    let prev = (self.active + self.tabs.len() - 1) % self.tabs.len();
                    self.activate(prev, true);
                }
            }
            Shortcut::TabIndex(i) => {
                if i < self.tabs.len() {
                    self.activate(i, true);
                }
            }
        }
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                WebEvent::Title { id, title } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        if !title.trim().is_empty() {
                            tab.title = title;
                            self.mark_session_dirty();
                        }
                    }
                }
                WebEvent::Source { id, url } => {
                    let is_active = self.tabs.get(self.active).map(|t| t.id) == Some(id);
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        if !url.is_empty() && url != "about:blank" {
                            tab.url = url.clone();
                            if tab.title.is_empty() {
                                tab.title = fallback_title(&url);
                            }
                        }
                    }
                    if is_active && !ctx.memory(|m| m.has_focus(self.address_id)) {
                        self.sync_address_text();
                    }
                    self.mark_session_dirty();
                }
                WebEvent::NavStarting { id, url } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        tab.loading = true;
                        if !url.is_empty() {
                            tab.url = url;
                        }
                    }
                }
                WebEvent::NavCompleted { id, success, error } => {
                    let mut url = String::new();
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        tab.loading = false;
                        url = tab.url.clone();
                    }
                    if !success {
                        self.log_line(format!(
                            "Navigasi gagal: {url} ({})",
                            error.unwrap_or_else(|| "penyebab tidak diketahui".to_string())
                        ));
                    }
                }
                WebEvent::History {
                    id,
                    can_back,
                    can_forward,
                } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        tab.can_back = can_back;
                        tab.can_forward = can_forward;
                    }
                }
                WebEvent::NewWindow { url } => {
                    self.log_line(format!("Jendela baru dibuka sebagai tab: {url}"));
                    self.new_tab(Some(url));
                }
                WebEvent::PermissionDenied { kind, uri, .. } => {
                    self.log_line(format!(
                        "Izin ditolak (bawaan milestone ini): {kind} diminta {uri}"
                    ));
                }
                WebEvent::Download { message, .. } => {
                    self.log_line(message);
                }
                WebEvent::Favicon { id, png } => {
                    if let Ok(img) = image::load_from_memory(&png) {
                        let img = img
                            .resize(32, 32, image::imageops::FilterType::Triangle)
                            .to_rgba8();
                        let size = [img.width() as usize, img.height() as usize];
                        let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
                        let texture = ctx.load_texture(
                            format!("favicon-{id}"),
                            color,
                            egui::TextureOptions::LINEAR,
                        );
                        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                            tab.favicon = Some(texture);
                        }
                    }
                }
                WebEvent::ProcessFailed { id, kind } => {
                    let url = self
                        .tabs
                        .iter()
                        .find(|t| t.id == id)
                        .map(|t| t.url.clone())
                        .unwrap_or_default();
                    self.log_line(format!("Proses halaman gagal ({kind}): {url}"));
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        tab.loading = false;
                    }
                }
                WebEvent::Shortcut(shortcut) => self.handle_shortcut(shortcut),
                WebEvent::Log(message) => self.log_line(message),
            }
        }
    }

    fn init_engine_if_needed(&mut self, ctx: &egui::Context) {
        if matches!(self.runtime, RuntimeState::Unknown) {
            match Engine::runtime_version() {
                Ok(version) => {
                    self.log_line(format!("Mesin web siap, versi runtime {version}."));
                    self.runtime = RuntimeState::Ready;
                }
                Err(reason) => {
                    self.log_line(format!("Mesin web tidak tersedia: {reason}"));
                    self.runtime = RuntimeState::Missing(reason);
                }
            }
        }
        if self.engine.is_none()
            && matches!(self.runtime, RuntimeState::Ready)
            && self.hwnd.is_some()
        {
            let hwnd = self.hwnd.unwrap();
            match Engine::new(hwnd, self.store.profile_dir(), self.tx.clone(), ctx.clone()) {
                Ok(engine) => {
                    self.engine = Some(engine);
                    self.log_line("Mesin web terinisialisasi.".to_string());
                    // Muat tab aktif hasil restore sekarang; tab lain malas.
                    let active = self.active;
                    if !self.tabs[active].is_new_tab()
                        && self.tabs[active].view.is_none()
                        && self.ensure_view(active)
                    {
                        let url = self.tabs[active].url.clone();
                        self.navigate_tab(active, &url);
                    }
                }
                Err(e) => {
                    self.log_line(format!("Gagal menginisialisasi mesin web: {e}"));
                    self.runtime = RuntimeState::Failed(e);
                }
            }
        }
    }

    fn egui_shortcuts(&mut self, ctx: &egui::Context) {
        let address_focused = ctx.memory(|m| m.has_focus(self.address_id));
        let shortcut = ctx.input(|i| {
            let ctrl = i.modifiers.ctrl;
            let shift = i.modifiers.shift;
            if ctrl && i.key_pressed(egui::Key::T) {
                Some(Shortcut::NewTab)
            } else if ctrl && i.key_pressed(egui::Key::W) {
                Some(Shortcut::CloseTab)
            } else if ctrl && i.key_pressed(egui::Key::L) {
                Some(Shortcut::FocusAddress)
            } else if (ctrl && i.key_pressed(egui::Key::R)) || i.key_pressed(egui::Key::F5) {
                // Saat mengetik di address bar, R biasa bukan shortcut;
                // Ctrl+R dan F5 tetap reload.
                Some(Shortcut::Reload)
            } else if ctrl && shift && i.key_pressed(egui::Key::Tab) {
                Some(Shortcut::PrevTab)
            } else if ctrl && i.key_pressed(egui::Key::Tab) {
                Some(Shortcut::NextTab)
            } else if ctrl {
                [
                    egui::Key::Num1,
                    egui::Key::Num2,
                    egui::Key::Num3,
                    egui::Key::Num4,
                    egui::Key::Num5,
                    egui::Key::Num6,
                    egui::Key::Num7,
                    egui::Key::Num8,
                    egui::Key::Num9,
                ]
                .iter()
                .position(|k| i.key_pressed(*k))
                .map(Shortcut::TabIndex)
            } else {
                None
            }
        });
        if let Some(shortcut) = shortcut {
            // Ctrl+W/T/L saat mengetik tetap berlaku seperti browser lain.
            let _ = address_focused;
            self.handle_shortcut(shortcut);
        }
    }

    fn tab_strip(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // Aksen snowflake kecil di kiri.
            let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
            theme::snowflake(ui.painter(), rect.center(), 7.0, theme::ACCENT);

            let tab_area = (ui.available_width() - 190.0).max(160.0);
            let count = self.tabs.len().max(1) as f32;
            let tab_width = (tab_area / count).clamp(110.0, 210.0);
            let mut activate: Option<usize> = None;
            let mut close: Option<usize> = None;
            egui::ScrollArea::horizontal()
                .id_salt("tab-strip")
                .max_width(tab_area)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (index, tab) in self.tabs.iter().enumerate() {
                            let is_active = index == self.active;
                            let fill = if is_active {
                                egui::Color32::from_rgba_unmultiplied(127, 212, 255, 55)
                            } else {
                                egui::Color32::from_rgba_unmultiplied(127, 212, 255, 16)
                            };
                            let frame = egui::Frame::new()
                                .fill(fill)
                                .stroke(egui::Stroke::new(
                                    1.0,
                                    if is_active {
                                        theme::ACCENT
                                    } else {
                                        egui::Color32::from_rgba_unmultiplied(127, 212, 255, 45)
                                    },
                                ))
                                .corner_radius(egui::CornerRadius::same(10))
                                .inner_margin(egui::Margin::symmetric(7, 4));
                            frame.show(ui, |ui| {
                                ui.set_width(tab_width - 16.0);
                                ui.horizontal(|ui| {
                                    if tab.loading {
                                        ui.add(egui::Spinner::new().size(13.0));
                                    } else if let Some(favicon) = &tab.favicon {
                                        ui.add(
                                            egui::Image::new(favicon)
                                                .fit_to_exact_size(egui::vec2(15.0, 15.0)),
                                        );
                                    } else {
                                        let initial = tab
                                            .title
                                            .chars()
                                            .next()
                                            .unwrap_or('Y')
                                            .to_uppercase()
                                            .to_string();
                                        ui.label(
                                            egui::RichText::new(initial)
                                                .color(theme::ACCENT)
                                                .strong(),
                                        );
                                    }
                                    let title = if tab.title.is_empty() {
                                        "Tab baru".to_string()
                                    } else {
                                        tab.title.clone()
                                    };
                                    let label = ui.add(
                                        egui::Label::new(egui::RichText::new(title).color(
                                            if is_active {
                                                theme::TEXT
                                            } else {
                                                theme::TEXT_DIM
                                            },
                                        ))
                                        .truncate()
                                        .sense(egui::Sense::click()),
                                    );
                                    if label.clicked() {
                                        activate = Some(index);
                                    }
                                    if icon_button(ui, 16.0, true, "Tutup tab (Ctrl+W)", draw_x) {
                                        close = Some(index);
                                    }
                                });
                            });
                        }
                    });
                });
            if icon_button(ui, 24.0, true, "Tab baru (Ctrl+T)", draw_plus) {
                self.new_tab(None);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .selectable_label(self.panel == Panel::Settings, "Pengaturan")
                    .clicked()
                {
                    self.panel = if self.panel == Panel::Settings {
                        Panel::None
                    } else {
                        Panel::Settings
                    };
                }
                if ui.selectable_label(self.config.log_open, "Log").clicked() {
                    self.config.log_open = !self.config.log_open;
                    self.save_config();
                }
            });
            if let Some(index) = close {
                self.close_tab(index);
            } else if let Some(index) = activate {
                self.activate(index, true);
            }
        });
    }

    fn nav_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (can_back, can_forward, loading, is_new_tab) = self
                .tabs
                .get(self.active)
                .map(|t| (t.can_back, t.can_forward, t.loading, t.is_new_tab()))
                .unwrap_or((false, false, false, true));
            if icon_button(ui, 28.0, can_back, "Kembali", draw_chevron_left) {
                if let Some(view) = self.tabs[self.active].view.as_ref() {
                    view.back();
                }
            }
            if icon_button(ui, 28.0, can_forward, "Maju", draw_chevron_right) {
                if let Some(view) = self.tabs[self.active].view.as_ref() {
                    view.forward();
                }
            }
            if loading {
                if icon_button(ui, 28.0, true, "Berhenti", draw_x) {
                    if let Some(view) = self.tabs[self.active].view.as_ref() {
                        view.stop();
                    }
                    self.tabs[self.active].loading = false;
                }
            } else if icon_button(ui, 28.0, !is_new_tab, "Muat ulang (Ctrl+R)", draw_reload) {
                if let Some(view) = self.tabs[self.active].view.as_ref() {
                    view.reload();
                }
            }
            // Indikator https: titik ice-blue; http: titik peringatan.
            let url = self
                .tabs
                .get(self.active)
                .map(|t| t.url.clone())
                .unwrap_or_default();
            if url.starts_with("https://") {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(rect.center(), 4.0, theme::ACCENT);
            } else if url.starts_with("http://") {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 4.0, theme::WARN);
            }

            let response = ui.add_sized(
                [ui.available_width(), 28.0],
                egui::TextEdit::singleline(&mut self.address_text)
                    .id(self.address_id)
                    .hint_text("Cari atau ketik alamat")
                    .align(egui::Align2::LEFT_CENTER),
            );
            if self.focus_address && !is_new_tab {
                response.request_focus();
                select_all_address(ui.ctx(), self.address_id, &self.address_text);
                self.focus_address = false;
            }
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.submit_address();
            }
            if response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.sync_address_text();
                if let Some(view) = self.tabs[self.active].view.as_ref() {
                    view.focus();
                }
            }
        });
    }

    fn new_tab_page(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(48.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(54.0, 54.0), egui::Sense::hover());
            theme::snowflake(ui.painter(), rect.center(), 24.0, theme::ACCENT);
            ui.label(
                egui::RichText::new("YukiSurf")
                    .size(34.0)
                    .strong()
                    .color(theme::TEXT),
            );
            ui.label(egui::RichText::new("Tenang, ringan, bebas gangguan.").color(theme::TEXT_DIM));
            ui.add_space(18.0);
            let width = (ui.available_width() * 0.62).clamp(320.0, 640.0);
            let response = ui.add_sized(
                [width, 36.0],
                egui::TextEdit::singleline(&mut self.address_text)
                    .id(self.new_tab_address_id)
                    .hint_text(format!(
                        "Cari dengan {} atau ketik alamat",
                        self.config.search_engine.label()
                    ))
                    .align(egui::Align2::LEFT_CENTER),
            );
            if self.focus_address {
                response.request_focus();
                select_all_address(ui.ctx(), self.new_tab_address_id, &self.address_text);
                self.focus_address = false;
            }
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.submit_address();
                return;
            }
            ui.add_space(20.0);
            let links: [(&str, &str); 5] = [
                ("YouTube", "https://www.youtube.com"),
                ("YouTube Music", "https://music.youtube.com"),
                ("Spotify", "https://open.spotify.com"),
                ("GitHub", "https://github.com"),
                ("DuckDuckGo", "https://duckduckgo.com"),
            ];
            ui.horizontal(|ui| {
                let total = links.len() as f32 * 132.0;
                ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
                for (label, url) in links {
                    if ui
                        .add_sized([124.0, 40.0], egui::Button::new(label))
                        .clicked()
                    {
                        let index = self.active;
                        self.navigate_tab(index, url);
                        if let Some(view) = self.tabs[index].view.as_ref() {
                            view.focus();
                        }
                    }
                }
            });
        });
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .id_salt("settings-scroll")
            .show(ui, |ui| {
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("Pengaturan")
                                .size(24.0)
                                .strong()
                                .color(theme::TEXT),
                        );
                        ui.add_space(10.0);
                        theme::glass_card().show(ui, |ui| {
                            ui.set_width(520.0);
                            ui.label(egui::RichText::new("Mesin pencari").strong());
                            let mut changed = false;
                            for engine in [
                                SearchEngine::DuckDuckGo,
                                SearchEngine::Google,
                                SearchEngine::Bing,
                            ] {
                                if ui
                                    .radio_value(
                                        &mut self.config.search_engine,
                                        engine,
                                        engine.label(),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                            ui.add_space(8.0);
                            if ui
                                .checkbox(
                                    &mut self.config.restore_session,
                                    "Pulihkan tab dari sesi sebelumnya saat dibuka",
                                )
                                .changed()
                            {
                                changed = true;
                            }
                            if ui
                                .checkbox(&mut self.config.log_open, "Tampilkan panel log")
                                .changed()
                            {
                                changed = true;
                            }
                            if changed {
                                self.save_config();
                                self.log_line("Pengaturan disimpan.".to_string());
                            }
                        });
                        ui.add_space(12.0);
                        self.update_section(ui);
                        ui.add_space(12.0);
                        theme::glass_card().show(ui, |ui| {
                            ui.set_width(520.0);
                            ui.label(egui::RichText::new("Data").strong());
                            ui.label(
                                egui::RichText::new(format!(
                                    "Folder data: {}",
                                    self.store.dir.display()
                                ))
                                .color(theme::TEXT_DIM)
                                .small(),
                            );
                            let status = match &self.runtime {
                                RuntimeState::Ready => "Mesin web: siap",
                                RuntimeState::Missing(_) => "Mesin web: komponen belum ditemukan",
                                RuntimeState::Failed(_) => "Mesin web: gagal dimulai (lihat log)",
                                RuntimeState::Unknown => "Mesin web: memeriksa…",
                            };
                            ui.label(egui::RichText::new(status).color(theme::TEXT_DIM).small());
                            ui.label(
                                egui::RichText::new(
                                    "Izin kamera, mikrofon, lokasi, dan notifikasi saat ini \
                                     ditolak secara bawaan dan dicatat di log.",
                                )
                                .color(theme::TEXT_DIM)
                                .small(),
                            );
                        });
                        ui.add_space(16.0);
                    });
                });
            });
    }

    /// Bagian Pembaruan: dua klik — Periksa pembaruan, lalu Unduh
    /// dan pasang — lengkap catatan rilis dan log pembaruan live.
    /// Nomor versi hanya tampil di bagian ini.
    fn update_section(&mut self, ui: &mut egui::Ui) {
        theme::glass_card().show(ui, |ui| {
            ui.set_width(520.0);
            ui.label(egui::RichText::new("Pembaruan").strong());
            ui.label(
                egui::RichText::new(format!("Versi saat ini: {}", updater::CURRENT_VERSION))
                    .small()
                    .color(theme::TEXT_DIM),
            );
            let mut auto = self.config.auto_update_check;
            if ui
                .checkbox(&mut auto, "Periksa pembaruan otomatis saat aplikasi dibuka")
                .changed()
            {
                self.config.auto_update_check = auto;
                self.save_config();
                self.update_log_line(format!(
                    "Periksa pembaruan otomatis saat dibuka: {}.",
                    if auto { "menyala" } else { "mati" }
                ));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                // Klik pertama.
                let check_enabled = !self.checking_update && !self.installing_update;
                if ui
                    .add_enabled(check_enabled, egui::Button::new("Periksa pembaruan"))
                    .clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.start_update_check(&ctx, false);
                }
                // Klik kedua: hanya aktif bila ada versi lebih baru.
                let install_enabled = self.update_available.is_some()
                    && !self.installing_update
                    && !self.checking_update;
                if ui
                    .add_enabled(install_enabled, egui::Button::new("Unduh dan pasang"))
                    .clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.start_update_install(&ctx);
                }
                if self.checking_update {
                    ui.add(egui::Spinner::new().size(16.0));
                    ui.label(egui::RichText::new("Memeriksa…").color(theme::TEXT_DIM));
                } else if self.installing_update {
                    ui.add(egui::Spinner::new().size(16.0));
                    ui.label(egui::RichText::new("Mengunduh dan memasang…").color(theme::TEXT_DIM));
                }
            });
            if let Some((downloaded, total)) = self.update_progress {
                let (fraction, text) = match total {
                    Some(total) if total > 0 => (
                        downloaded as f32 / total as f32,
                        format!(
                            "{:.2} / {:.2} MB",
                            downloaded as f64 / 1_048_576.0,
                            total as f64 / 1_048_576.0
                        ),
                    ),
                    _ => (0.0, format!("{:.2} MB", downloaded as f64 / 1_048_576.0)),
                };
                ui.add(
                    egui::ProgressBar::new(fraction)
                        .desired_width(500.0)
                        .text(text),
                );
            }
            if let Some(status) = &self.update_status {
                ui.label(egui::RichText::new(status).color(theme::ACCENT));
            }
            if let Some(release) = self.update_available.clone() {
                if let Some(body) = release.body.as_deref().filter(|b| !b.trim().is_empty()) {
                    let label = if self.notes_expanded {
                        "–  Sembunyikan catatan rilis"
                    } else {
                        "+  Catatan rilis"
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(label).small().color(theme::TEXT_DIM),
                            )
                            .fill(egui::Color32::TRANSPARENT)
                            .stroke(egui::Stroke::NONE),
                        )
                        .clicked()
                    {
                        self.notes_expanded = !self.notes_expanded;
                    }
                    if self.notes_expanded {
                        egui::ScrollArea::vertical()
                            .id_salt("release-notes-scroll")
                            .max_height(180.0)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(body).small().color(theme::TEXT_DIM),
                                    )
                                    .selectable(true),
                                );
                            });
                    }
                }
            }
            ui.label(
                egui::RichText::new(
                    "Unduhan diverifikasi SHA-256 sebelum dipasang. \
                     Tidak ada pembaruan diam-diam.",
                )
                .small()
                .color(theme::TEXT_DIM),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Log pembaruan").strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Bersihkan").clicked() {
                        self.update_log.clear();
                        self.update_log_line("Log pembaruan dibersihkan.".to_string());
                    }
                    if ui.button("Salin log").clicked() {
                        ui.ctx().copy_text(self.update_log.join("\n"));
                    }
                });
            });
            egui::ScrollArea::vertical()
                .id_salt("update-log-scroll")
                .max_height(170.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    if self.update_log.is_empty() {
                        ui.label(
                            egui::RichText::new("Belum ada catatan pembaruan.")
                                .small()
                                .color(theme::TEXT_DIM),
                        );
                    }
                    for line in &self.update_log {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(line)
                                    .monospace()
                                    .small()
                                    .color(theme::TEXT_DIM),
                            )
                            .selectable(true),
                        );
                    }
                });
        });
    }

    fn runtime_missing_page(&mut self, ui: &mut egui::Ui, reason: &str) {
        ui.vertical_centered(|ui| {
            ui.add_space(60.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(54.0, 54.0), egui::Sense::hover());
            theme::snowflake(ui.painter(), rect.center(), 24.0, theme::WARN);
            ui.label(
                egui::RichText::new("Komponen web belum ditemukan")
                    .size(24.0)
                    .strong()
                    .color(theme::TEXT),
            );
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(
                    "YukiSurf membutuhkan komponen web resmi Microsoft agar halaman \
                     bisa ditampilkan. Di sebagian edisi Windows komponen ini belum \
                     terpasang. YukiSurf tidak menginstal apa pun otomatis.",
                )
                .color(theme::TEXT_DIM),
            );
            ui.label(
                egui::RichText::new(format!("Detail: {reason}"))
                    .color(theme::WARN)
                    .small(),
            );
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                let total = 430.0;
                ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
                if ui
                    .add_sized([260.0, 40.0], egui::Button::new("Unduh komponen web resmi"))
                    .clicked()
                {
                    match crate::web::open_external(RUNTIME_DOWNLOAD_URL) {
                        Ok(()) => self.log_line("Halaman unduh komponen web dibuka.".to_string()),
                        Err(e) => self.log_line(format!(
                            "Gagal membuka halaman unduh: {e}. Buka manual: {RUNTIME_DOWNLOAD_URL}"
                        )),
                    }
                }
                if ui
                    .add_sized([150.0, 40.0], egui::Button::new("Coba lagi"))
                    .clicked()
                {
                    self.runtime = RuntimeState::Unknown;
                    self.engine = None;
                    self.log_line("Memeriksa ulang komponen web…".to_string());
                }
            });
        });
    }

    fn log_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Log diagnostik").strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Tutup").clicked() {
                    self.config.log_open = false;
                    self.save_config();
                }
                if ui.button("Bersihkan").clicked() {
                    self.log.clear();
                    self.log_line("Log dibersihkan dari panel (berkas log tetap ada).".into());
                }
                if ui.button("Salin log").clicked() {
                    ui.ctx().copy_text(self.log.join("\n"));
                }
            });
        });
        egui::ScrollArea::vertical()
            .id_salt("log-scroll")
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for line in &self.log {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(line)
                                .monospace()
                                .small()
                                .color(theme::TEXT_DIM),
                        )
                        .selectable(true),
                    );
                }
            });
    }

    /// Samakan bounds/visibilitas controller dengan area konten egui.
    fn sync_views(&mut self, ctx: &egui::Context, content: egui::Rect) {
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let ppp = ctx.pixels_per_point();
        let bounds = (
            (content.min.x * ppp).round() as i32,
            (content.min.y * ppp).round() as i32,
            (content.width() * ppp).round() as i32,
            (content.height() * ppp).round() as i32,
        );
        for (index, tab) in self.tabs.iter_mut().enumerate() {
            let Some(view) = tab.view.as_ref() else {
                continue;
            };
            let visible = index == self.active
                && self.panel == Panel::None
                && !tab.is_new_tab()
                && !minimized
                && matches!(self.runtime, RuntimeState::Ready);
            if visible && tab.last_bounds != Some(bounds) {
                view.set_bounds(bounds.0, bounds.1, bounds.2, bounds.3);
                tab.last_bounds = Some(bounds);
            }
            if tab.last_visible != visible {
                view.set_visible(visible);
                tab.last_visible = visible;
            }
        }
    }
}

impl eframe::App for YukiSurfApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if self.hwnd.is_none() {
            self.hwnd = window_hwnd(frame);
        }
        self.drain_events(&ctx);
        self.drain_update_events();
        self.init_engine_if_needed(&ctx);
        self.egui_shortcuts(&ctx);

        // Judul jendela mengikuti tab aktif.
        let title = self
            .tabs
            .get(self.active)
            .map(|t| {
                if t.title.is_empty() || t.is_new_tab() {
                    "YukiSurf".to_string()
                } else {
                    format!("{} — YukiSurf", t.title)
                }
            })
            .unwrap_or_else(|| "YukiSurf".to_string());
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }

        egui::Panel::top("toolbar")
            .frame(theme::glass_bar())
            .show_separator_line(false)
            .show(ui, |ui| {
                self.tab_strip(ui);
                self.nav_bar(ui);
            });

        if self.config.log_open {
            egui::Panel::bottom("log-panel")
                .exact_size(190.0)
                .frame(theme::glass_bar())
                .show(ui, |ui| self.log_panel(ui));
        }

        let mut content_rect = egui::Rect::NOTHING;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG))
            .show(ui, |ui| {
                content_rect = ui.max_rect();
                match &self.runtime {
                    RuntimeState::Missing(reason) => {
                        let reason = reason.clone();
                        self.runtime_missing_page(ui, &reason);
                    }
                    RuntimeState::Failed(reason) => {
                        let reason = reason.clone();
                        self.runtime_missing_page(ui, &reason);
                    }
                    _ => {
                        if self.panel == Panel::Settings {
                            self.settings_page(ui);
                        } else if self
                            .tabs
                            .get(self.active)
                            .map(|t| t.is_new_tab())
                            .unwrap_or(true)
                        {
                            self.new_tab_page(ui);
                        } else {
                            // Area ini ditutupi controller WebView2.
                            ui.painter().rect_filled(
                                ui.max_rect(),
                                egui::CornerRadius::ZERO,
                                theme::BG,
                            );
                            if self.engine.is_none() {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(60.0);
                                    ui.add(egui::Spinner::new().size(28.0));
                                    ui.label(
                                        egui::RichText::new("Menyiapkan halaman…")
                                            .color(theme::TEXT_DIM),
                                    );
                                });
                            }
                        }
                    }
                }
            });

        if content_rect.is_positive() {
            self.sync_views(&ctx, content_rect);
        }

        // Simpan sesi dengan jeda singkat setelah perubahan terakhir.
        if let Some(since) = self.session_dirty_since {
            if since.elapsed() >= Duration::from_millis(800) {
                self.save_session();
            } else {
                ctx.request_repaint_after(Duration::from_millis(850));
            }
        }
        if self
            .tabs
            .get(self.active)
            .map(|t| t.loading)
            .unwrap_or(false)
            || self.checking_update
            || self.installing_update
        {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_session();
        self.save_config();
        self.log_line("YukiSurf ditutup, sesi disimpan.".to_string());
    }
}

#[cfg(windows)]
fn window_hwnd(frame: &eframe::Frame) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = frame.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
        _ => None,
    }
}

#[cfg(not(windows))]
fn window_hwnd(_frame: &eframe::Frame) -> Option<isize> {
    None
}

// --- Ikon digambar manual supaya tidak bergantung glyph font ---

fn icon_button(
    ui: &mut egui::Ui,
    size: f32,
    enabled: bool,
    tooltip: &str,
    draw: fn(&egui::Painter, egui::Rect, egui::Color32),
) -> bool {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), sense);
    let color = if !enabled {
        egui::Color32::from_rgba_unmultiplied(169, 188, 214, 90)
    } else if response.hovered() {
        theme::ACCENT
    } else {
        theme::TEXT
    };
    if enabled && response.hovered() {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(8),
            egui::Color32::from_rgba_unmultiplied(127, 212, 255, 45),
        );
    }
    draw(ui.painter(), rect.shrink(size * 0.28), color);
    let clicked = enabled && response.clicked();
    response.on_hover_text(tooltip);
    clicked
}

fn draw_chevron_left(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let stroke = egui::Stroke::new(2.0, color);
    painter.line_segment(
        [
            egui::pos2(rect.right(), rect.top()),
            egui::pos2(rect.left(), rect.center().y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::pos2(rect.left(), rect.center().y),
            egui::pos2(rect.right(), rect.bottom()),
        ],
        stroke,
    );
}

fn draw_chevron_right(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let stroke = egui::Stroke::new(2.0, color);
    painter.line_segment(
        [
            egui::pos2(rect.left(), rect.top()),
            egui::pos2(rect.right(), rect.center().y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::pos2(rect.right(), rect.center().y),
            egui::pos2(rect.left(), rect.bottom()),
        ],
        stroke,
    );
}

fn draw_x(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let stroke = egui::Stroke::new(1.8, color);
    painter.line_segment([rect.left_top(), rect.right_bottom()], stroke);
    painter.line_segment([rect.right_top(), rect.left_bottom()], stroke);
}

fn draw_plus(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let stroke = egui::Stroke::new(2.0, color);
    painter.line_segment(
        [
            egui::pos2(rect.center().x, rect.top()),
            egui::pos2(rect.center().x, rect.bottom()),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::pos2(rect.left(), rect.center().y),
            egui::pos2(rect.right(), rect.center().y),
        ],
        stroke,
    );
}

fn draw_reload(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let stroke = egui::Stroke::new(2.0, color);
    let center = rect.center();
    let radius = rect.width() / 2.0;
    // Busur 300 derajat mulai dari atas, plus mata panah di ujungnya.
    let mut points = Vec::new();
    for i in 0..=24 {
        let angle = -std::f32::consts::FRAC_PI_2 + (i as f32 / 24.0) * std::f32::consts::TAU * 0.83;
        points.push(center + egui::vec2(angle.cos(), angle.sin()) * radius);
    }
    painter.add(egui::Shape::line(points, stroke));
    let tip = center + egui::vec2(0.0, -radius);
    painter.line_segment(
        [tip, tip + egui::vec2(-radius * 0.55, -radius * 0.1)],
        stroke,
    );
    painter.line_segment(
        [tip, tip + egui::vec2(-radius * 0.1, radius * 0.55)],
        stroke,
    );
}

fn push_capped(lines: &mut Vec<String>, line: String, cap: usize) {
    lines.push(line);
    if lines.len() > cap {
        let excess = lines.len() - cap;
        lines.drain(..excess);
    }
}

/// Fokus address bar ala browser: seluruh teks langsung terseleksi
/// supaya bisa ditimpa ketikan baru (Ctrl+L).
fn select_all_address(ctx: &egui::Context, id: egui::Id, text: &str) {
    if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::select_all_str(text)));
        egui::TextEdit::store_state(ctx, id, state);
    }
}
