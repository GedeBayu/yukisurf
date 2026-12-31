//! Auto-scroll YouTube Shorts (v0.1.1, permintaan pemilik
//! 2026-12-31): Short yang selesai diputar otomatis pindah ke
//! Short berikutnya, bisa dinyalakan/dimatikan (bawaan mati).
//!
//! Logika murni di modul ini (guard host/path, keputusan
//! advance sekali per video) dicerminkan persis oleh JS yang
//! disuntik ke halaman lewat ExecuteScript; JS idempotent
//! (satu interval per dokumen, flag bisa diubah tanpa reload),
//! hanya bekerja di youtube.com/shorts/* tab aktif yang
//! terlihat, tidak saat video dijeda pengguna atau pengguna
//! sedang mengetik komentar. Advance rutin tidak dicatat ke
//! log (anti spam); hanya toggle dan kegagalan injeksi yang
//! dicatat shell, tanpa URL/judul tab privat.

/// Ambang "hampir habis": sisa durasi <= ini detik = selesai.
/// Tick JS 500ms bisa melewatkan jendela ini, jadi deteksi
/// loop (currentTime meloncat balik ke awal) jadi cadangan.
pub const NEAR_END_SECS: f64 = 0.35;
/// Jeda minimum antar advance (anti loncat dua kali).
pub const ADVANCE_COOLDOWN_MS: u64 = 1500;

/// Host YouTube yang boleh auto-scroll. Ketat: hanya domain
/// utama + www + m, bukan subdomain lain / situs mirip.
pub fn is_shorts_host(host: &str) -> bool {
    matches!(
        host.trim().to_ascii_lowercase().as_str(),
        "youtube.com" | "www.youtube.com" | "m.youtube.com"
    )
}

/// Pisah URL jadi (host, path) tanpa crate URL: cukup untuk
/// guard. Query/fragment dibuang, port dibuang.
fn host_and_path(url: &str) -> Option<(String, String)> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or(authority)
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let path = path
        .split(['?', '#'])
        .next()
        .unwrap_or("/")
        .to_ascii_lowercase();
    Some((host, path))
}

/// URL halaman Shorts yang boleh auto-scroll:
/// youtube.com/shorts/<id> (www/m juga). /shorts tanpa id
/// (halaman daftar) tidak dihitung.
pub fn is_shorts_url(url: &str) -> bool {
    shorts_video_id(url).is_some()
}

/// ID video dari URL /shorts/<id>, None bila bukan Shorts.
pub fn shorts_video_id(url: &str) -> Option<String> {
    let (host, path) = host_and_path(url)?;
    if !is_shorts_host(&host) {
        return None;
    }
    let id = path.strip_prefix("/shorts/")?;
    let id = id.split('/').next().unwrap_or("");
    if id.is_empty() {
        None
    } else {
        Some(id.to_string())
    }
}

/// Keadaan satu tick polling di halaman (cermin JS).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShortsTick {
    /// Toggle pengguna menyala.
    pub enabled: bool,
    /// Tab aktif + dokumen terlihat (bukan tab latar/beku).
    pub visible: bool,
    /// Pengguna sedang mengetik (komentar/pencarian).
    pub user_typing: bool,
    /// Video dijeda (termasuk jeda oleh pengguna).
    pub paused: bool,
    /// Video benar-benar ended (Shorts biasanya loop, jadi
    /// ini jarang; near-end + loop yang utama).
    pub ended: bool,
    pub current_secs: f64,
    pub duration_secs: f64,
    /// Sampel currentTime tick sebelumnya untuk video yang
    /// sama; None = video baru / belum ada sampel.
    pub previous_current_secs: Option<f64>,
    /// ID video ini sudah pernah di-advance.
    pub already_advanced: bool,
    /// Milidetik sejak advance terakhir (None = belum pernah).
    pub since_last_advance_ms: Option<u64>,
}

