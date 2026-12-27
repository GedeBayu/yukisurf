//! Mode Beku + tab tidur + mini player (milestone 4).
//!
//! Logika keputusan (keadaan, pengecualian audio, tab tidur,
//! validasi pemicu, parse info media) murni dan teruji di Linux.
//! Lapisan Windows di bawahnya hanya membaca jendela depan/daftar
//! proses (read-only) dan mengubah prioritas proses MILIK
//! YukiSurf sendiri (shell + pohon proses WebView2 anaknya).
//! Proses aplikasi pemicu (Valorant/AutoCAD/Revit) tidak pernah
//! disentuh — keputusan keamanan Vanguard pemilik.

use std::sync::mpsc::Sender;

/// Pemicu bawaan. Valorant hanya proses game-nya, BUKAN launcher
/// Riot (launcher nganggur tidak boleh membekukan browser).
pub const DEFAULT_TRIGGERS: [&str; 3] = ["VALORANT-Win64-Shipping.exe", "acad.exe", "Revit.exe"];

/// Keadaan Mode Beku.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreezeState {
    /// Tidak ada pemicu: browsing normal (tab tidur tetap jalan).
    Normal,
    /// Pemicu berjalan tapi pengguna di YukiSurf: tab latar beku,
    /// tab aktif normal.
    Light,
    /// Pemicu jadi jendela depan (atau dipaksa manual): semua tab
    /// tanpa audio beku, prioritas diturunkan, pekerjaan latar
    /// ditunda.
    Full,
}

impl FreezeState {
    pub fn label(self) -> &'static str {
        match self {
            FreezeState::Normal => "Normal",
            FreezeState::Light => "Beku Ringan",
            FreezeState::Full => "Beku Penuh",
        }
    }

    /// Mode Beku sedang aktif (ringan atau penuh): tombol media
    /// keyboard diambil alih hanya selama keadaan ini.
    pub fn is_frozen_mode(self) -> bool {
        matches!(self, FreezeState::Light | FreezeState::Full)
    }
}

/// Pilihan manual pengguna dari toolbar, mengalahkan otomatis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManualOverride {
    Auto,
    ForceFull,
    ForceAwake,
}

impl ManualOverride {
    pub fn label(self) -> &'static str {
        match self {
            ManualOverride::Auto => "Otomatis",
            ManualOverride::ForceFull => "Paksa Beku",
            ManualOverride::ForceAwake => "Paksa Bangun",
        }
    }

    pub fn next(self) -> ManualOverride {
        match self {
            ManualOverride::Auto => ManualOverride::ForceFull,
            ManualOverride::ForceFull => ManualOverride::ForceAwake,
            ManualOverride::ForceAwake => ManualOverride::Auto,
        }
    }
}

/// Mesin keadaan hybrid. Manual selalu menang; toggle utama mati
/// berarti otomatis tidak pernah membekukan (manual tetap bisa,
/// itu pilihan eksplisit pengguna).
pub fn compute_state(
    enabled: bool,
    manual: ManualOverride,
    foreground_is_trigger: bool,
    trigger_running: bool,
) -> FreezeState {
    match manual {
        ManualOverride::ForceFull => FreezeState::Full,
        ManualOverride::ForceAwake => FreezeState::Normal,
        ManualOverride::Auto => {
            if !enabled {
                FreezeState::Normal
            } else if foreground_is_trigger {
                FreezeState::Full
            } else if trigger_running {
                FreezeState::Light
            } else {
                FreezeState::Normal
            }
        }
    }
}

/// Validasi + normalisasi nama exe pemicu dari masukan pengguna.
/// Hanya nama berkas (tanpa path), harus berakhiran .exe.
pub fn normalize_trigger(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("Nama proses kosong.".to_string());
    }
    if name.contains('\\') || name.contains('/') {
        return Err("Isi nama berkas saja, tanpa folder/path (contoh: acad.exe).".to_string());
    }
    if !name.to_lowercase().ends_with(".exe") {
        return Err("Nama proses harus berakhiran .exe (contoh: acad.exe).".to_string());
    }
    let stem = &name[..name.len() - 4];
    if stem.trim().is_empty() {
        return Err("Nama proses sebelum .exe kosong.".to_string());
    }
    if name
        .chars()
        .any(|c| !(c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ')))
    {
        return Err(
            "Nama proses hanya boleh huruf, angka, titik, strip, garis bawah, dan spasi."
                .to_string(),
        );
    }
    Ok(name.to_string())
}

/// Apakah nama exe cocok dengan salah satu pemicu (tidak peka
/// huruf besar/kecil; path di exe dipotong ke nama berkasnya).
pub fn trigger_matches(triggers: &[String], exe_name: &str) -> bool {
    let base = exe_name
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(exe_name)
        .trim()
        .to_lowercase();
    if base.is_empty() {
        return false;
    }
    triggers.iter().any(|t| t.trim().to_lowercase() == base)
}

/// Alasan keputusan per tab, untuk log yang jujur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreezeReason {
    /// Tab memutar audio: tidak pernah dibekukan.
    PlayingAudio,
    /// Audio baru berhenti, masih masa tenggang antar lagu.
    AudioGrace,
    /// Ditandai pengguna "jangan bekukan".
    Pinned,
    /// Tab aktif saat Normal/Ringan.
    ActiveTab,
    /// Tab baru / belum ada halaman web.
    NoPage,
    /// Beku Penuh: semua tab tanpa audio dibekukan.
    FullFreeze,
    /// Beku Ringan: tab latar dibekukan.
    LightBackground,
    /// Tab tidur: latar terlalu lama tidak disentuh.
    Sleeping,
    /// Belum melewati batas tab tidur.
    RecentlyUsed,
    /// Tab tidur dimatikan pengguna / paksa bangun.
    SleepDisabled,
}

