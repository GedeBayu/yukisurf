//! Lapisan mesin web.
//!
//! Windows: WebView2 asli lewat `webview2-com` (API COM penuh, dibutuhkan
//! adblock milestone 2 untuk cegat request dan injeksi scriptlet).
//! Platform lain: stub dengan API yang sama supaya logika shell dan tes
//! tetap bisa dikompilasi/dijalankan di Linux. Stub TIDAK merender web;
//! UI menampilkan pemberitahuan jujur soal itu.

use std::path::PathBuf;
use std::sync::mpsc::Sender;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    NewTab,
    CloseTab,
    FocusAddress,
    Reload,
    NextTab,
    PrevTab,
    TabIndex(usize),
}

#[derive(Debug)]
#[allow(dead_code)]
pub enum WebEvent {
    Title {
        id: u64,
        title: String,
    },
    Source {
        id: u64,
        url: String,
    },
    NavStarting {
        id: u64,
        url: String,
    },
    NavCompleted {
        id: u64,
        success: bool,
        error: Option<String>,
    },
    History {
        id: u64,
        can_back: bool,
        can_forward: bool,
    },
    NewWindow {
        url: String,
    },
    PermissionDenied {
        id: u64,
        kind: String,
        uri: String,
    },
    Download {
        id: u64,
        message: String,
    },
    Favicon {
        id: u64,
        png: Vec<u8>,
    },
    ProcessFailed {
        id: u64,
        kind: String,
    },
    Shortcut(Shortcut),
    Log(String),
}

pub type EventTx = Sender<WebEvent>;

#[cfg(windows)]
fn emit(tx: &EventTx, ctx: &egui::Context, event: WebEvent) {
    let _ = tx.send(event);
    ctx.request_repaint();
}

/// Buka URL di browser bawaan sistem (untuk halaman unduh runtime).
pub fn open_external(url: &str) -> Result<(), String> {
    imp::open_external(url)
}

pub struct Engine {
    inner: imp::Engine,
}

impl Engine {
    /// Versi runtime WebView2 terpasang, atau alasan tidak tersedia.
    /// Di Windows LTSC runtime belum tentu ada; pemanggil menampilkan
    /// halaman bantuan, tidak menginstal apa pun otomatis.
    pub fn runtime_version() -> Result<String, String> {
        imp::runtime_version()
    }

    pub fn new(
        hwnd: isize,
        profile_dir: PathBuf,
        tx: EventTx,
        ctx: egui::Context,
    ) -> Result<Engine, String> {
        Ok(Engine {
            inner: imp::Engine::new(hwnd, profile_dir, tx, ctx)?,
        })
    }

    pub fn create_tab(&self, id: u64, url: &str) -> Result<TabView, String> {
        Ok(TabView {
            inner: self.inner.create_tab(id, url)?,
        })
    }
}

pub struct TabView {
    inner: imp::TabView,
}