/// Keputusan advance satu tick. Sekali per video: pemanggil
/// (JS) menandai ID sesudah advance, tick berikutnya untuk ID
/// yang sama selalu false.
pub fn should_advance(tick: &ShortsTick) -> bool {
    if !tick.enabled || !tick.visible || tick.user_typing || tick.already_advanced {
        return false;
    }
    if let Some(since) = tick.since_last_advance_ms {
        if since < ADVANCE_COOLDOWN_MS {
            return false;
        }
    }
    if !(tick.duration_secs.is_finite() && tick.duration_secs > 0.0) {
        return false;
    }
    if tick.ended {
        return true;
    }
    // Dijeda pengguna: jangan scroll. (Ended sudah ditangani
    // di atas karena ended juga membuat paused=true.)
    if tick.paused {
        return false;
    }
    let near_end =
        tick.duration_secs - tick.current_secs <= NEAR_END_SECS && tick.current_secs > 0.0;
    // Loop terdeteksi: sampel sebelumnya hampir habis,
    // sekarang balik ke awal padahal tetap diputar.
    let looped = tick.duration_secs > 2.0
        && tick.current_secs < 1.0
        && tick
            .previous_current_secs
            .is_some_and(|prev| prev > tick.duration_secs - 1.0);
    near_end || looped
}

/// Script injeksi auto-scroll. Idempotent: suntik ulang hanya
/// mengubah flag `enabled` pada state yang sudah ada (toggle
/// langsung berlaku tanpa reload, interval tidak dobel).
/// Guard host+path di dalam JS juga, jadi script yang tertinggal
/// di dokumen SPA berhenti sendiri di luar /shorts/.
pub fn auto_scroll_script(enabled: bool) -> String {
    SHORTS_JS.replace("__ENABLED__", if enabled { "true" } else { "false" })
}