impl FreezeReason {
    pub fn label(self) -> &'static str {
        match self {
            FreezeReason::PlayingAudio => "memutar audio",
            FreezeReason::AudioGrace => "masa tenggang audio",
            FreezeReason::Pinned => "ditandai jangan bekukan",
            FreezeReason::ActiveTab => "tab aktif",
            FreezeReason::NoPage => "belum ada halaman",
            FreezeReason::FullFreeze => "Beku Penuh",
            FreezeReason::LightBackground => "tab latar saat Beku Ringan",
            FreezeReason::Sleeping => "tab tidur",
            FreezeReason::RecentlyUsed => "baru dipakai",
            FreezeReason::SleepDisabled => "tab tidur mati",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabDecision {
    Freeze(FreezeReason),
    Awake(FreezeReason),
}

/// Masukan keputusan satu tab (detik, supaya teruji tanpa jam).
#[derive(Clone, Copy, Debug)]
pub struct TabFreezeInput {
    pub is_active: bool,
    pub has_page: bool,
    pub playing_audio: bool,
    /// Detik sejak audio berhenti; None = belum pernah audio.
    pub audio_stopped_secs_ago: Option<u64>,
    pub grace_secs: u64,
    pub pinned_no_freeze: bool,
    /// Detik sejak tab terakhir jadi tab aktif.
    pub idle_secs: u64,
    /// Batas tab tidur dalam detik; None = tab tidur mati.
    pub sleep_after_secs: Option<u64>,
}

/// Keputusan bekukan/bangun satu tab. Urutan pengecualian:
/// tanda manual > audio > masa tenggang > keadaan Mode Beku >
/// tab tidur. Tab audio/ditandai TIDAK PERNAH dibekukan.
pub fn decide_tab(
    state: FreezeState,
    manual: ManualOverride,
    input: &TabFreezeInput,
) -> TabDecision {
    if input.pinned_no_freeze {
        return TabDecision::Awake(FreezeReason::Pinned);
    }
    if input.playing_audio {
        return TabDecision::Awake(FreezeReason::PlayingAudio);
    }
    if let Some(stopped) = input.audio_stopped_secs_ago {
        if stopped < input.grace_secs {
            return TabDecision::Awake(FreezeReason::AudioGrace);
        }
    }
    if !input.has_page {
        return TabDecision::Awake(FreezeReason::NoPage);
    }
    match state {
        FreezeState::Full => TabDecision::Freeze(FreezeReason::FullFreeze),
        FreezeState::Light => {
            if input.is_active {
                TabDecision::Awake(FreezeReason::ActiveTab)
            } else {
                TabDecision::Freeze(FreezeReason::LightBackground)
            }
        }
        FreezeState::Normal => {
            if input.is_active {
                return TabDecision::Awake(FreezeReason::ActiveTab);
            }
            if manual == ManualOverride::ForceAwake {
                return TabDecision::Awake(FreezeReason::SleepDisabled);
            }
            match input.sleep_after_secs {
                None => TabDecision::Awake(FreezeReason::SleepDisabled),
                Some(limit) if input.idle_secs >= limit => {
                    TabDecision::Freeze(FreezeReason::Sleeping)
                }
                Some(_) => TabDecision::Awake(FreezeReason::RecentlyUsed),
            }
        }
    }
}

/// Berapa lama nilai "tidak audio" harus stabil sebelum
/// berhentinya diakui (milestone 4.1.1). Log perangkat pemilik
/// 2026-12-27 menunjukkan IsDocumentPlayingAudio berosilasi di
/// tab YouTube biasa: pasangan "audio berhenti" / "tab audio
/// terdeteksi" berulang belasan kali, kadang pada detik yang
/// sama, karena event IsDocumentPlayingAudioChanged dan polling
/// shell sama-sama menulis state tanpa debounce. Tiga detik
/// cukup menelan kedip buffering/pause singkat tanpa menunda
/// pengakuan berhenti yang nyata secara berarti.
pub const AUDIO_STOP_STABLE_MS: u64 = 3_000;

/// Transisi audio yang sudah stabil dan layak dicatat log.
/// Kedip singkat tidak pernah menghasilkan transisi ini.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioTransition {
    /// Audio mulai: diakui SEGERA (asimetris — tab yang
    /// mungkin sedang memutar audio tidak boleh dibekukan).
    Started,
    /// Audio berhenti dan nilai "tidak audio" sudah stabil
    /// selama AUDIO_STOP_STABLE_MS. `stopped_at_ms` adalah
    /// awal masa senyap yang tidak terputus itu, jadi masa
    /// tenggang dihitung dari berhentinya yang nyata dan
    /// tidak di-reset kedip singkat sesudahnya.
    Stopped {
        stopped_at_ms: u64,
        /// Kedip "berhenti" singkat yang diredam selama audio
        /// berjalan sebelum berhenti stabil ini (ringkasan
        /// log satu baris, bukan baris per kedip).
        flickers_suppressed: u64,
    },
}

/// Debounce deteksi audio satu tab (logika murni, waktu
/// monoton milidetik dari pemanggil supaya teruji tanpa jam).
/// Semua sumber (event WebView2 dan polling shell) wajib
/// masuk lewat `observe` yang sama; state stabil di sini
/// adalah satu-satunya kebenaran untuk keputusan pembekuan,
/// ikon tab, mini player, dan log.
#[derive(Clone, Debug, Default)]
pub struct AudioDebounce {
    stable_playing: bool,
    pending_stop_since_ms: Option<u64>,
    suppressed_flickers: u64,
}

impl AudioDebounce {
    pub fn new() -> AudioDebounce {
        AudioDebounce::default()
    }

    /// Keadaan audio yang sudah stabil (yang dipakai shell).
    pub fn stable_playing(&self) -> bool {
        self.stable_playing
    }

    /// Jumlah kedip "berhenti" singkat yang diredam sejak
    /// transisi stabil terakhir (di produksi dilaporkan lewat
    /// AudioTransition::Stopped; getter ini untuk tes).
    #[cfg(test)]
    pub fn suppressed_flickers(&self) -> u64 {
        self.suppressed_flickers
    }