impl TabView {
    pub fn navigate(&self, url: &str) -> Result<(), String> {
        self.inner.navigate(url)
    }
    pub fn back(&self) {
        self.inner.back()
    }
    pub fn forward(&self) {
        self.inner.forward()
    }
    pub fn reload(&self) {
        self.inner.reload()
    }
    pub fn stop(&self) {
        self.inner.stop()
    }
    /// Bounds dalam piksel fisik relatif jendela utama.
    pub fn set_bounds(&self, x: i32, y: i32, width: i32, height: i32) {
        self.inner.set_bounds(x, y, width, height)
    }
    pub fn set_visible(&self, visible: bool) {
        self.inner.set_visible(visible)
    }
    pub fn focus(&self) {
        self.inner.focus()
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn runtime_version() -> Result<String, String> {
        Err("Mesin web hanya tersedia di Windows.".to_string())
    }

    pub fn open_external(_url: &str) -> Result<(), String> {
        Err("Tidak didukung di platform ini.".to_string())
    }

    pub struct Engine;

    impl Engine {
        pub fn new(
            _hwnd: isize,
            _profile_dir: PathBuf,
            _tx: EventTx,
            _ctx: egui::Context,
        ) -> Result<Engine, String> {
            Err("Mesin web hanya tersedia di Windows.".to_string())
        }

        pub fn create_tab(&self, _id: u64, _url: &str) -> Result<TabView, String> {
            Err("Mesin web hanya tersedia di Windows.".to_string())
        }
    }

    pub struct TabView;

    impl TabView {
        pub fn navigate(&self, _url: &str) -> Result<(), String> {
            Ok(())
        }
        pub fn back(&self) {}
        pub fn forward(&self) {}
        pub fn reload(&self) {}
        pub fn stop(&self) {}
        pub fn set_bounds(&self, _x: i32, _y: i32, _w: i32, _h: i32) {}
        pub fn set_visible(&self, _visible: bool) {}
        pub fn focus(&self) {}
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::mpsc;

    use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
    use windows::core::{Interface, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{E_POINTER, HWND, RECT};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::LibraryLoader::LoadLibraryW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_SHIFT};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    fn wide(text: &str) -> Vec<u16> {
        OsStr::new(text)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn err_text(context: &str, e: impl std::fmt::Display) -> String {
        format!("{context}: {e}")
    }

    pub fn runtime_version() -> std::result::Result<String, String> {
        // webview2loader.dll dimuat dinamis oleh binding; kalau DLL-nya
        // saja tidak ada, jangan panggil fungsi loader sama sekali.
        let dll = wide("WebView2Loader.dll");
        unsafe {
            LoadLibraryW(PCWSTR::from_raw(dll.as_ptr()))
                .map_err(|e| format!("WebView2Loader.dll tidak ditemukan ({e})"))?;
            let mut version = PWSTR::null();
            GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut version)
                .map_err(|e| format!("runtime WebView2 tidak terdeteksi ({e})"))?;
            let version = take_pwstr(version);
            if version.trim().is_empty() {
                Err("runtime WebView2 tidak terdeteksi (versi kosong)".to_string())
            } else {
                Ok(version)
            }
        }
    }

    pub fn open_external(url: &str) -> std::result::Result<(), String> {
        let verb = wide("open");
        let target = wide(url);
        let result = unsafe {
            ShellExecuteW(
                None,
                PCWSTR::from_raw(verb.as_ptr()),
                PCWSTR::from_raw(target.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        // ShellExecuteW mengembalikan nilai > 32 bila berhasil.
        if (result.0 as isize) > 32 {
            Ok(())
        } else {
            Err(format!("ShellExecute gagal (kode {})", result.0 as isize))
        }
    }

    pub struct Engine {
        env: ICoreWebView2Environment,
        hwnd: HWND,
        tx: EventTx,
        ctx: egui::Context,
    }

    impl Engine {
        pub fn new(
            hwnd: isize,
            profile_dir: PathBuf,
            tx: EventTx,
            ctx: egui::Context,
        ) -> std::result::Result<Engine, String> {
            unsafe {
                // WebView2 butuh COM single-threaded apartment. S_FALSE
                // (sudah terinisialisasi STA oleh winit) itu wajar.
                let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                if hr.is_err() && hr != windows::Win32::Foundation::RPC_E_CHANGED_MODE {
                    return Err(format!("CoInitializeEx gagal: {hr:?}"));
                }
            }
            let profile = wide(&profile_dir.to_string_lossy());
            let (send, recv) = mpsc::channel();
            CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
                Box::new(move |handler| unsafe {
                    let options: ICoreWebView2EnvironmentOptions =
                        CoreWebView2EnvironmentOptions::default().into();
                    let lang = wide("id-ID");
                    let _ = options.SetLanguage(PCWSTR::from_raw(lang.as_ptr()));
                    CreateCoreWebView2EnvironmentWithOptions(
                        PCWSTR::null(),
                        PCWSTR::from_raw(profile.as_ptr()),
                        &options,
                        &handler,
                    )
                    .map_err(webview2_com::Error::WindowsError)
                }),
                Box::new(move |error_code, environment| {
                    error_code?;
                    let env = environment.ok_or_else(|| windows::core::Error::from(E_POINTER))?;
                    let _ = send.send(env);
                    Ok(())
                }),
            )
            .map_err(|e| err_text("membuat environment WebView2", e))?;
            let env = recv
                .recv()
                .map_err(|_| "environment WebView2 tidak merespons".to_string())?;
            Ok(Engine {
                env,
                hwnd: HWND(hwnd as *mut core::ffi::c_void),
                tx,
                ctx,
            })
        }

        pub fn create_tab(&self, id: u64, url: &str) -> std::result::Result<TabView, String> {
            let env = self.env.clone();
            let hwnd = self.hwnd;
            let (send, recv) = mpsc::channel();
            CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
                Box::new(move |handler| unsafe {
                    env.CreateCoreWebView2Controller(hwnd, &handler)
                        .map_err(webview2_com::Error::WindowsError)
                }),
                Box::new(move |error_code, controller| {
                    error_code?;
                    let controller =
                        controller.ok_or_else(|| windows::core::Error::from(E_POINTER))?;
                    let _ = send.send(controller);
                    Ok(())
                }),
            )
            .map_err(|e| err_text("membuat controller tab", e))?;
            let controller = recv
                .recv()
                .map_err(|_| "controller tab tidak merespons".to_string())?;
            let webview = unsafe { controller.CoreWebView2() }
                .map_err(|e| err_text("mengambil CoreWebView2", e))?;

            unsafe {
                if let Ok(settings) = webview.Settings() {
                    let _ = settings.SetIsStatusBarEnabled(false);
                    let _ = settings.SetAreDefaultContextMenusEnabled(true);
                    let _ = settings.SetAreDevToolsEnabled(true);
                    let _ = settings.SetIsZoomControlEnabled(true);
                    if let Ok(settings3) = settings.cast::<ICoreWebView2Settings3>() {
                        let _ = settings3.SetAreBrowserAcceleratorKeysEnabled(true);
                    }
                }
                let _ = controller.SetBounds(RECT {
                    left: 0,
                    top: 0,
                    right: 800,
                    bottom: 600,
                });
                let _ = controller.SetIsVisible(false);
            }

            register_handlers(id, &controller, &webview, &self.tx, &self.ctx);

            let tab = TabView {
                controller,
                webview,
            };
            if !url.is_empty() {
                tab.navigate(url)?;
            }
            Ok(tab)
        }
    }

    pub struct TabView {
        controller: ICoreWebView2Controller,
        webview: ICoreWebView2,
    }

    impl Drop for TabView {
        fn drop(&mut self) {
            unsafe {
                let _ = self.controller.Close();
            }
        }
    }

    impl TabView {
        pub fn navigate(&self, url: &str) -> std::result::Result<(), String> {
            let target = wide(url);
            unsafe { self.webview.Navigate(PCWSTR::from_raw(target.as_ptr())) }
                .map_err(|e| err_text(&format!("navigasi ke {url}"), e))
        }
        pub fn back(&self) {
            unsafe {
                let _ = self.webview.GoBack();
            }
        }
        pub fn forward(&self) {
            unsafe {
                let _ = self.webview.GoForward();
            }
        }
        pub fn reload(&self) {
            unsafe {
                let _ = self.webview.Reload();
            }
        }
        pub fn stop(&self) {
            unsafe {
                let _ = self.webview.Stop();
            }
        }
        pub fn set_bounds(&self, x: i32, y: i32, width: i32, height: i32) {
            unsafe {
                let _ = self.controller.SetBounds(RECT {
                    left: x,
                    top: y,
                    right: x + width.max(0),
                    bottom: y + height.max(0),
                });
            }
        }
        pub fn set_visible(&self, visible: bool) {
            unsafe {
                let _ = self.controller.SetIsVisible(visible);
            }
        }
        pub fn focus(&self) {
            unsafe {
                let _ = self
                    .controller
                    .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
        }
    }

    fn history_event(id: u64, webview: &ICoreWebView2) -> WebEvent {
        unsafe {
            let mut can_back = windows::core::BOOL::default();
            let mut can_forward = windows::core::BOOL::default();
            let _ = webview.CanGoBack(&mut can_back);
            let _ = webview.CanGoForward(&mut can_forward);
            WebEvent::History {
                id,
                can_back: can_back.as_bool(),
                can_forward: can_forward.as_bool(),
            }
        }
    }

    fn permission_kind_name(kind: COREWEBVIEW2_PERMISSION_KIND) -> String {
        let name = match kind.0 {
            1 => "mikrofon",
            2 => "kamera",
            3 => "lokasi",
            4 => "notifikasi",
            5 => "sensor lain",
            6 => "baca clipboard",
            7 => "unduhan otomatis berganda",
            8 => "baca/tulis berkas",
            9 => "putar otomatis",
            10 => "font lokal",
            11 => "MIDI",
            12 => "manajemen jendela",
            _ => "tidak dikenal",
        };
        format!("{name} ({})", kind.0)
    }

    fn register_handlers(
        id: u64,
        controller: &ICoreWebView2Controller,
        webview: &ICoreWebView2,
        tx: &EventTx,
        ctx: &egui::Context,
    ) {
        let mut token: i64 = 0;
        unsafe {
            // --- Navigasi ---
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let handler = NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut uri = PWSTR::null();
                        if args.Uri(&mut uri).is_ok() {
                            emit(
                                &tx,
                                &ctx,
                                WebEvent::NavStarting {
                                    id,
                                    url: take_pwstr(uri),
                                },
                            );
                        }
                    }
                    Ok(())
                }));
                let _ = webview.add_NavigationStarting(&handler, &mut token);
            }
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let handler =
                    NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                        let (mut success, mut error) = (true, None);
                        if let Some(args) = args {
                            let mut ok = windows::core::BOOL::default();
                            if args.IsSuccess(&mut ok).is_ok() {
                                success = ok.as_bool();
                            }
                            if !success {
                                let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                                if args.WebErrorStatus(&mut status).is_ok() {
                                    error = Some(format!("kode status web {}", status.0));
                                }
                            }
                        }
                        emit(&tx, &ctx, WebEvent::NavCompleted { id, success, error });
                        if let Some(sender) = sender {
                            emit(&tx, &ctx, history_event(id, &sender));
                        }
                        Ok(())
                    }));
                let _ = webview.add_NavigationCompleted(&handler, &mut token);
            }
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let handler = SourceChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(sender) = sender {
                        let mut uri = PWSTR::null();
                        if sender.Source(&mut uri).is_ok() {
                            emit(
                                &tx,
                                &ctx,
                                WebEvent::Source {
                                    id,
                                    url: take_pwstr(uri),
                                },
                            );
                        }
                        emit(&tx, &ctx, history_event(id, &sender));
                    }
                    Ok(())
                }));
                let _ = webview.add_SourceChanged(&handler, &mut token);
            }
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let handler = HistoryChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(sender) = sender {
                        emit(&tx, &ctx, history_event(id, &sender));
                    }
                    Ok(())
                }));
                let _ = webview.add_HistoryChanged(&handler, &mut token);
            }
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let handler =
                    DocumentTitleChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(sender) = sender {
                            let mut title = PWSTR::null();
                            if sender.DocumentTitle(&mut title).is_ok() {
                                emit(
                                    &tx,
                                    &ctx,
                                    WebEvent::Title {
                                        id,
                                        title: take_pwstr(title),
                                    },
                                );
                            }
                        }
                        Ok(())
                    }));
                let _ = webview.add_DocumentTitleChanged(&handler, &mut token);
            }
            // --- Jendela baru menjadi tab baru ---
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let handler = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut uri = PWSTR::null();
                        if args.Uri(&mut uri).is_ok() {
                            let url = take_pwstr(uri);
                            let _ = args.SetHandled(true);
                            emit(&tx, &ctx, WebEvent::NewWindow { url });
                        }
                    }
                    Ok(())
                }));
                let _ = webview.add_NewWindowRequested(&handler, &mut token);
            }
            // --- Izin: tolak default di milestone ini, catat di log ---
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let handler = PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut uri = PWSTR::null();
                        let uri = if args.Uri(&mut uri).is_ok() {
                            take_pwstr(uri)
                        } else {
                            String::new()
                        };
                        let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                        let _ = args.PermissionKind(&mut kind);
                        let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                        emit(
                            &tx,
                            &ctx,
                            WebEvent::PermissionDenied {
                                id,
                                kind: permission_kind_name(kind),
                                uri,
                            },
                        );
                    }
                    Ok(())
                }));
                let _ = webview.add_PermissionRequested(&handler, &mut token);
            }
            // --- Proses renderer gagal ---
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
                    let mut kind = String::from("tidak dikenal");
                    if let Some(args) = args {
                        let mut k = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                        if args.ProcessFailedKind(&mut k).is_ok() {
                            kind = format!("kode {}", k.0);
                        }
                    }
                    emit(&tx, &ctx, WebEvent::ProcessFailed { id, kind });
                    Ok(())
                }));
                let _ = webview.add_ProcessFailed(&handler, &mut token);
            }
            // --- Unduhan dasar ke folder Downloads ---
            if let Ok(webview4) = webview.cast::<ICoreWebView2_4>() {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let handler = DownloadStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        match handle_download_start(id, &args, &tx, &ctx) {
                            Ok(()) => {}
                            Err(message) => {
                                emit(&tx, &ctx, WebEvent::Download { id, message });
                            }
                        }
                    }
                    Ok(())
                }));
                let _ = webview4.add_DownloadStarting(&handler, &mut token);
            }
            // --- Favicon ---
            if let Ok(webview15) = webview.cast::<ICoreWebView2_15>() {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let webview15_clone = webview15.clone();
                let handler = FaviconChangedEventHandler::create(Box::new(move |_, _| {
                    let (tx2, ctx2) = (tx.clone(), ctx.clone());
                    let completed =
                        GetFaviconCompletedHandler::create(Box::new(move |error_code, stream| {
                            if error_code.is_ok() {
                                if let Some(stream) = stream {
                                    if let Some(png) = read_stream(&stream) {
                                        if !png.is_empty() {
                                            emit(&tx2, &ctx2, WebEvent::Favicon { id, png });
                                        }
                                    }
                                }
                            }
                            Ok(())
                        }));
                    let _ = webview15_clone
                        .GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &completed);
                    Ok(())
                }));
                let _ = webview15.add_FaviconChanged(&handler, &mut token);
            }
            // --- Shortcut keyboard saat fokus di halaman web ---
            {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                let handler =
                    AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            if let Some(shortcut) = shortcut_from_args(&args) {
                                let _ = args.SetHandled(true);
                                emit(&tx, &ctx, WebEvent::Shortcut(shortcut));
                            }
                        }
                        Ok(())
                    }));
                let _ = controller.add_AcceleratorKeyPressed(&handler, &mut token);
            }
        }
    }

    fn shortcut_from_args(args: &ICoreWebView2AcceleratorKeyPressedEventArgs) -> Option<Shortcut> {
        unsafe {
            let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
            args.KeyEventKind(&mut kind).ok()?;
            // 0 = KEY_DOWN, 2 = SYSTEM_KEY_DOWN; abaikan key-up.
            if kind.0 != 0 && kind.0 != 2 {
                return None;
            }
            let mut vk: u32 = 0;
            args.VirtualKey(&mut vk).ok()?;
            let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
            let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
            const VK_T: u32 = 0x54;
            const VK_W: u32 = 0x57;
            const VK_L: u32 = 0x4C;
            const VK_R: u32 = 0x52;
            const VK_F5: u32 = 0x74;
            const VK_TAB: u32 = 0x09;
            match (ctrl, shift, vk) {
                (true, _, VK_T) => Some(Shortcut::NewTab),
                (true, _, VK_W) => Some(Shortcut::CloseTab),
                (true, _, VK_L) => Some(Shortcut::FocusAddress),
                (true, _, VK_R) | (false, _, VK_F5) => Some(Shortcut::Reload),
                (true, false, VK_TAB) => Some(Shortcut::NextTab),
                (true, true, VK_TAB) => Some(Shortcut::PrevTab),
                (true, _, 0x31..=0x39) => Some(Shortcut::TabIndex((vk - 0x31) as usize)),
                _ => None,
            }
        }
    }

    fn read_stream(stream: &windows::Win32::System::Com::IStream) -> Option<Vec<u8>> {
        let mut data = Vec::new();
        let mut buffer = [0u8; 8192];
        loop {
            let mut read: u32 = 0;
            let hr = unsafe {
                stream.Read(
                    buffer.as_mut_ptr() as *mut _,
                    buffer.len() as u32,
                    Some(&mut read),
                )
            };
            if hr.is_err() || read == 0 {
                break;
            }
            data.extend_from_slice(&buffer[..read as usize]);
            if data.len() > 1024 * 1024 {
                break;
            }
        }
        if data.is_empty() {
            None
        } else {
            Some(data)
        }
    }

    fn downloads_dir() -> PathBuf {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            if !profile.trim().is_empty() {
                return PathBuf::from(profile).join("Downloads");
            }
        }
        std::env::temp_dir()
    }

    fn unique_path(dir: &std::path::Path, file_name: &str) -> PathBuf {
        let candidate = dir.join(file_name);
        if !candidate.exists() {
            return candidate;
        }
        let path = std::path::Path::new(file_name);
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "unduhan".to_string());
        let ext = path
            .extension()
            .map(|s| format!(".{}", s.to_string_lossy()))
            .unwrap_or_default();
        for n in 1..1000 {
            let candidate = dir.join(format!("{stem} ({n}){ext}"));
            if !candidate.exists() {
                return candidate;
            }
        }
        dir.join(file_name)
    }

    fn handle_download_start(
        id: u64,
        args: &ICoreWebView2DownloadStartingEventArgs,
        tx: &EventTx,
        ctx: &egui::Context,
    ) -> std::result::Result<(), String> {
        unsafe {
            let operation = args
                .DownloadOperation()
                .map_err(|e| format!("unduhan gagal dimulai: {e}"))?;
            let mut uri = PWSTR::null();
            let uri = if operation.Uri(&mut uri).is_ok() {
                take_pwstr(uri)
            } else {
                String::new()
            };
            let mut default_path = PWSTR::null();
            let default_path = if args.ResultFilePath(&mut default_path).is_ok() {
                take_pwstr(default_path)
            } else {
                String::new()
            };
            let file_name = std::path::Path::new(&default_path)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "unduhan".to_string());
            let dir = downloads_dir();
            let _ = std::fs::create_dir_all(&dir);
            let target = unique_path(&dir, &file_name);
            let target_wide = wide(&target.to_string_lossy());
            args.SetResultFilePath(PCWSTR::from_raw(target_wide.as_ptr()))
                .map_err(|e| format!("gagal menentukan tujuan unduhan: {e}"))?;
            // Sembunyikan dialog unduhan bawaan; status dicatat di log.
            let _ = args.SetHandled(true);
            emit(
                tx,
                ctx,
                WebEvent::Download {
                    id,
                    message: format!("Unduhan dimulai: {uri} -> {}", target.display()),
                },
            );
            let (tx2, ctx2) = (tx.clone(), ctx.clone());
            let target_text = target.display().to_string();
            let handler = StateChangedEventHandler::create(Box::new(move |operation, _| {
                if let Some(operation) = operation {
                    let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
                    if operation.State(&mut state).is_ok() {
                        let message = match state.0 {
                            2 => Some(format!("Unduhan selesai: {target_text}")),
                            1 => Some(format!("Unduhan terputus: {target_text}")),
                            _ => None,
                        };
                        if let Some(message) = message {
                            emit(&tx2, &ctx2, WebEvent::Download { id, message });
                        }
                    }
                }
                Ok(())
            }));
            let mut token: i64 = 0;
            let _ = operation.add_StateChanged(&handler, &mut token);
            Ok(())
        }
    }
}