const SHORTS_JS: &str = r#"(function(){try{
var enabled=__ENABLED__;
var st=window.__yukisurfShorts;
if(st){st.enabled=enabled;return;}
st={enabled:enabled,lastAdvanced:'',lastAdvanceAt:0,lastId:'',lastTime:-1};
window.__yukisurfShorts=st;
function isShorts(){
  var h=location.hostname.toLowerCase();
  if(h!=='youtube.com'&&h!=='www.youtube.com'&&h!=='m.youtube.com')return false;
  return /^\/shorts\/[^\/]+/.test(location.pathname);
}
function videoId(){
  var m=location.pathname.match(/^\/shorts\/([^\/]+)/);
  return m?m[1]:location.href;
}
function activeVideo(){
  var vids=document.querySelectorAll('video');
  var best=null,bestArea=0;
  for(var i=0;i<vids.length;i++){
    var v=vids[i];
    if(!isFinite(v.duration)||v.duration<=0)continue;
    var r=v.getBoundingClientRect();
    var w=Math.max(0,Math.min(r.right,window.innerWidth)-Math.max(r.left,0));
    var h=Math.max(0,Math.min(r.bottom,window.innerHeight)-Math.max(r.top,0));
    var area=w*h;
    if(area>bestArea){bestArea=area;best=v;}
  }
  return best;
}
function advance(){
  var btn=document.querySelector(
    'ytd-shorts #navigation-button-down button,'+
    '#navigation-button-down button,'+
    'button[aria-label="Next video"],'+
    'button[aria-label="Video berikutnya"]');
  if(btn){btn.click();return;}
  var opts={key:'ArrowDown',code:'ArrowDown',keyCode:40,which:40,bubbles:true,cancelable:true};
  document.dispatchEvent(new KeyboardEvent('keydown',opts));
  document.dispatchEvent(new KeyboardEvent('keyup',opts));
  var box=document.querySelector('ytd-shorts #shorts-container,#shorts-container');
  if(box){box.scrollBy(0,window.innerHeight);}
  else{window.scrollBy(0,window.innerHeight);}
}
function tick(){
  try{
    if(!st.enabled||!isShorts())return;
    if(document.visibilityState!=='visible')return;
    var ae=document.activeElement;
    if(ae&&(ae.tagName==='INPUT'||ae.tagName==='TEXTAREA'||ae.isContentEditable))return;
    var v=activeVideo();
    if(!v)return;
    var id=videoId();
    var prev=(st.lastId===id)?st.lastTime:-1;
    var now=Date.now();
    var cooldownOk=(now-st.lastAdvanceAt)>=1500;
    var done=false;
    if(v.ended){done=true;}
    else if(!v.paused){
      if(v.duration-v.currentTime<=0.35&&v.currentTime>0)done=true;
      else if(v.duration>2&&v.currentTime<1&&prev>v.duration-1)done=true;
    }
    if(done&&st.lastAdvanced!==id&&cooldownOk){
      st.lastAdvanced=id;
      st.lastAdvanceAt=now;
      advance();
    }
    st.lastId=id;
    st.lastTime=v.currentTime;
  }catch(e){}
}
setInterval(tick,500);
}catch(e){}})();"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn tick() -> ShortsTick {
        ShortsTick {
            enabled: true,
            visible: true,
            user_typing: false,
            paused: false,
            ended: false,
            current_secs: 29.8,
            duration_secs: 30.0,
            previous_current_secs: Some(29.3),
            already_advanced: false,
            since_last_advance_ms: None,
        }
    }

    #[test]
    fn host_path_guard_ketat() {
        assert!(is_shorts_url("https://www.youtube.com/shorts/abc123"));
        assert!(is_shorts_url(
            "https://youtube.com/shorts/abc123?feature=share"
        ));
        assert!(is_shorts_url("https://m.youtube.com/shorts/abc123"));
        assert_eq!(
            shorts_video_id("https://www.youtube.com/shorts/abc123"),
            Some("abc123".to_string())
        );
        // Bukan Shorts / bukan host yang diizinkan.
        assert!(!is_shorts_url("https://www.youtube.com/watch?v=abc123"));
        assert!(!is_shorts_url("https://www.youtube.com/shorts"));
        assert!(!is_shorts_url("https://www.youtube.com/shorts/"));
        assert!(!is_shorts_url("https://music.youtube.com/shorts/abc123"));
        assert!(!is_shorts_url(
            "https://youtube.com.evil.example/shorts/abc123"
        ));
        assert!(!is_shorts_url("https://evil-youtube.com/shorts/abc123"));
        assert!(!is_shorts_url("about:blank"));
        assert!(!is_shorts_url(""));
    }

    #[test]
    fn advance_sekali_per_video_saat_hampir_habis() {
        assert!(should_advance(&tick()));
        // ID yang sama sudah di-advance: tidak loncat dua kali.
        let mut again = tick();
        again.already_advanced = true;
        assert!(!should_advance(&again));
        // Cooldown antar video juga menahan loncat beruntun.
        let mut fast = tick();
        fast.since_last_advance_ms = Some(500);
        assert!(!should_advance(&fast));
        fast.since_last_advance_ms = Some(ADVANCE_COOLDOWN_MS);
        assert!(should_advance(&fast));
        // Belum hampir habis: diam.
        let mut middle = tick();
        middle.current_secs = 15.0;
        assert!(!should_advance(&middle));
    }

    #[test]
    fn pause_toggle_mati_tab_latar_dan_mengetik_tidak_advance() {
        let mut paused = tick();
        paused.paused = true;
        assert!(!should_advance(&paused));
        let mut off = tick();
        off.enabled = false;
        assert!(!should_advance(&off));
        let mut hidden = tick();
        hidden.visible = false;
        assert!(!should_advance(&hidden));
        let mut typing = tick();
        typing.user_typing = true;
        assert!(!should_advance(&typing));
        // Ended tetap advance walau paused ikut true.
        let mut ended = tick();
        ended.ended = true;
        ended.paused = true;
        ended.current_secs = 30.0;
        assert!(should_advance(&ended));
    }

    #[test]
    fn loop_terdeteksi_dan_bukan_loop_biasa() {
        // Sampel lalu 29.7/30, sekarang balik 0.2 sambil diputar.
        let mut looped = tick();
        looped.current_secs = 0.2;
        looped.previous_current_secs = Some(29.7);
        assert!(should_advance(&looped));
        // Awal video biasa (sampel lalu juga awal): diam.
        let mut start = tick();
        start.current_secs = 0.2;
        start.previous_current_secs = Some(0.1);
        assert!(!should_advance(&start));
        // Video baru tanpa sampel: diam.
        let mut fresh = tick();
        fresh.current_secs = 0.2;
        fresh.previous_current_secs = None;
        assert!(!should_advance(&fresh));
        // Durasi tidak valid: diam.
        let mut invalid = tick();
        invalid.duration_secs = f64::NAN;
        assert!(!should_advance(&invalid));
    }

    #[test]
    fn script_idempotent_dan_flag_bisa_diubah() {
        let on = auto_scroll_script(true);
        let off = auto_scroll_script(false);
        assert!(on.contains("var enabled=true;"));
        assert!(off.contains("var enabled=false;"));
        assert!(on.contains("__yukisurfShorts"));
        assert!(on.contains("st.enabled=enabled;return;"));
        assert!(!on.contains("__ENABLED__"));
    }
}