    /// Amati satu nilai mentah IsDocumentPlayingAudio.
    /// Mengembalikan transisi hanya bila keadaan stabil
    /// benar-benar berubah:
    /// - nilai "audio" membatalkan calon berhenti yang sedang
    ///   menunggu (dihitung sebagai kedip teredam) dan, bila
    ///   state stabil belum audio, langsung diakui Started;
    /// - nilai "tidak audio" saat state stabil audio hanya
    ///   memulai penantian; Stopped diakui setelah nilai itu
    ///   bertahan AUDIO_STOP_STABLE_MS tanpa disela "audio".
    ///
    /// Polling shell tiap detik yang terus mengumpan nilai
    /// yang sama adalah yang mengonfirmasi berhenti stabil;
    /// tanpa umpan lanjutan state tetap audio (aman: tidak
    /// dibekukan atas dasar tebakan).
    pub fn observe(&mut self, playing: bool, now_ms: u64) -> Option<AudioTransition> {
        if playing {
            if self.pending_stop_since_ms.take().is_some() {
                self.suppressed_flickers += 1;
            }
            if self.stable_playing {
                None
            } else {
                self.stable_playing = true;
                self.suppressed_flickers = 0;
                Some(AudioTransition::Started)
            }
        } else if !self.stable_playing {
            self.pending_stop_since_ms = None;
            None
        } else {
            let since = *self.pending_stop_since_ms.get_or_insert(now_ms);
            if now_ms.saturating_sub(since) >= AUDIO_STOP_STABLE_MS {
                self.stable_playing = false;
                self.pending_stop_since_ms = None;
                let flickers_suppressed = self.suppressed_flickers;
                self.suppressed_flickers = 0;
                Some(AudioTransition::Stopped {
                    stopped_at_ms: since,
                    flickers_suppressed,
                })
            } else {
                None
            }
        }
    }

    /// Dokumen baru (navigasi): keadaan audio lama tidak
    /// berlaku. Mengembalikan apakah state stabil sebelumnya
    /// audio, supaya pemanggil bisa memulai masa tenggang
    /// seperti sebelumnya. Kedip teredam ikut dibuang.
    pub fn reset_for_navigation(&mut self) -> bool {
        let was_playing = self.stable_playing;
        self.stable_playing = false;
        self.pending_stop_since_ms = None;
        self.suppressed_flickers = 0;
        was_playing
    }
}

/// Aksi mini player / tombol media keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaAction {
    PlayPause,
    Next,
    Previous,
}

impl MediaAction {
    pub fn label(self) -> &'static str {
        match self {
            MediaAction::PlayPause => "play/pause",
            MediaAction::Next => "lagu berikutnya",
            MediaAction::Previous => "lagu sebelumnya",
        }
    }
}

/// Keadaan media satu tab dari halaman (mini player).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaInfo {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub has_media: bool,
}

#[derive(serde::Deserialize)]
struct MediaInfoWire {
    #[serde(default)]
    title: String,
    #[serde(default)]
    artist: String,
    #[serde(default)]
    playing: bool,
    #[serde(default)]
    can_next: bool,
    #[serde(default)]
    can_previous: bool,
    #[serde(default)]
    has_media: bool,
    #[serde(default)]
    error: String,
}

/// Parse hasil ExecuteScript polling media. WebView2
/// mengembalikan hasil sebagai JSON string, dan script kita
/// mengembalikan JSON.stringify, jadi hasilnya JSON di dalam
/// JSON; keduanya diterima.
pub fn parse_media_info(raw: &str) -> Result<MediaInfo, String> {
    let wire: MediaInfoWire = match serde_json::from_str(raw) {
        Ok(wire) => wire,
        Err(_) => {
            let inner: String = serde_json::from_str(raw)
                .map_err(|e| format!("hasil polling media tidak terbaca: {e}"))?;
            if inner.trim().is_empty() {
                return Err("hasil polling media kosong".to_string());
            }
            serde_json::from_str(&inner)
                .map_err(|e| format!("hasil polling media tidak terbaca: {e}"))?
        }
    };
    if !wire.error.trim().is_empty() {
        return Err(format!("polling media di halaman gagal: {}", wire.error));
    }
    Ok(MediaInfo {
        title: wire.title.trim().to_string(),
        artist: wire.artist.trim().to_string(),
        playing: wire.playing,
        can_next: wire.can_next,
        can_previous: wire.can_previous,
        has_media: wire.has_media,
    })
}

/// Hasil aksi kontrol media dari halaman.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaControlResult {
    pub ok: bool,
    pub detail: String,
}

#[derive(serde::Deserialize)]
struct MediaControlWire {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    detail: String,
}

pub fn parse_media_control_result(raw: &str) -> Result<MediaControlResult, String> {
    let wire: MediaControlWire = match serde_json::from_str(raw) {
        Ok(wire) => wire,
        Err(_) => {
            let inner: String = serde_json::from_str(raw)
                .map_err(|e| format!("hasil kontrol media tidak terbaca: {e}"))?;
            if inner.trim().is_empty() {
                return Err("hasil kontrol media kosong".to_string());
            }
            serde_json::from_str(&inner)
                .map_err(|e| format!("hasil kontrol media tidak terbaca: {e}"))?
        }
    };
    Ok(MediaControlResult {
        ok: wire.ok,
        detail: wire.detail.trim().to_string(),
    })
}

/// Script polling keadaan media: metadata MediaSession bila ada,
/// elemen video/audio halaman, dan keberadaan tombol next/prev
/// yang dikenal (YouTube/YouTube Music/Spotify + label umum).
/// Kemampuan next/prev dilaporkan apa adanya; tidak ada tombol =
/// nonaktif di mini player, bukan pura-pura bisa.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn media_poll_script() -> &'static str {
    r#"(function(){try{
var ms=navigator.mediaSession||null;
var meta=(ms&&ms.metadata)?ms.metadata:null;
var els=[].slice.call(document.querySelectorAll('video,audio'));
var playingEl=null;for(var i=0;i<els.length;i++){if(!els[i].paused&&!els[i].ended){playingEl=els[i];break;}}
var el=playingEl;if(!el){for(var j=0;j<els.length;j++){if(els[j].currentSrc||els[j].src){el=els[j];break;}}}
if(!el&&els.length)el=els[0];
function btn(sels){for(var a=0;a<sels.length;a++){var b=document.querySelector(sels[a]);if(b&&!b.disabled)return true;}return false;}
function labelBtn(words){var bs=document.querySelectorAll('button,[role="button"]');for(var a=0;a<bs.length;a++){if(bs[a].disabled)continue;var t=' '+((bs[a].getAttribute('aria-label')||'')+' '+(bs[a].title||'')).toLowerCase()+' ';for(var w=0;w<words.length;w++){if(t.indexOf(' '+words[w])>=0)return true;}}return false;}
var mediaCtx=!!el||!!meta;
var canNext=btn(['.ytp-next-button','[data-testid="control-button-skip-forward"]','ytmusic-player-bar .next-button','.next-button'])||(mediaCtx&&labelBtn(['next','berikutnya','selanjutnya','skip forward']));
var canPrev=btn(['.ytp-prev-button','[data-testid="control-button-skip-back"]','ytmusic-player-bar .previous-button','.previous-button'])||(mediaCtx&&labelBtn(['previous','sebelumnya','skip back']));
var playing=!!playingEl||(ms&&ms.playbackState==='playing');
return JSON.stringify({title:(meta&&meta.title)||document.title||'',artist:(meta&&meta.artist)||'',playing:playing,can_next:canNext,can_previous:canPrev,has_media:!!el||!!meta});
}catch(e){return JSON.stringify({title:'',artist:'',playing:false,can_next:false,can_previous:false,has_media:false,error:String(e)});}})()"#
}

/// Script kontrol media. Play/pause lewat elemen media halaman
/// (atau tombol play/pause berlabel); next/prev mengeklik tombol
/// halaman yang dikenal. Hasilnya JSON {ok, detail} supaya shell
/// bisa mencatat jujur berhasil/gagal dan lewat jalur apa.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn media_control_script(action: MediaAction) -> String {
    let action_name = match action {
        MediaAction::PlayPause => "playpause",
        MediaAction::Next => "next",
        MediaAction::Previous => "previous",
    };
    format!(
        r#"(function(){{try{{
var action='{action_name}';
function done(ok,detail){{return JSON.stringify({{ok:ok,detail:detail}});}}
function clickSel(sels){{for(var a=0;a<sels.length;a++){{var b=document.querySelector(sels[a]);if(b&&!b.disabled){{b.click();return sels[a];}}}}return '';}}
function clickLabel(words){{var bs=document.querySelectorAll('button,[role="button"]');for(var a=0;a<bs.length;a++){{if(bs[a].disabled)continue;var t=' '+((bs[a].getAttribute('aria-label')||'')+' '+(bs[a].title||'')).toLowerCase()+' ';for(var w=0;w<words.length;w++){{if(t.indexOf(' '+words[w])>=0){{bs[a].click();return words[w];}}}}}}return '';}}
var mediaCtx=!!document.querySelector('video,audio')||!!(navigator.mediaSession&&navigator.mediaSession.metadata);
if(action==='next'){{
var s=clickSel(['.ytp-next-button','[data-testid="control-button-skip-forward"]','ytmusic-player-bar .next-button','.next-button']);
if(s)return done(true,'tombol berikutnya halaman ('+s+')');
var l=mediaCtx?clickLabel(['next','berikutnya','selanjutnya','skip forward']):'';
if(l)return done(true,'tombol berlabel "'+l+'"');
return done(false,'tombol lagu berikutnya tidak ditemukan di halaman ini');
}}
if(action==='previous'){{
var s2=clickSel(['.ytp-prev-button','[data-testid="control-button-skip-back"]','ytmusic-player-bar .previous-button','.previous-button']);
if(s2)return done(true,'tombol sebelumnya halaman ('+s2+')');
var l2=mediaCtx?clickLabel(['previous','sebelumnya','skip back']):'';
if(l2)return done(true,'tombol berlabel "'+l2+'"');
return done(false,'tombol lagu sebelumnya tidak ditemukan di halaman ini');
}}
var els=[].slice.call(document.querySelectorAll('video,audio'));
var el=null;for(var i=0;i<els.length;i++){{if(!els[i].paused&&!els[i].ended){{el=els[i];break;}}}}
if(!el){{for(var j=0;j<els.length;j++){{if(els[j].currentSrc||els[j].src){{el=els[j];break;}}}}}}
if(!el&&els.length)el=els[0];
if(el){{
if(el.paused||el.ended){{var p=el.play();if(p&&p.catch)p.catch(function(){{}});return done(true,'elemen media halaman diputar');}}
el.pause();return done(true,'elemen media halaman dijeda');
}}
var l3=mediaCtx?clickLabel(['play','pause','putar','jeda']):'';
if(l3)return done(true,'tombol berlabel "'+l3+'"');
return done(false,'elemen media tidak ditemukan di halaman ini');
}}catch(e){{return JSON.stringify({{ok:false,detail:'kontrol media gagal: '+String(e)}});}}}})()"#
    )
}

/// Info jendela depan saat ini (read-only).
#[derive(Clone, Debug, Default)]
pub struct ForegroundInfo {
    /// Nama exe proses jendela depan, bila terbaca.
    pub exe_name: Option<String>,
    /// Jendela depan adalah YukiSurf sendiri.
    pub is_self: bool,
}

/// Kejadian dari thread tombol media keyboard.
#[derive(Debug)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum MediaKeyEvent {
    Action(MediaAction),
    Log(String),
}

/// Baca jendela depan (Windows) / kosong (platform lain).
pub fn foreground_info() -> ForegroundInfo {
    imp::foreground_info()
}

/// Pemicu yang sedang berjalan (nama sesuai daftar pengguna).
pub fn running_triggers(triggers: &[String]) -> Vec<String> {
    imp::running_triggers(triggers)
}

/// Beku Penuh: shell Idle, pohon proses WebView2 milik sendiri
/// Below Normal + EcoQoS. Mengembalikan baris log apa yang
/// diubah/gagal — tidak ada kegagalan diam-diam.
pub fn apply_full_priority() -> Vec<String> {
    imp::apply_full_priority()
}

/// Pulihkan prioritas shell + WebView2 ke Normal, EcoQoS mati.
pub fn restore_priority() -> Vec<String> {
    imp::restore_priority()
}

/// Penjaga tombol media keyboard: terdaftar hanya selama Mode
/// Beku aktif, dilepas saat bangun supaya tombol kembali ke
/// aplikasi lain. Drop = lepas.
pub struct MediaKeyGuard {
    _inner: imp::MediaKeyGuard,
}

impl MediaKeyGuard {
    pub fn start(tx: Sender<MediaKeyEvent>, ctx: egui::Context) -> Result<MediaKeyGuard, String> {
        Ok(MediaKeyGuard {
            _inner: imp::MediaKeyGuard::start(tx, ctx)?,
        })
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn foreground_info() -> ForegroundInfo {
        ForegroundInfo::default()
    }

    pub fn running_triggers(_triggers: &[String]) -> Vec<String> {
        Vec::new()
    }

    pub fn apply_full_priority() -> Vec<String> {
        vec!["Prioritas proses tidak diubah: hanya tersedia di Windows.".to_string()]
    }

    pub fn restore_priority() -> Vec<String> {
        vec!["Prioritas proses tidak dipulihkan: hanya tersedia di Windows.".to_string()]
    }

    pub struct MediaKeyGuard;

    impl MediaKeyGuard {
        pub fn start(
            _tx: Sender<MediaKeyEvent>,
            _ctx: egui::Context,
        ) -> Result<MediaKeyGuard, String> {
            Err("tombol media keyboard hanya tersedia di Windows".to_string())
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::collections::{HashMap, HashSet, VecDeque};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, OpenProcess,
        ProcessPowerThrottling, QueryFullProcessImageNameW, SetPriorityClass,
        SetProcessInformation, BELOW_NORMAL_PRIORITY_CLASS, IDLE_PRIORITY_CLASS,
        NORMAL_PRIORITY_CLASS, PROCESS_CREATION_FLAGS, PROCESS_NAME_WIN32,
        PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, VK_MEDIA_NEXT_TRACK,
        VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, PostThreadMessageW, MSG,
        WM_HOTKEY, WM_QUIT,
    };

    struct ProcessInfo {
        pid: u32,
        parent_pid: u32,
        exe_name: String,
    }

    /// Snapshot daftar proses (read-only, murah untuk polling 1
    /// detik). Kegagalan mengembalikan daftar kosong; pemanggil
    /// yang memutuskan perlu mencatat atau tidak.
    fn process_snapshot() -> Vec<ProcessInfo> {
        let mut out = Vec::new();
        unsafe {
            let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return out;
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snapshot, &mut entry).is_ok() {
                loop {
                    let end = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    out.push(ProcessInfo {
                        pid: entry.th32ProcessID,
                        parent_pid: entry.th32ParentProcessID,
                        exe_name: String::from_utf16_lossy(&entry.szExeFile[..end]),
                    });
                    if Process32NextW(snapshot, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snapshot);
        }
        out
    }

    pub fn foreground_info() -> ForegroundInfo {
        unsafe {
            let hwnd: HWND = GetForegroundWindow();
            if hwnd.0.is_null() {
                return ForegroundInfo::default();
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 {
                return ForegroundInfo::default();
            }
            if pid == GetCurrentProcessId() {
                return ForegroundInfo {
                    exe_name: None,
                    is_self: true,
                };
            }
            let exe_name = process_exe_name(pid);
            ForegroundInfo {
                exe_name,
                is_self: false,
            }
        }
    }

    fn process_exe_name(pid: u32) -> Option<String> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buffer = [0u16; 1024];
            let mut size = buffer.len() as u32;
            let result = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR::from_raw(buffer.as_mut_ptr()),
                &mut size,
            );
            let _ = CloseHandle(handle);
            result.ok()?;
            let path = String::from_utf16_lossy(&buffer[..size as usize]);
            let base = path.rsplit('\\').next().unwrap_or(&path).trim().to_string();
            if base.is_empty() {
                None
            } else {
                Some(base)
            }
        }
    }

    pub fn running_triggers(triggers: &[String]) -> Vec<String> {
        if triggers.is_empty() {
            return Vec::new();
        }
        let running: HashSet<String> = process_snapshot()
            .into_iter()
            .map(|p| p.exe_name.to_lowercase())
            .collect();
        let mut matched = Vec::new();
        for trigger in triggers {
            if running.contains(&trigger.trim().to_lowercase())
                && !matched
                    .iter()
                    .any(|m: &String| m.eq_ignore_ascii_case(trigger))
            {
                matched.push(trigger.clone());
            }
        }
        matched
    }

    /// Atur kelas prioritas + EcoQoS satu proses. EcoQoS =
    /// ProcessPowerThrottling EXECUTION_SPEED (mode efisiensi
    /// Windows 11); mematikan = StateMask 0 dengan ControlMask
    /// sama supaya Windows kembali mengatur sendiri.
    fn set_priority(
        handle: HANDLE,
        class: PROCESS_CREATION_FLAGS,
        eco_qos: bool,
    ) -> Result<(), String> {
        unsafe {
            SetPriorityClass(handle, class).map_err(|e| format!("SetPriorityClass gagal: {e}"))?;
            let state = PROCESS_POWER_THROTTLING_STATE {
                Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
                ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
                StateMask: if eco_qos {
                    PROCESS_POWER_THROTTLING_EXECUTION_SPEED
                } else {
                    0
                },
            };
            SetProcessInformation(
                handle,
                ProcessPowerThrottling,
                &state as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            )
            .map_err(|e| format!("EcoQoS gagal diatur: {e}"))
        }
    }

    /// PID pohon proses WebView2 milik YukiSurf sendiri: semua
    /// keturunan proses shell ini yang exe-nya msedgewebview2.exe.
    /// Proses WebView2 aplikasi lain tidak ikut karena rantai
    /// induknya bukan kita.
    fn own_webview_pids() -> Vec<u32> {
        let own_pid = unsafe { GetCurrentProcessId() };
        let processes = process_snapshot();
        let mut children: HashMap<u32, Vec<&ProcessInfo>> = HashMap::new();
        for process in &processes {
            children
                .entry(process.parent_pid)
                .or_default()
                .push(process);
        }
        let mut queue = VecDeque::from([own_pid]);
        let mut seen: HashSet<u32> = HashSet::from([own_pid]);
        let mut webview_pids = Vec::new();
        while let Some(pid) = queue.pop_front() {
            if let Some(kids) = children.get(&pid) {
                for kid in kids {
                    if seen.insert(kid.pid) {
                        if kid.exe_name.eq_ignore_ascii_case("msedgewebview2.exe") {
                            webview_pids.push(kid.pid);
                        }
                        queue.push_back(kid.pid);
                    }
                }
            }
        }
        webview_pids
    }

    fn set_webview_priority(
        class: PROCESS_CREATION_FLAGS,
        eco_qos: bool,
        action_label: &str,
    ) -> Vec<String> {
        let pids = own_webview_pids();
        if pids.is_empty() {
            return vec![format!(
                "Prioritas WebView2 tidak diubah ({action_label}): proses msedgewebview2.exe milik YukiSurf tidak ditemukan."
            )];
        }
        let mut ok = 0usize;
        let mut logs = Vec::new();
        for pid in &pids {
            unsafe {
                match OpenProcess(
                    PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION,
                    false,
                    *pid,
                ) {
                    Ok(handle) => {
                        match set_priority(handle, class, eco_qos) {
                            Ok(()) => ok += 1,
                            Err(e) => logs.push(format!(
                                "Prioritas WebView2 PID {pid} gagal diubah ({action_label}): {e}"
                            )),
                        }
                        let _ = CloseHandle(handle);
                    }
                    Err(e) => logs.push(format!(
                        "Proses WebView2 PID {pid} tidak bisa dibuka untuk prioritas ({action_label}): {e}"
                    )),
                }
            }
        }
        logs.push(format!(
            "Prioritas WebView2 ({action_label}): {ok}/{} proses msedgewebview2.exe milik YukiSurf diubah.",
            pids.len()
        ));
        logs
    }

    pub fn apply_full_priority() -> Vec<String> {
        let mut logs = Vec::new();
        unsafe {
            match set_priority(GetCurrentProcess(), IDLE_PRIORITY_CLASS, true) {
                Ok(()) => logs.push(
                    "Prioritas shell YukiSurf diturunkan ke Idle + EcoQoS (Beku Penuh)."
                        .to_string(),
                ),
                Err(e) => logs.push(format!(
                    "Prioritas shell YukiSurf gagal diturunkan ke Idle: {e}"
                )),
            }
        }
        logs.extend(set_webview_priority(
            BELOW_NORMAL_PRIORITY_CLASS,
            true,
            "Below Normal + EcoQoS",
        ));
        logs
    }

    pub fn restore_priority() -> Vec<String> {
        let mut logs = Vec::new();
        unsafe {
            match set_priority(GetCurrentProcess(), NORMAL_PRIORITY_CLASS, false) {
                Ok(()) => logs.push(
                    "Prioritas shell YukiSurf dipulihkan ke Normal, EcoQoS mati.".to_string(),
                ),
                Err(e) => logs.push(format!(
                    "Prioritas shell YukiSurf gagal dipulihkan ke Normal: {e}"
                )),
            }
        }
        logs.extend(set_webview_priority(
            NORMAL_PRIORITY_CLASS,
            false,
            "Normal, EcoQoS mati",
        ));
        logs
    }

    /// Tombol media keyboard lewat RegisterHotKey di thread
    /// sendiri (jendela NULL: WM_HOTKEY masuk antrean thread).
    /// Terdaftar hanya selama Mode Beku aktif; bila aplikasi lain
    /// sudah mendaftarkan tombol yang sama, kegagalannya dicatat
    /// jujur dan tombol itu tidak diambil paksa.
    pub struct MediaKeyGuard {
        thread_id: Arc<AtomicU32>,
        join: Option<std::thread::JoinHandle<()>>,
    }

    impl MediaKeyGuard {
        pub fn start(
            tx: Sender<MediaKeyEvent>,
            ctx: egui::Context,
        ) -> Result<MediaKeyGuard, String> {
            let thread_id = Arc::new(AtomicU32::new(0));
            let thread_id_clone = thread_id.clone();
            let join = std::thread::Builder::new()
                .name("yukisurf-media-keys".into())
                .spawn(move || {
                    thread_id_clone.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
                    // MOD_NOREPEAT = 0x4000: satu tekan = satu aksi.
                    let modifiers = HOT_KEY_MODIFIERS(0x4000);
                    let keys: [(i32, u32, &str); 3] = [
                        (1, VK_MEDIA_PLAY_PAUSE.0 as u32, "play/pause"),
                        (2, VK_MEDIA_NEXT_TRACK.0 as u32, "next"),
                        (3, VK_MEDIA_PREV_TRACK.0 as u32, "previous"),
                    ];
                    let mut registered: Vec<i32> = Vec::new();
                    for (id, vk, label) in keys {
                        match unsafe { RegisterHotKey(None, id, modifiers, vk) } {
                            Ok(()) => registered.push(id),
                            Err(e) => {
                                let _ = tx.send(MediaKeyEvent::Log(format!(
                                    "Tombol media {label} tidak bisa diambil alih selama Mode Beku (mungkin sudah dipakai aplikasi lain): {e}"
                                )));
                            }
                        }
                    }
                    if !registered.is_empty() {
                        let _ = tx.send(MediaKeyEvent::Log(format!(
                            "Tombol media keyboard aktif selama Mode Beku ({} tombol terdaftar); dilepas saat bangun.",
                            registered.len()
                        )));
                        ctx.request_repaint();
                    }
                    let mut msg = MSG::default();
                    loop {
                        let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) };
                        if ret.0 <= 0 {
                            break;
                        }
                        if msg.message == WM_HOTKEY {
                            let action = match msg.wParam.0 {
                                1 => Some(MediaAction::PlayPause),
                                2 => Some(MediaAction::Next),
                                3 => Some(MediaAction::Previous),
                                _ => None,
                            };
                            if let Some(action) = action {
                                let _ = tx.send(MediaKeyEvent::Action(action));
                                ctx.request_repaint();
                            }
                        }
                    }
                    for id in registered {
                        unsafe {
                            let _ = UnregisterHotKey(None, id);
                        }
                    }
                })
                .map_err(|e| format!("gagal memulai thread tombol media: {e}"))?;
            Ok(MediaKeyGuard {
                thread_id,
                join: Some(join),
            })
        }
    }

    impl Drop for MediaKeyGuard {
        fn drop(&mut self) {
            // Tunggu sebentar ID thread terisi, lalu minta berhenti
            // dan tunggu hotkey dilepas sebelum lanjut.
            for _ in 0..50 {
                if self.thread_id.load(Ordering::SeqCst) != 0 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            let tid = self.thread_id.load(Ordering::SeqCst);
            if tid != 0 {
                unsafe {
                    let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
                }
            }
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> TabFreezeInput {
        TabFreezeInput {
            is_active: false,
            has_page: true,
            playing_audio: false,
            audio_stopped_secs_ago: None,
            grace_secs: 60,
            pinned_no_freeze: false,
            idle_secs: 0,
            sleep_after_secs: Some(900),
        }
    }

    #[test]
    fn state_transitions_hybrid_and_manual() {
        // Normal: tidak ada pemicu.
        assert_eq!(
            compute_state(true, ManualOverride::Auto, false, false),
            FreezeState::Normal
        );
        // Ringan: pemicu berjalan, pengguna di YukiSurf.
        assert_eq!(
            compute_state(true, ManualOverride::Auto, false, true),
            FreezeState::Light
        );
        // Penuh: pemicu jendela depan (juga berarti berjalan).
        assert_eq!(
            compute_state(true, ManualOverride::Auto, true, true),
            FreezeState::Full
        );
        // Toggle mati: otomatis tidak membekukan.
        assert_eq!(
            compute_state(false, ManualOverride::Auto, true, true),
            FreezeState::Normal
        );
        // Manual menang atas segalanya, termasuk toggle mati.
        assert_eq!(
            compute_state(false, ManualOverride::ForceFull, false, false),
            FreezeState::Full
        );
        assert_eq!(
            compute_state(true, ManualOverride::ForceAwake, true, true),
            FreezeState::Normal
        );
        // Siklus tombol toolbar.
        assert_eq!(ManualOverride::Auto.next(), ManualOverride::ForceFull);
        assert_eq!(ManualOverride::ForceFull.next(), ManualOverride::ForceAwake);
        assert_eq!(ManualOverride::ForceAwake.next(), ManualOverride::Auto);
    }

    #[test]
    fn trigger_validation_and_matching() {
        assert_eq!(normalize_trigger("  acad.exe ").unwrap(), "acad.exe");
        assert_eq!(
            normalize_trigger("VALORANT-Win64-Shipping.exe").unwrap(),
            "VALORANT-Win64-Shipping.exe"
        );
        assert!(normalize_trigger("").is_err());
        assert!(normalize_trigger("acad").is_err());
        assert!(normalize_trigger(".exe").is_err());
        assert!(normalize_trigger(r"C:\Program Files\acad.exe").is_err());
        assert!(normalize_trigger("acad.exe;rm").is_err());

        let triggers: Vec<String> = DEFAULT_TRIGGERS.iter().map(|s| s.to_string()).collect();
        assert!(trigger_matches(&triggers, "acad.exe"));
        assert!(trigger_matches(&triggers, "ACAD.EXE"));
        assert!(trigger_matches(&triggers, "valorant-win64-shipping.exe"));
        assert!(trigger_matches(
            &triggers,
            r"C:\Riot\VALORANT-Win64-Shipping.exe"
        ));
        // Launcher Riot bukan pemicu.
        assert!(!trigger_matches(&triggers, "RiotClientServices.exe"));
        assert!(!trigger_matches(&triggers, "chrome.exe"));
        assert!(!trigger_matches(&triggers, ""));
    }

    #[test]
    fn audio_grace_and_pin_never_frozen() {
        let mut tab = input();
        tab.playing_audio = true;
        assert_eq!(
            decide_tab(FreezeState::Full, ManualOverride::Auto, &tab),
            TabDecision::Awake(FreezeReason::PlayingAudio)
        );

        // Audio berhenti 30 detik lalu, tenggang 60: tetap bangun
        // walau Beku Penuh; lewat tenggang: dibekukan.
        tab.playing_audio = false;
        tab.audio_stopped_secs_ago = Some(30);
        assert_eq!(
            decide_tab(FreezeState::Full, ManualOverride::Auto, &tab),
            TabDecision::Awake(FreezeReason::AudioGrace)
        );
        tab.audio_stopped_secs_ago = Some(60);
        assert_eq!(
            decide_tab(FreezeState::Full, ManualOverride::Auto, &tab),
            TabDecision::Freeze(FreezeReason::FullFreeze)
        );

        // Tanda manual menang atas Beku Penuh sekalipun.
        tab.pinned_no_freeze = true;
        assert_eq!(
            decide_tab(FreezeState::Full, ManualOverride::Auto, &tab),
            TabDecision::Awake(FreezeReason::Pinned)
        );
    }

    #[test]
    fn audio_debounce_flicker_never_transitions() {
        // Osilasi cepat seperti log pemilik 2026-12-27:
        // pasangan berhenti/terdeteksi pada detik yang sama,
        // berulang belasan kali. Tidak satu pun boleh jadi
        // transisi (dan karenanya tidak ada baris log), state
        // stabil tetap audio, masa tenggang tidak pernah mulai.
        let mut audio = AudioDebounce::new();
        assert_eq!(audio.observe(true, 0), Some(AudioTransition::Started));
        let mut transitions = Vec::new();
        for round in 0..15u64 {
            let t = 1_000 + round * 5_000;
            // "Berhenti" lalu "terdeteksi lagi" pada detik sama.
            if let Some(tr) = audio.observe(false, t) {
                transitions.push(tr);
            }
            if let Some(tr) = audio.observe(true, t) {
                transitions.push(tr);
            }
            // Polling tiap detik tetap membaca audio.
            if let Some(tr) = audio.observe(true, t + 1_000) {
                transitions.push(tr);
            }
            assert!(audio.stable_playing());
        }
        assert!(
            transitions.is_empty(),
            "kedip jadi transisi: {transitions:?}"
        );
        assert_eq!(audio.suppressed_flickers(), 15);
    }

    #[test]
    fn audio_debounce_stable_stop_once_with_grace_from_silence_start() {
        let mut audio = AudioDebounce::new();
        assert_eq!(audio.observe(true, 0), Some(AudioTransition::Started));
        // Dua kedip singkat teredam dulu.
        assert_eq!(audio.observe(false, 10_000), None);
        assert_eq!(audio.observe(true, 10_500), None);
        assert_eq!(audio.observe(false, 20_000), None);
        assert_eq!(audio.observe(true, 21_000), None);
        // Berhenti nyata mulai t=30.000; polling tiap detik
        // mengonfirmasi. Belum stabil sebelum 3 detik penuh.
        assert_eq!(audio.observe(false, 30_000), None);
        assert_eq!(audio.observe(false, 31_000), None);
        assert_eq!(audio.observe(false, 32_999), None);
        assert!(audio.stable_playing());
        // Tepat 3 detik senyap: satu transisi Stopped, masa
        // tenggang dihitung dari awal senyap (30.000), bukan
        // dari konfirmasi (33.000) dan bukan dari kedip lama.
        assert_eq!(
            audio.observe(false, 33_000),
            Some(AudioTransition::Stopped {
                stopped_at_ms: 30_000,
                flickers_suppressed: 2,
            })
        );
        assert!(!audio.stable_playing());
        // Nilai "tidak audio" berikutnya tidak mengulang log.
        assert_eq!(audio.observe(false, 34_000), None);
        assert_eq!(audio.observe(false, 90_000), None);
        assert_eq!(audio.suppressed_flickers(), 0);
    }

    #[test]
    fn audio_debounce_restart_is_immediate_and_cancels_grace() {
        let mut audio = AudioDebounce::new();
        assert_eq!(audio.observe(true, 0), Some(AudioTransition::Started));
        assert_eq!(audio.observe(false, 5_000), None);
        assert_eq!(
            audio.observe(false, 8_000),
            Some(AudioTransition::Stopped {
                stopped_at_ms: 5_000,
                flickers_suppressed: 0,
            })
        );
        // Audio jalan lagi: diakui pada pengamatan itu juga,
        // tanpa menunggu stabil (asimetris, anti-beku).
        assert_eq!(audio.observe(true, 40_000), Some(AudioTransition::Started));
        assert!(audio.stable_playing());
        // Calon berhenti yang disela audio tidak pernah jadi
        // tenggang: berhenti 2,9 detik lalu jalan lagi.
        assert_eq!(audio.observe(false, 50_000), None);
        assert_eq!(audio.observe(true, 52_900), None);
        assert!(audio.stable_playing());
        assert_eq!(audio.suppressed_flickers(), 1);
    }

    #[test]
    fn audio_debounce_navigation_reset() {
        let mut audio = AudioDebounce::new();
        assert!(!audio.reset_for_navigation());
        assert_eq!(audio.observe(true, 0), Some(AudioTransition::Started));
        assert_eq!(audio.observe(false, 1_000), None);
        // Navigasi saat audio (dan calon berhenti) berjalan.
        assert!(audio.reset_for_navigation());
        assert!(!audio.stable_playing());
        assert_eq!(audio.suppressed_flickers(), 0);
        // Dokumen baru yang langsung memutar audio diakui lagi.
        assert_eq!(audio.observe(true, 2_000), Some(AudioTransition::Started));
    }

    #[test]
    fn light_freezes_background_only_full_freezes_active_too() {
        let mut tab = input();
        tab.is_active = true;
        assert_eq!(
            decide_tab(FreezeState::Light, ManualOverride::Auto, &tab),
            TabDecision::Awake(FreezeReason::ActiveTab)
        );
        assert_eq!(
            decide_tab(FreezeState::Full, ManualOverride::Auto, &tab),
            TabDecision::Freeze(FreezeReason::FullFreeze)
        );
        tab.is_active = false;
        assert_eq!(
            decide_tab(FreezeState::Light, ManualOverride::Auto, &tab),
            TabDecision::Freeze(FreezeReason::LightBackground)
        );
        // Tab baru tanpa halaman tidak dibekukan.
        tab.has_page = false;
        assert_eq!(
            decide_tab(FreezeState::Full, ManualOverride::Auto, &tab),
            TabDecision::Awake(FreezeReason::NoPage)
        );
    }

    #[test]
    fn tab_sleeping_boundary_and_switches() {
        let mut tab = input();
        tab.idle_secs = 899;
        assert_eq!(
            decide_tab(FreezeState::Normal, ManualOverride::Auto, &tab),
            TabDecision::Awake(FreezeReason::RecentlyUsed)
        );
        tab.idle_secs = 900;
        assert_eq!(
            decide_tab(FreezeState::Normal, ManualOverride::Auto, &tab),
            TabDecision::Freeze(FreezeReason::Sleeping)
        );
        // Tab aktif tidak pernah tidur.
        tab.is_active = true;
        tab.idle_secs = 86_400;
        assert_eq!(
            decide_tab(FreezeState::Normal, ManualOverride::Auto, &tab),
            TabDecision::Awake(FreezeReason::ActiveTab)
        );
        // Tab tidur mati / paksa bangun: tidak tidur.
        tab.is_active = false;
        tab.sleep_after_secs = None;
        assert_eq!(
            decide_tab(FreezeState::Normal, ManualOverride::Auto, &tab),
            TabDecision::Awake(FreezeReason::SleepDisabled)
        );
        tab.sleep_after_secs = Some(900);
        assert_eq!(
            decide_tab(FreezeState::Normal, ManualOverride::ForceAwake, &tab),
            TabDecision::Awake(FreezeReason::SleepDisabled)
        );
    }

    #[test]
    fn media_info_parse_double_encoded_and_plain() {
        let inner = r#"{"title":"Lagu","artist":"Artis","playing":true,"can_next":true,"can_previous":false,"has_media":true}"#;
        let double = serde_json::to_string(inner).unwrap();
        let info = parse_media_info(&double).unwrap();
        assert_eq!(info.title, "Lagu");
        assert_eq!(info.artist, "Artis");
        assert!(info.playing && info.can_next && !info.can_previous && info.has_media);
        assert_eq!(parse_media_info(inner).unwrap(), info);
        assert!(parse_media_info("").is_err());
        assert!(parse_media_info(r#""{\"error\":\"boom\"}""#).is_err());
    }

    #[test]
    fn media_control_scripts_and_result_parse() {
        for action in [
            MediaAction::PlayPause,
            MediaAction::Next,
            MediaAction::Previous,
        ] {
            let script = media_control_script(action);
            assert!(script.contains("JSON.stringify"));
        }
        assert!(media_control_script(MediaAction::Next).contains("control-button-skip-forward"));
        assert!(media_poll_script().contains("mediaSession"));
        let ok =
            parse_media_control_result(r#""{\"ok\":true,\"detail\":\"elemen media\"}""#).unwrap();
        assert!(ok.ok);
        assert_eq!(ok.detail, "elemen media");
        let fail =
            parse_media_control_result(r#"{"ok":false,"detail":"tidak ditemukan"}"#).unwrap();
        assert!(!fail.ok);
    }
}
