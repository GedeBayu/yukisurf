# Handoff YukiSurf

Dokumen ini untuk agent/pengembang berikutnya supaya bisa melanjutkan
tanpa mulai dari nol. Baca juga [ROADMAP.md](ROADMAP.md).

## Keputusan terkunci (pemilik, 2026-12-26)

- Nama **YukiSurf**. Browser Windows, shell **egui Rust murni**,
  mesin web **WebView2** (dipilih atas CEF dan Servo).
- Pencarian bawaan **DuckDuckGo** (Google/Bing pilihan di pengaturan).
- Tema **Yukino Glass**: latar `#0B1220`, aksen `#7FD4FF`, tanpa aksen
  hijau, kartu kaca radius 20, snowflake secukupnya, **tanpa nomor
  versi dan tanpa sebutan bahasa/teknologi di UI utama**, log/daftar
  panjang collapsible tertutup bawaan dengan state diingat, label
  jujur soal batas kemampuan. Spesifikasi lengkap: `docs/DESIGN.md`.
- Layout **ringkas tanpa ruang terbuang** (grid padat, bukan daftar
  satu kolom longgar). Pengaturan/profil pengguna **tidak boleh
  ter-reset diam-diam** antar update — itu bug.
- Repo publik, lisensi **Unlicense**. Dokumentasi GitHub diperbarui
  tiap milestone selesai.
- Aturan kerja pemilik: diskusi dulu sebelum membangun program/fitur
  besar, selalu beri saran/rekomendasi, selesaikan fitur tertunda satu
  modul sebelum pindah modul, log diagnostik harus live dan mencatat
  kegagalan nyata (tidak ada penolakan diam-diam).

## Arsitektur

- `src/main.rs` — jendela eframe, ikon.
- `src/app.rs` — shell egui: tab strip, toolbar, halaman tab baru,
  pengaturan (sejak 3.1.2 layout sidebar kategori Pilihan B
  pilihan pemilik: Umum/Adblock/Mode Beku (sejak milestone 4)/
  Izin situs/Pembaruan/Data, isi
  lebar penuh, sempit jadi baris tombol atas; jangan kunci lagi
  kartu Pengaturan ke lebar tetap 520 — itu menyisakan separuh
  jendela kosong; sejak 3.1.3 sidebar + isi juga wajib mengisi
  SELURUH tinggi di bawah toolbar — keluhan pemilik 3.1.2
  "terlalu banyak ruang kosong" vertikal — kategori jarang isi
  dua kolom/grid dengan log/panel mengembang menyerap sisa
  tinggi, ringkasan adblock di dasar sidebar tanpa nomor
  versi; sejak 3.1.4 napas layout ditambah — pemilik menilai
  3.1.3 "bagus tapi bagian kiri terlalu mepet" — padding
  halaman 24, sidebar 224, celah kolom 16, padding dalam
  kartu Pengaturan 20 lewat `settings_card()`, kolom
  Umum/Pembaruan 45:55, shortcut grid dua kolom; jangan
  kembalikan angka mepet 16/196/12/16; pemilik menyetujui
  layout 3.1.4 2026-12-27 "okay sudah bagus" — jangan ubah
  tanpa keluhan baru), panel log, shortcut sisi shell, sinkronisasi
  bounds/visibilitas controller. Panel egui (pengaturan/tab baru)
  menyembunyikan controller aktif untuk menghindari airspace;
  panel log mengecilkan bounds controller, bukan menyembunyikannya.
- `src/web.rs` — lapisan mesin web. Windows: WebView2 asli lewat
  crate `webview2-com` (API COM penuh; dibutuhkan adblock milestone 2
  untuk `WebResourceRequested` dan injeksi scriptlet sejak dokumen
  dimuat — jangan ganti ke abstraksi yang tidak menyediakan itu).
  Non-Windows: stub ber-API sama agar logika shell dan tes jalan di
  Linux; stub tidak merender web dan UI mengatakannya apa adanya.
  Event WebView2 (judul, sumber, navigasi, riwayat, jendela baru,
  izin, unduhan, favicon, proses gagal, shortcut) dikirim lewat
  kanal mpsc ke shell; callback juga `request_repaint`.
- `src/address.rs` — parsing address bar (URL vs pencarian) +
  mesin pencari. Logika murni, ada tes unit.
- `src/store.rs` — data di `%LOCALAPPDATA%\YukiSurf\`
  (`config.json`, `session.json`, `profile/`, `yukisurf.log`).
  Tulis atomik tmp+rename; berkas rusak dicadangkan ke
  `*.corrupt.bak` dan dicatat, tidak pernah reset diam-diam.
  Field config baru wajib punya default serde agar berkas lama tetap
  terbaca tanpa mereset field lain.
- `src/updater.rs` — updater dua klik dari GitHub Releases
  (milestone 1.1, pola FerraTune): API + fallback Atom feed anti
  rate limit 403, catatan rilis dari kedua jalur (Atom: HTML
  dibersihkan jadi teks), cache hasil cek 1 menit, unduh aset
  `YukiSurf.exe` dengan progres, verifikasi SHA-256 terhadap aset
  `.sha256`, self-replace (rename exe berjalan → salin baru →
  buka ulang → `cleanup_old_exe` saat start berikutnya), semua di
  worker thread dengan `UpdateEvent` ke shell. `CURRENT_VERSION`
  naik bersamaan tag rilis; nomor versi hanya tampil di bagian
  Pembaruan. Tidak ada update diam-diam.
- `src/adblock.rs` — adblock milestone 2+3+3.1: definisi 13
  daftar filter dan 3 sumber scriptlet/redirect + URL resmi,
  unduhan worker
  thread ke `filters/` + `metadata.json`, validasi unduhan
  (`validate_filter_list`: header daftar + minimal 10 aturan +
  baris terakhir utuh + content-length; alasan penolakan spesifik
  + ukuran byte di log),
  cache kompilasi `engine.dat`/`engine.key` (hash isi daftar dan
  sumber daya; batal sendiri bila salah satunya berubah),
  `AdblockShared` (mesin, toggle global, whitelist host, URL
  dokumen per tab, nama fungsi scriptlet, jumlah sumber daya) yang
  dipakai shell dan handler WebView2.
- `src/scriptlets.rs` — parser sumber daya scriptlet milestone 3.
  Modul ES resmi uBlock Origin diunduh mengikuti graf impor dari
  `scriptlets.js`, lalu deklarasi `function`/`class`,
  `registerScriptlet(...)`, dan `builtinScriptlets.push(...)`
  diubah menjadi `adblock::Resource` (konten base64, dependensi,
  alias, izin tepercaya). Brave `resources.json` sudah berbentuk
  array `Resource` adblock-rust dan tinggal divalidasi. Jangan
  membundel berkas hasil unduhan ini ke repo/rilis karena lisensi
  uBO GPL-3.0 dan Brave MPL-2.0.
- `src/freeze.rs` — Mode Beku milestone 4. Logika murni
  teruji Linux: keadaan Normal/Ringan/Penuh + manual
  (Otomatis/Paksa Beku/Paksa Bangun), validasi/pencocokan
  pemicu (launcher Riot tidak cocok preset game), keputusan
  per tab (audio/tenggang/tanda tidak pernah beku, tab
  tidur), parse info/kontrol media mini player. Lapisan
  Windows: jendela depan + snapshot proses read-only,
  prioritas shell Idle + EcoQoS dan pohon WebView2 milik
  sendiri (keturunan shell bernama msedgewebview2.exe saja)
  Below Normal + EcoQoS + pulih Normal, tombol media
  RegisterHotKey di thread sendiri hanya selama Mode Beku
  aktif. Non-Windows stub jujur. JANGAN sentuh proses
  pemicu/game; jangan tampilkan controller tab beku di
  sync_views (SetIsVisible(true) membangunkan TrySuspend).
- `src/toolbar.rs` — toolbar sembunyi otomatis milestone
  4.1. Logika murni teruji Linux (`ToolbarAutoHide`:
  hover tepi atas 6px + jeda 120ms, sembunyi 1,2 detik
  setelah mouse pergi + tenggang shortcut 1,6 detik,
  hysteresis, kunci Ctrl+Shift+H sesi saja, klasifikasi zona
  termasuk title bar untuk drag). Lapisan Windows hanya
  membaca posisi kursor relatif area klien
  (GetCursorPos+ClientToScreen read-only) karena mouse di
  atas HWND anak WebView2 tidak sampai ke egui. Muncul/
  hilang INSTAN tanpa animasi: panel egui vs airspace
  WebView2, animasi = resize bounds tiap frame = reflow/
  berkedip. Gerbang hover = jendela depan proses sendiri
  (`foreground_info().is_self`), BUKAN fokus egui (klik
  halaman memberi fokus ke HWND anak). Polling repaint 75ms
  hanya saat fitur menyala, tidak terkunci, tab website,
  jendela di depan.
- `src/clipboard.rs` — clipboard native Windows (salin/baca
  `CF_UNICODETEXT`, pola FerraTune) + logika tempel murni
  (sanitasi baris baru, ganti seleksi, kursor di akhir tempelan)
  untuk menu klik-kanan address bar. **PENTING**: feature
  `clipboard` eframe di Cargo.toml jangan dimatikan — tanpa itu
  egui-winit hanya memakai clipboard internal aplikasi, Ctrl+V
  dari aplikasi lain kosong dan `copy_text` tidak sampai ke
  clipboard Windows (bug yang dilaporkan pengguna di milestone
  2, diperbaiki 2.1). Tombol "Salin log" memakai jalur native
  ini + cadangan `copy_text`, sukses/gagal tercatat di log.
- `src/daily.rs` — fitur harian + profil privat milestone 5.
  Logika murni teruji Linux: bookmark dedupe/edit/hapus/cari,
  history dedupe 30 detik + batas 5000 + toggle, saran alamat
  bookmark>history, langkah zoom standar, format progres/
  kecepatan/perkiraan unduhan, keputusan catat/tidak catat
  privat (history/sesi/zoom/izin/unduhan), pewarisan privat
  jendela baru, label log tersamar, label hitungan find +
  skrip JS cadangan. Data: `bookmarks.json`, `history.json`,
  `downloads.json` (maks 200) atomik di folder data, rusak
  di-backup + log; config baru `no_history` + `zoom_by_host`
  serde default. **Profil privat**: controller InPrivate
  resmi WebView2 (`ICoreWebView2Environment10::
  CreateCoreWebView2ControllerOptions` +
  `SetIsInPrivateModeEnabled(true)` + profil
  "yukisurf-private" + `CreateCoreWebView2ControllerWithOptions`);
  semua tab privat satu sesi berbagi profil itu, WebView2
  membersihkannya saat controller privat terakhir tutup —
  jangan ganti ke profil biasa diam-diam bila API gagal,
  kegagalan harus jelas. Tab privat tidak masuk
  session/history/saran/zoom persisten/izin persisten/
  downloads.json; izin "selalu" privat hanya memori sesi
  (`AdblockShared::private_permissions`, dibersihkan saat
  sesi privat berakhir); log menyamarkan URL/judul/host
  privat ("tab privat") di semua jalur termasuk blocked log,
  Mode Beku, izin, unduhan, proses gagal — audit jalur log
  baru terhadap aturan ini. Whitelist + element picker
  dinonaktifkan di tab privat (menyimpan host). Bookmark
  eksplisit dan berkas unduhan dari tab privat tetap
  tersimpan (tindakan sadar, dinyatakan di UI/docs).
  **Unduhan**: registry thread-local DownloadOperation per
  id; jeda/lanjut/batal nyata, progres BytesReceivedChanged
  di-throttle 250ms, state selesai/batal melepas registry,
  jeda/terganggu dipertahankan untuk lanjut; nama bentrok
  unik, tidak menimpa. **Find**: API native
  `ICoreWebView2_28::Find` + `ICoreWebView2Environment15::
  CreateFindOptions` (bukan _27 — itu ScreenCapture);
  cadangan JS window.find hanya teks dokumen utama.
  **Zoom**: ZoomFactor controller, ZoomFactorChanged
  menangkap Ctrl+roda mouse; jaga cek berubah agar tidak
  loop umpan balik. **Layout panel 5.1**: screenshot
  pemilik milestone 5 membuktikan panel harian kacau
  (kartu 820 tengah, isi menggantung tengah vertikal,
  cari "...", teks terpotong) karena dibangun dalam
  `ui.horizontal` tanpa `ui.vertical` di dalam kartu —
  isi mewarisi baris horizontal sejajar tengah. Sekarang
  drawer kanan `daily_panel_layout` (520, maks 92%
  sempit, tinggi penuh, napas kanan 16), header atas,
  cari lebar penuh, daftar dua baris scroll internal;
  jangan kembalikan kerangka lama. Paragraf Tab privat
  baris pendek rata tengah (Label wrap satu paragraf di
  vertical_centered jadi justified bercelah). Panel
  perisai/izin/picker/saran/find/toolbar sempit memakai
  pola vertikal + lebar dibatasi jendela yang sama.
  **5.1.1**: label judul daftar berlebar tetap wajib
  `.halign(Align::Min)` — tanpa itu judul pendek rata
  tengah sementara judul panjang rata kiri (screenshot
  pemilik); diterapkan ke Riwayat/Bookmark/Unduhan/
  saran alamat/pemicu/mini player/izin. Lebar tab
  seragam `uniform_tab_width` + judul
  `tab_title_width` sisa persis: label judul tab berlebar
  bebas mendorong frame melebar mengikuti judul panjang,
  jangan kembalikan; indikator mengurangi judul, bukan
  melebarkan tab. **5.1.2**: halign saja TIDAK cukup —
  `ui.add_sized` memakai layout centered_and_justified
  sehingga label pendek tetap tengah (screenshot pemilik
  "Tab baru" menggantung tengah; judul Riwayat pendek
  juga). Label berlebar tetap wajib `left_label` (kotak
  tetap + layout kiri-ke-kanan), jangan kembalikan ke
  add_sized+halign. Strip tab: ruang kanan diukur dari
  label nyata (`toolbar_label_width`), rencana murni
  `tab_strip_plan` (snowflake + area scroll + tombol +
  selalu di luar scroll + tombol daftar tab saat
  overflow dianggarkan dari area), lantai tab 92
  (`TAB_WIDTH_MIN`), overflow scroll horizontal roda
  mouse, tab aktif digeser masuk via
  `tab_scroll_offset` saat activate/overflow baru,
  menu daftar tab Popup::menu CloseOnClickOutside
  (klik pindah menutup, × tetap terbuka). Tab sempit
  <150 label "Privat" dan <130 pin disembunyikan agar
  isi tidak meluber; jendela <900 judul mini player
  disembunyikan.
- `src/theme.rs` — palet Yukino Glass + snowflake gambar manual.
- `tools/make_icon.py` — ikon programatis (navy, Y ice-blue,
  snowflake) ke `assets/yukisurf.png` + `.ico` multi-ukuran;
  `build.rs` menyematkannya ke exe (pola FerraTune, llvm-rc saat
  cross-compile).

Detail WebView2 yang penting:

- Tiap tab = satu `ICoreWebView2Controller` child HWND jendela utama,
  bounds di bawah toolbar dalam piksel fisik (poin egui ×
  pixels_per_point). Tab tidak aktif `SetIsVisible(false)`.
- Controller tab hasil session-restore dibuat **malas** saat tab
  pertama diaktifkan (hemat RAM; fondasi tab tidur/Mode Beku).
- Runtime dicek sebelum fungsi loader dipanggil: `LoadLibraryW`
  `WebView2Loader.dll` dulu, lalu
  `GetAvailableCoreWebView2BrowserVersionString`. Windows LTSC
  pemilik belum tentu punya runtime; kalau hilang tampilkan halaman
  bantuan + tombol unduh resmi Microsoft, **jangan instal otomatis**.
  Versi runtime dicatat di log.
- Shortcut saat fokus di halaman lewat `AcceleratorKeyPressed`
  (Ctrl+T/W/L/R, F5, Ctrl+Tab/Shift+Tab, Ctrl+1..9,
  Ctrl+Shift+H kunci toolbar sejak 4.1); saat fokus di
  shell ditangani egui. Keduanya harus tetap jalan — tes di dalam
  dan di luar halaman.
- Izin situs (kamera/mikrofon/lokasi/notifikasi/dll.) sejak
  milestone 3.1 ditanyakan per situs lewat panel shell dengan
  deferral WebView2 (Izinkan sekali/Selalu/Tolak/Selalu tolak);
  keputusan tersimpan di config `site_permissions` dipakai
  langsung, panel yang diabaikan 60 detik ditolak otomatis +
  tercatat, semua keputusan masuk log. Args+deferral COM disimpan
  thread-local di `web.rs` karena hanya hidup di thread UI.
- Unduhan dasar: `DownloadStarting` diarahkan ke folder Downloads
  pengguna (nama unik bila bentrok), dialog bawaan disembunyikan,
  status dicatat di log. Download manager penuh milestone 5
  (fitur harian geser dari 4 atas persetujuan pemilik).
- Favicon lewat `ICoreWebView2_15::GetFavicon` (PNG) saat
  `FaviconChanged`; sebelum ada favicon, tab menampilkan inisial.

## Adblock (milestone 2+3+3.1 selesai; modul ditutup)

Mesin `adblock` 0.14 (adblock-rust Brave, MPL-2.0) tanpa feature
`single-thread` agar Engine Send+Sync (dikompilasi worker, dipakai
handler UI). Network blocking di `WebResourceRequested` semua tab
(filter `*` konteks ALL): konteks WebView2 dipetakan ke tipe
adblock-rust, fetch → xmlhttprequest (seperti uBO), source URL =
URL dokumen tab (dilacak dari NavigationStarting/SourceChanged).
Exception @@, $third-party, $domain, $important dihormati mesin;
$removeparam diterapkan lewat SetUri. **Dokumen utama tidak pernah
diblokir** (keputusan milestone 2: navigasi pengguna selalu jalan;
$document main-frame tidak ditegakkan, $generichide tetap bekerja
lewat kosmetik). Request terblokir dijawab respons kosong sesuai
tipe: script/style kosong, gambar GIF 1x1 transparan, subdocument
HTML kosong, sisanya 204. Sejak milestone 3.1 `$redirect`/`$redirect-rule` dilayani:
sumber daya jinak uBO (manifest `redirect-resources.js` + berkas
`web_accessible_resources/`, diunduh ke
`filters/scriptlets/redirect/`, tidak dibundel) dijawab sebagai
respons pengganti lewat `WebResourceRequested`; log diblokir
menandai "(redirect jinak)". Data URI dari mesin didekode di
`adblock::decode_data_uri`.

Cosmetic: CSS spesifik situs disuntik dua jalur — script
`AddScriptToExecuteOnDocumentCreated` dipasang di
NavigationStarting (dijaga cek host di dalam script, script lama
dicabut, MutationObserver memasang ulang style bila SPA
membuangnya) dan `ExecuteScript` di NavigationCompleted/
SourceChanged sebagai jaminan + rute SPA. Selector generik:
class/id halaman dikumpulkan sekali per navigasi (dibatasi
2000+2000) lalu `hidden_class_id_selectors`, kecuali $generichide.
Filter prosedural yang bisa jadi CSS murni ikut dipakai; sisanya
sejak 3.1 diterapkan mesin prosedural JS (`adblock::
procedural_script`: :has-text/:matches-attr/:matches-css
(-before/-after)/:matches-path/:min-text-length/:upward/:xpath +
aksi remove/remove-attr/remove-class/style, cek host, tanda
anti-dobel per tanda tangan filter, MutationObserver throttle
250ms, batas 5000 elemen). Situs
dengan ribuan selector spesifik (mis. detik.com ±5 ribu) berarti
script kosmetik besar; pantau di perangkat pemilik.

Filter list **diunduh dari sumbernya saat pertama jalan**, tidak
dibundel di repo maupun rilis (uBlock GPL-3.0, EasyList/EasyPrivacy
GPL-3.0/CC BY-SA 3.0, Fanboy CC BY 3.0, ABPindo GPL-3.0); atribusi
di Pengaturan > Adblock. Daftar: uBlock filters/privacy/badware/
quick-fixes (ublockorigin.github.io/uAssets), EasyList,
EasyPrivacy (easylist.to), Fanboy Annoyance termasuk anti-cookie
(secure.fanboy.co.nz), ABPindo (raw.githubusercontent.com).
Pembaruan manual lewat tombol; sejak 3.1 juga auto-update
terjadwal bila >24 jam (toggle `filter_auto_update`, status
`filter_last_update_*`, mesin lama tetap jalan selama unduhan).
Daftar 3.1: uBlock Annoyances + Cookie Notices dan Adblock
Warning Removal menyala bawaan; AdGuard Base + Tracking
Protection bawaan mati (config `disabled_lists`, agresif/
tumpang tindih). Semua daftar punya toggle persisten; yang mati
tidak diunduh/dikompilasi (status Disabled). URL baru terverifikasi
HTTP 200 + header judul 2026-12-26. Annoyances memakai berkas
`annoyances-others.txt`/`annoyances-cookies.txt` langsung karena
`annoyances.txt` hanya berisi `!#include`.
Gagal unduh: salinan lama dipakai bila ada (status "salinan
lama"), kalau tidak ada sama sekali browser jalan tanpa adblock
dan kegagalan tampil di Pengaturan + log, ada tombol coba lagi.

Scriptlet milestone 3 memakai API resmi adblock-rust 0.14:
`Engine::use_resources(resources)` memasang sumber daya dan
`url_cosmetic_resources(url).injected_script` menghasilkan script
untuk aturan `##+js(...)`. `Engine::serialize()` hanya menyimpan
data filter, bukan resources, jadi `use_resources` wajib dipanggil
setelah kompilasi maupun setelah deserialize cache. Sumber daya
diunduh ke `filters/scriptlets/`: graf modul resmi uBlock Origin
dari `https://raw.githubusercontent.com/gorhill/uBlock/master/src/js/resources/scriptlets.js`
(GPL-3.0; berkas `.js` disimpan di `filters/scriptlets/ubo/`) dan
`https://raw.githubusercontent.com/brave/adblock-resources/master/dist/resources.json`
(Brave adblock-resources, MPL-2.0; disimpan sebagai
`filters/scriptlets/brave-resources.json`). Keduanya tidak
dibundel. Status, jumlah, lisensi, dan atribusi tampil sejajar
daftar filter di Pengaturan > Adblock; tombol "Perbarui daftar
filter" memperbarui daftar dan scriptlet. Bila unduhan scriptlet
gagal, salinan lama dipakai bila valid; bila tidak ada, network
dan cosmetic tetap jalan, status/log menunjukkan kegagalan, dan
pengguna bisa mencoba lagi.

Parsing daftar memberi `PermissionMask` tepercaya hanya kepada
empat daftar `ubo-*`; EasyList, EasyPrivacy, Fanboy, dan ABPindo
memakai izin bawaan. Ini penting agar aturan tepercaya YouTube
dari daftar uBO diterapkan tanpa memberi kepercayaan yang sama ke
semua daftar. Script hasil rakitan disuntik lewat
`AddScriptToExecuteOnDocumentCreated` pada NavigationStarting,
dijaga cek hostname persis/subdomain di dalam wrapper, dan ID
script lama dicabut sebelum memasang yang baru. Toggle global mati
atau host whitelist berarti tidak ada CSS/scriptlet yang dipasang.
Scriptlet tidak diinjeksi ulang pada NavigationCompleted/rute SPA
agar proxy fungsi tidak dobel; CSS tetap punya jalur jaminan SPA.
Log utama mencatat jumlah + nama scriptlet per dokumen yang
memilikinya, panel perisai menampilkan status/nama halaman aktif,
dan kegagalan pemasangan script dicatat lewat event log WebView.

UI: perisai + penghitung per dokumen di toolbar (reset tiap
NavigationStarting), panel per situs (toggle whitelist host
persisten di config `adblock_whitelist`, cocok subdomain/induk,
berlaku setelah muat ulang), toggle global `adblock_enabled`,
log diblokir 300 baris terakhir (collapsible `blocked_log_open`
diingat, salin/bersihkan; log utama hanya ringkasan per halaman
agar berkas tidak banjir). Config lama terbaca via default serde.

Milestone 3.1 menutup modul: element picker (panel perisai,
JS di `web.rs` mengirim tag/id/class/leluhur lewat
chrome.webview.postMessage, selector stabil dibangun murni di
`adblock::build_picker_selector`, pratinjau sembunyi, Simpan/
Batal), aturan kustom tervalidasi `parse_filter` (penolakan
tampil + log, tanpa izin tepercaya, ikut kompilasi mesin lewat
`PrepareOptions.user_rules` bersama aturan picker), log diblokir
digabung ×N (`BlockedLog`, kunci tanpa query), dan lapisan
privasi: tracking prevention ketat via `ICoreWebView2Profile3`
(bawaan menyala; mati = Balanced, bukan None), pembersihan
parameter pelacak URL di navigasi utama + sub-sumber daya
(bawaan menyala), opsi jangan kirim cookie pihak ketiga (bawaan
MATI: bisa merusak login embed; WebView2 tidak punya API blokir
penyimpanan cookie pihak ketiga, jadi header Cookie dibuang di
WebResourceRequested — label UI mengatakan apa adanya). Whitelist
per situs mengecualikan pembersihan parameter/cookie.

Milestone 3.1.1 memperbaiki validasi unduhan: di laptop pemilik
10 daftar aktif (226.485 aturan, scriptlet 270 sumber daya) tetapi
Adblock Warning Removal + AdGuard Base + AdGuard Tracking
Protection gagal karena berkas resminya tidak diakhiri newline
(antiadblockfilters.txt berakhir komentar penutup, AdGuard CRLF
tanpa newline akhir) dan validasi lama mewajibkan `\n` akhir.
Jangan kembalikan syarat newline itu; daftar sah lain bisa
berakhir tanpa newline. Penggantinya header daftar + minimal 10
aturan + baris terakhir utuh + content-length, dan penolakan
mencatat alasan persis + ukuran byte. Konfirmasi di laptop pemilik
2026-12-27: 13 daftar aktif semua, 919.304 aturan, scriptlet
270 sumber daya, 1.636 request diblokir dalam sesi.

Jujur soal batas: iklan first-party (Spotify/YouTube) perang
kucing-tikus, tidak ada jaminan 100%. Uji pemilik milestone 3:
YouTube 4/10, YouTube Music 3/10 (dari 7/10), Spotify 3/10 (dari
8/10) kena iklan lawan Brave 2/10. Spotify/YouTube/YouTube
Music/GitHub/Discord web tidak boleh rusak: exception daftar
dihormati, endpoint esensial diuji di uji live. CNAME uncloaking
DITUNDA eksplisit (pemeriksaan DNS per request: latensi +
privasi). Ukur ulang 10 lagu yang sama masih pending.

## Mode Beku (milestone 4; terbukti di log perangkat pemilik)

Fitur khas pemilik: prioritas dan pemakaian YukiSurf jatuh ke titik
terendah saat main Valorant (sambil dengar lagu) dan saat kerja
AutoCAD/Revit. Disetujui dibangun 2026-12-27 termasuk mini player
sekalian; fitur harian (bookmark/history/download manager/find/
zoom/profil privat) geser milestone 5, tercatat di ROADMAP.

- Pemicu **hybrid** tiga keadaan: Normal / Beku Ringan (pemicu
  berjalan, pengguna di YukiSurf: tab latar beku, tab aktif
  normal) / Beku Penuh (pemicu jendela depan: semua tab tanpa
  audio beku). Preset Valorant hanya proses game
  `VALORANT-Win64-Shipping.exe` (bukan launcher Riot), AutoCAD
  `acad.exe`, Revit `Revit.exe`; daftar bisa diedit pengguna
  (validasi nama exe, persisten config `freeze_triggers`).
  Deteksi jendela depan + snapshot proses read-only, polling
  1 detik di tick shell (`freeze_tick` di app.rs; repaint
  terjadwal 1 detik menjaga tick saat jendela di belakang game).
- Tab tanpa audio dibekukan `TrySuspend` (ICoreWebView2_3) +
  target memori rendah (ICoreWebView2_19), controller
  disembunyikan dulu; ikon salju di tab; bangun satu-satu saat
  diklik/alt-tab/navigasi/audio. Kegagalan dicatat spesifik,
  percobaan ulang cooldown 30 detik. Tab hasil restore yang
  belum pernah diaktifkan tidak punya controller dan tidak
  perlu dibekukan (sudah malas).
- Tab musik tetap hidup dari **web mana pun**: pengecualian
  lewat `IsDocumentPlayingAudio` (ICoreWebView2_8, event +
  polling tiap tick untuk tab berhalaman tidak beku), masa
  tenggang bawaan 60 detik bisa diatur, tanda manual
  "jangan bekukan" per tab (klik kanan tab/kategori Mode
  Beku, persisten di session.json `no_freeze`).
  **Debounce wajib (4.1.1)**: log pemilik 2026-12-27
  membuktikan nilai mentah berosilasi di tab YouTube biasa
  (pasangan berhenti/terdeteksi belasan kali, kadang detik
  yang sama) dan dulu event+polling menulis state langsung
  tanpa debounce sehingga tiap osilasi jadi log + reset
  tenggang. Sekarang semua sumber masuk
  `freeze::AudioDebounce` per tab lewat `set_tab_audio`:
  mulai diakui segera, berhenti setelah "tidak audio"
  stabil 3 detik (`AUDIO_STOP_STABLE_MS`), masa tenggang
  dari awal senyap tak terputus, log hanya transisi stabil
  (kedip diringkas hitungan), ikon/mini player ikut state
  stabil. Polling wajib mengumpan SEMUA hasil bacaan (bukan
  hanya yang beda dari state stabil) agar berhenti stabil
  terkonfirmasi/dibatalkan. Jangan kembalikan penulisan
  state audio langsung dari event/polling.
- Bukti perangkat 2026-12-27 (log pemilik): Normal->Beku
  Ringan pemicu VALORANT-Win64-Shipping.exe, tab latar beku
  TrySuspend berhasil, tombol media 3 terdaftar,
  Ringan->Penuh shell Idle+EcoQoS + WebView2 8/8 Below
  Normal+EcoQoS, pekerjaan latar ditunda, Penuh->Ringan
  prioritas pulih Normal 8/8. Belum dilaporkan: ukuran
  CPU/RAM, mini player, launcher Riot tidak memicu.
- Prioritas Beku Penuh: shell Idle + EcoQoS, pohon WebView2
  milik sendiri Below Normal + EcoQoS (tab musik tidak Idle
  agar audio tidak patah-patah); pulih Normal saat keluar
  Beku Penuh dan saat aplikasi ditutup. Beku Ringan tidak
  menurunkan prioritas (tab aktif normal). Hanya proses
  YukiSurf sendiri; proses Valorant tidak disentuh sama
  sekali (keputusan keamanan Vanguard pemilik, sama seperti
  FerraTune). Perubahan/kegagalan per proses dicatat di log.
- Pekerjaan latar ditunda selama Beku Penuh: pembaruan
  otomatis daftar filter/scriptlet dan cek pembaruan aplikasi
  (termasuk cek saat dibuka) menunggu bangun; cek manual
  pengguna tetap boleh. Unduhan yang sudah berjalan
  dibiarkan selesai — WebView2 tidak menyediakan jeda paksa
  yang aman; batas ini dinyatakan di UI/docs.
- Tombol manual toolbar berputar Otomatis/Paksa Beku/Paksa
  Bangun. Paksa Beku berlaku juga bila toggle otomatis mati
  (perintah eksplisit pengguna); Paksa Bangun juga mematikan
  tab tidur. Kategori Mode Beku di sidebar Pengaturan:
  toggle, pemicu edit, tenggang, tab tidur, status live,
  log Mode Beku live salin/bersihkan.
- **Tab tidur umum**: tab latar tak disentuh melewati batas
  (bawaan 15 menit, bisa 5/15/30/mati) dibekukan kecuali
  audio/ditandai/aktif; bangun saat diklik.
- **Mini player** di tab strip saat ada tab musik (terdeteksi
  audio atau info media): judul lagu (MediaSession) atau
  judul tab, prev/play-pause/next, klik judul melompat ke
  tab. Polling info 2 detik via ExecuteScript; kontrol
  lewat elemen media/tombol halaman dikenal
  (YouTube/YouTube Music/Spotify + label aria umum hanya
  dalam konteks media, pencocokan kata utuh); tombol yang
  tidak terdeteksi nonaktif + keterangan jujur; hasil aksi
  dicatat. **Tombol media keyboard** RegisterHotKey
  (play/pause/next/prev, MOD_NOREPEAT) hanya selama keadaan
  Ringan/Penuh, dilepas saat Normal; kegagalan registrasi
  (sudah dipakai aplikasi lain) dicatat. Batas: SMTC/
  aplikasi lain mungkin juga menangani tombol yang sama;
  perilaku saat Valorant fullscreen belum teruji.
- Semua transisi/pembekuan/pembangunan/prioritas/penundaan
  masuk log Mode Beku + log diagnostik dengan alasan; tidak
  ada kegagalan diam-diam. Config lama terbaca (default
  serde: Mode Beku menyala, 3 preset, tenggang 60, tidur
  15); daftar pemicu kosong pilihan pengguna dihormati.

## Toolbar sembunyi otomatis (milestone 4.1)

Diminta pemilik 2026-12-27 ("bisakah bagian ini di hide?
Agar lebih bersih tampilannya saat sedang di website"),
pilihan: toolbar atas sembunyi otomatis, hover muncul.
Milestone 4 sudah terbit sebelum 4.1 dibangun; toolbar
terverifikasi sempurna di laptop pemilik 2026-12-27 ("bisa
dan jalan sempurna", Ctrl+L/Ctrl+Shift+H bisa, tab baru/
Pengaturan selalu tampil). Ukuran CPU/RAM Mode Beku +
ukur ulang 10 lagu masih pending.

- Toggle config `toolbar_auto_hide` **bawaan menyala**,
  termasuk config lama tanpa field ini (permintaan
  pemilik); pilihan mati persisten dihormati. Kontrol di
  Pengaturan > Umum (checkbox + kunci tampil + penjelasan)
  dan tombol cepat Auto-sembunyi di tab strip; toggle/kunci
  dicatat di log, hover rutin tidak.
- Sembunyi hanya saat tab website aktif + runtime siap.
  Halaman tab baru, Pengaturan, panel Log/perisai/izin/
  picker, address bar diedit/difokus, dan menu konteks
  terbuka memaksa toolbar tampil. Muncul juga lewat Ctrl+L,
  Ctrl+T, pindah tab (Ctrl+Tab/Ctrl+1..9), tab website baru
  dari halaman, dengan tenggang 1,6 detik.
- Ctrl+Shift+H kunci tampil/otomatis: dari halaman lewat
  `Shortcut::ToggleToolbarLock` (AcceleratorKeyPressed di
  web.rs, VK_H ctrl+shift), dari shell lewat egui_shortcuts.
  Kunci hanya sesi ini (tidak persisten) supaya penyelamat
  selalu kembali otomatis setelah restart. Tercantum di
  daftar shortcut Umum.
- Bounds WebView2 mengikuti tampil/sembunyi lewat
  CentralPanel + sync_views yang sama; tab beku tidak
  ditampilkan controller-nya sehingga perubahan bounds
  tidak membangunkannya. Mini player ikut sembunyi bersama
  toolbar dan berfungsi saat muncul; tombol media Mode
  Beku tidak bergantung toolbar.
- Jangan kembalikan gerbang hover ke fokus egui dan jangan
  animasikan tinggi panel toolbar (lihat src/toolbar.rs).

## Unduhan gaya IDM (milestone 5.2)

Pemilik memilih opsi A (dialog IDM penuh) dari foto
konfigurasi IDM-nya. Mekanisme wajib dipertahankan:

- `DownloadStarting` SELALU ditahan `GetDeferral`
  (args+deferral+operasi di thread-local
  `PENDING_DOWNLOADS` web.rs), shell menerima
  `WebEvent::DownloadPrompt`, menentukan kategori/
  folder dari config, menjawab
  `Engine::resolve_download`: Some =
  SetResultFilePath+SetHandled(true)+SetCancel(false)+
  Complete lalu daftar operasi + handler progres;
  None = SetCancel(true)+SetHandled(true)+Complete.
  Toggle tanya mati pun lewat jalur ini (shell langsung
  menjawab start) supaya keputusan tunggal. Deferral
  gagal = unduh langsung Downloads + log (perilaku lama).
- "Nanti" (antre): WebView2 tidak bisa menahan operasi
  sebelum mulai — operasi dimulai lalu `Pause()`
  segera, tanda di `QUEUED_DOWNLOADS`, Pause dicoba
  lagi di `emit_download_progress` sampai dijeda
  teramati, status shell `Queued` label jujur
  "antre (dijeda)", Mulai = Resume (tanda antre dibuang
  dulu), Batal = Cancel. Byte masuk >1 MB saat antre =
  peringatan log sekali (`QUEUED_PAUSE_WARNED`).
  Jangan klaim antrean tidak mengunduh byte sama sekali.
- Kategori murni di `daily.rs`
  (`default_download_categories` persis IDM pemilik
  termasuk pola awalan `r0*`/`r1*`, `category_index_for`
  case-insensitive + .tar.gz + query dibuang,
  `validate_categories`/`validate_subfolder` menolak
  dobel/traversal/absolut, `sanitize_file_name`,
  `unique_file_name` mempertahankan .tar.gz).
  Config `download_ask_before` + `download_split_folders`
  bawaan menyala termasuk config lama,
  `download_categories` bawaan IDM; edit tidak sah tidak
  disimpan dan unduhan memakai bawaan sampai diperbaiki
  (`effective_download_categories`). Folder kategori
  gagal dibuat = fallback Downloads + log + notifikasi.
- Dialog antre FIFO di shell, satu tampil, timeout
  5 menit sejak tampil (`DOWNLOAD_DIALOG_TIMEOUT_SECS`)
  lalu batal + log; dialog menggantikan area konten
  (controller disembunyikan, anti-airspace) dan memaksa
  toolbar tampil — termasuk saat Beku Penuh supaya bisa
  dijawab. Pilih folder = SHBrowseForFolderW
  (feature Win32_UI_Shell_Common), kolom path tetap
  bisa diedit manual (wajib absolut).
- Notifikasi panel bawah (mengecilkan bounds WebView2
  sebentar): overlay egui biasa akan tertutup HWND
  halaman, jangan ganti ke Area melayang. Maks tampil
  3, hilang otomatis, toolbar tersembunyi tidak dipaksa.
  5.2.1 (screenshot pemilik: dialog ±975 kiri atas isian
  560, strip notifikasi selebar jendela 106): kartu
  dialog dikunci `download_dialog_rect` maks 620 tengah
  area konten, isian mengisi lebar dalam kartu — jangan
  kembalikan Frame tanpa rect terkunci di
  vertical_centered. Kartu notifikasi maks 400, strip
  `download_notification_geometry` 92/1 kartu, satu
  kartu per unduhan (`upsert_download_notification`:
  selesai/gagal menggantikan mulai, antre maks 4,
  tampil maks 2); strip
  tetap selebar jendela karena HWND persegi panjang
  tidak bisa berbentuk L — jangan klaim bisa.
- Privat: dialog/notifikasi sesi boleh menyebut nama,
  log TIDAK menyebut nama/alamat privat (diperketat
  5.2; sebelumnya nama masuk log), riwayat persisten
  tetap tanpa unduhan privat, folder kategori sama.
- Teruji laptop 5.2: dialog Compressed +
  Downloads\Compressed, notifikasi selesai pojok kanan
  toolbar tersembunyi. Belum teruji: Pause antrean
  asli, SHBrowseForFolderW, folder kategori lain,
  layout 5.2.1 di layar pemilik.

## Installer + browser default (milestone 6)

Disetujui pemilik 2026-12-29 setelah 5.2.1 disetujui
("okay bisa di lanjut"). Pola YukiType diadaptasi.

- `installer/YukiSurf.iss`: per-pengguna
  `%LOCALAPPDATA%\Programs\YukiSurf`, tanpa admin,
  Start Menu, Desktop opsional tidak tercentang,
  jalankan setelah instal opsional, AppMutex =
  `instance::MUTEX_NAME` (jaga sinkron; installer
  meminta instance berjalan — termasuk salinan
  Downloads — menutup sebelum berkas diganti),
  uninstaller tanya hapus data
  `%LOCALAPPDATA%\YukiSurf` bawaan No/simpan (silent
  juga simpan), belum ditandatangani (SmartScreen).
  AppId tetap selamanya, jangan ganti.
- Satu instance `src/instance.rs`: mutex bernama sesi
  `YukiSurf.SingleInstance.7c1d9a42-...` + named pipe
  `\\.\pipe\YukiSurf.SingleInstance.7c1d9a42-...`.
  Peluncuran kedua: `parse_targets` (URL skema
  eksplisit, berkas .html/.htm -> file:// ter-encode;
  flag dan berkas lain diabaikan) diteruskan satu per
  baris lewat pipe (coba ulang 3 detik, pendengar
  mungkin belum siap), lalu keluar diam. Shell
  (`drain_instance_events`) membuka tab baru +
  ViewportCommand Minimized(false)/Focus +
  `instance::focus_window` (SW_RESTORE/SetForegroundWindow),
  semua tercatat di log; kegagalan pendengar pipe
  dicatat sekali, bukan diam. Target awal proses utama
  dibuka tab malas di atas sesi pulih (tab kosong
  tunggal dipakai ulang).
- Serah-terima updater: `updater.rs` membuka exe baru
  dengan `--after-update`; `instance::decide` membuat
  instance baru menunggu mutex bebas maks 10 detik
  alih-alih meneruskan + keluar (deadlock/kehilangan
  jendela). Jangan hapus argumen itu.
- Browser default `src/default_browser.rs`:
  `registry_entries(exe)` sumber kebenaran daftar HKCU
  (StartMenuInternet\YukiSurf + DefaultIcon +
  shell\open\command, Capabilities ApplicationName/
  Description/Icon + URLAssociations http/https +
  FileAssociations .htm/.html -> ProgId YukiSurfHTML,
  Classes\YukiSurfHTML + DefaultIcon +
  shell\open\command `"%1"`, RegisteredApplications,
  Classes\.htm/.html\OpenWithProgids). Installer
  menulis daftar yang sama di [Registry] dengan
  uninsdeletekey/uninsdeletevalue — ubah keduanya
  bersamaan. JANGAN menulis UserChoice: itu wilayah
  Windows, pilihan akhir pengguna di Pengaturan
  Aplikasi default (aturan Windows 11).
- `refresh_if_registered` saat start: segarkan path
  hanya bila registrasi menunjuk folder yang sama
  dengan exe berjalan atau exe terdaftar hilang;
  salinan portabel folder lain tidak merebut
  registrasi terpasang. `status()` membaca UserChoice
  http+https ProgId. Pengaturan > Umum (kartu Umum,
  di bawah mesin pencari, dua layout): status jujur +
  "Jadikan browser default" (register ulang + buka
  `ms-settings:defaultapps?registeredAppUser=YukiSurf`,
  cadangan halaman umum) + "Periksa lagi"; hasil ke
  log diagnostik. Status di-cache, disegarkan saat
  tombol ditekan, bukan tiap frame.
- CI (`.github/workflows/ci.yml`): push main/tag/PR;
  installer dikompilasi tiap push (ISCC bawaan image,
  cadangan Chocolatey), `YukiSurf.ps1` dibuat dari exe
  hasil build CI dan diuji `-VerifyOnly` + `-SelfTest`
  di Windows CI, push tag `v*` mengunggah Setup +
  SHA-256 dan `YukiSurf.ps1` + SHA-256 ke rilis tag
  (tunggu rilis manual maks 10 menit, `--clobber`,
  permissions contents: write) — total 8 aset. Versi
  non-tag bawaan skrip CI `0.1.3`;
  naikkan bersama CURRENT_VERSION.
- Terkonfirmasi di laptop pemilik 2026-12-30 (tes satu
  jalan 6 langkah semua lolos): Setup 6.1 terpasang, data
  lama utuh, browser default + link aplikasi lain membuka
  tab di jendela yang sama, popup tidak terpental,
  uninstall menjawab No (simpan data) + pasang lagi data
  kembali. Karena itu v0.1.0 dikunci dan terbit rilis penuh
  2026-12-30 (Latest, 8 aset), isi sama 6.1 tanpa perubahan
  fitur. Update dua klik 6.1 -> 0.1.0 belum terkonfirmasi
  pemilik — jangan klaim sudah.
  Rincian yang tidak disebut dalam 6 langkah itu (mis.
  fokus dari minimize, serah-terima mutex updater dua
  klik dari salinan terpasang, uninstall Yes) jangan
  diklaim terkonfirmasi terpisah.

## Build & rilis

Lihat [docs/RELEASING.md](docs/RELEASING.md). Ringkasnya: fmt +
clippy (termasuk target Windows) + tes, cross-compile
`cargo xwin build --release --target x86_64-pc-windows-msvc` dari
Linux, kemas zip + exe lepas, masing-masing `.sha256`, rilis
per milestone di GitHub (prerelease untuk milestone; v0.1.0
rilis penuh terbit 2026-12-30; v0.1.1 terbit 2026-12-31;
v0.1.2 terbit 2026-12-31; v0.1.3 disiapkan belum terbit),
CI Windows
sebagai verifikasi
dan pengompilasi/pengunggah installer Setup + SHA-256 serta
pembuat/penguji/pengunggah `YukiSurf.ps1` + SHA-256 pada tag
(total 8 aset). Sejak milestone 1.1 pengguna update dari dalam
aplikasi (dua klik); unduh manual hanya untuk memasang pertama kali.

## Pemblokir popup/popunder (milestone 6.1)

Screenshot pemilik 2026-12-29: YouTube terpental tab
about:blank, terkadang langsung Shopee. Kebijakan di
`adblock::popup_policy` + `AdblockShared::check_popup`
(dipanggil handler NewWindowRequested di `web.rs`,
IsUserInitiated dibaca dari args): toggle config
`block_ad_popups` bawaan menyala termasuk config lama,
whitelist situs sumber bebas; skema about/data/
javascript/blob/vbscript/kosong diblokir walau klik
(kendaraan popunder), tanpa klik diblokir, aturan
mesin tipe request "popup" ($popup/$all; tanpa tipe
tidak cocok) diblokir; sisanya jadi tab. Terblokir =
event Blocked kind "popup: <alasan>" (perisai + log
ter-dedupe, privat hanya hitungan). Penjaga shell:
tab hasil popup ditandai `Tab.popup_origin`
(opener/initial host, waktu, interacted); NavStarting
membawa user_initiated; `popup_navigation_blocked`
menutup tab yang pindah sendiri ke domain ketiga
dalam 60 detik (balik ke opener/gerbang auth dikenal
boleh; klik di tab popup dan navigate_tab pengguna
mematikan penjaga). Jangan longgarkan about:blank
tanpa penjaga: itu jalur Shopee-nya. Batas: popup
https afiliasi langsung hasil klik jebakan tanpa
aturan $popup tidak terbedakan dari target=_blank sah.

## YukiSurf.ps1 offline (launcher 1.1.1)

Bahan agar agen lain bisa ikut mengerjakan: satu berkas PowerShell
offline dengan `YukiSurf.exe` tertanam (zip base64) untuk pasang
pertama/repair/laptop baru. **Sumber launcher adalah
`tools/yukisurf_ps1_template.ps1`** (placeholder `__VERSION__`,
`__EXE_SHA256__`, `__ZIP_SHA256__`, `__PAYLOAD_BASE64__`); generator
`tools/make_offline_ps1.py`. Jangan edit `dist/YukiSurf.ps1` hasil
generate atau payload manual — ubah template lalu regenerate persis:

```sh
python3 tools/make_offline_ps1.py <versi> <zip-berisi-tepat-YukiSurf.exe> <YukiSurf.exe> dist/YukiSurf.ps1
```

Riwayat: launcher 1.0.0 Shota (pasang sekali, lalu jalankan yang
ada); 1.1.0 dari agen lain (payload byte-identik, terverifikasi
Shota; instalasi atomik + cadangan `YukiSurf.exe.bak` + rollback,
kunci mutex antar-proses, pengutipan argumen Windows benar, mode
`-VerifyOnly`/`-Info`/`-SelfTest`/`-InstallOnly`/`-Upgrade`/
`-Repair`/`-RestoreBackup`/`-CreateShortcut`/`-RemoveShortcut`/
`-Uninstall` data dipertahankan kecuali `-RemoveData` + konfirmasi,
`-Wait`/`-Quiet`/`-NoPause`/`-LogFile`/`-InstallDir`, kode keluar
0/1/2 verifikasi/3 proses-kunci/4 downgrade ditolak/5 tidak
didukung; agen lain melaporkan uji PowerShell 7.4.6 lulus);
1.1.1 audit Shota menutup lubang downgrade: penanda
`.yukisurf-ps1-version` tidak mengikuti update dua klik, jadi
`-Upgrade` 1.1.0 bisa menimpa exe hasil updater yang lebih baru
bila penanda sama/tidak dikenal — 1.1.1 menolak kedua kasus itu
(exit 4), `-Upgrade` hanya bila penanda terbukti lebih lama.
`-Repair`/`-ForceReinstall` tetap jalur ganti eksplisit dengan
cadangan. Exe terpasang yang jelas rusak (kosong/bukan PE)
diperbaiki otomatis dari payload; bila sebelumnya hasil updater
lebih baru, pengguna update lagi dari dalam YukiSurf.

Perilaku bawaan jangan diubah: pasang hanya bila exe hilang/rusak,
selain itu jalankan exe terpasang apa adanya ke
`%LOCALAPPDATA%\Programs\YukiSurf`. Sesudah pasang pertama
pengguna **hanya update dari dalam YukiSurf** (updater dua klik);
script lama tidak menurunkan versi. Verifikasi SHA-256 payload zip
dan exe sebelum/sesudah tulis wajib. `-Uninstall` script hanya
menghapus pemasangan script; pemasangan Setup/browser default
di-uninstall lewat Pengaturan Windows agar registrasi bersih.

CI: langkah "Generate and test YukiSurf.ps1" menyalin
`target/release/yukisurf.exe` jadi staging `YukiSurf.exe`, membuat
zip berisi tepat berkas itu, menjalankan generator (versi dari tag
`v*` tanpa `v`, fallback non-tag `0.1.0`), menulis
`YukiSurf.ps1.sha256` format `<hash>  YukiSurf.ps1`, lalu
`pwsh -NoProfile -File dist/YukiSurf.ps1 -VerifyOnly` dan
`-SelfTest` (gagal bila exit bukan 0), upload artifact, dan pada
tag upload ps1 + sha `--clobber` bersama Setup (total 8 aset).
Payload ps1 CI berasal dari exe build CI, jadi hash-nya bisa beda
dari exe manual cross-compile; updater tetap mengonsumsi aset
`YukiSurf.exe` manual.

Status perangkat: screenshot pemilik 2026-12-30 menunjukkan 6.1
terpasang dan sudah versi terbaru dengan log pembaruan bersih,
dan tes gerbang v0.1.0 hari yang sama lolos (lihat bagian
installer). Jalan PowerShell launcher 1.1.1 di perangkat pemilik
masih pending (`-VerifyOnly`, `-SelfTest`, jalan biasa tanpa
menimpa) — tidak termasuk 6 langkah tes gerbang.

## Batas verifikasi

Perilaku WebView2 (fokus, shortcut, resize/DPI, airspace panel,
favicon, runtime LTSC, login persisten), self-replace/relaunch
updater, adblock WebView2 asli (WebResourceRequested, injeksi
CSS/scriptlet document-created, timing sebelum player YouTube,
SPA), dan Mode Beku asli (TrySuspend/Resume, deteksi audio,
prioritas/EcoQoS pohon WebView2, RegisterHotKey media saat
game fullscreen, mini player di YouTube/YouTube Music/Spotify
sungguhan), dan hover toolbar otomatis asli (posisi kursor
di atas WebView2, gerbang jendela depan, Ctrl+Shift+H dari
halaman, drag title bar), isolasi InPrivate asli (login
privat vs biasa, bersih setelah tab privat terakhir tutup),
jeda/lanjut/batal unduhan asli, Find native, ZoomFactor
asli **tidak bisa dites dari Linux** — hanya terkompilasi;
logika murninya teruji unit. Installer Inno Setup, pipe
single-instance, registrasi/status browser default, dan deep
link Pengaturan Aplikasi default juga tidak bisa dites dari
Linux, tetapi jalur utamanya sudah terkonfirmasi di laptop
pemilik 2026-12-30 (tes gerbang v0.1.0 di atas). Mesin
adblock dan perakitan scriptlet teruji di Linux dengan daftar serta
sumber daya sungguhan; hasil anti-iklan YouTube tetap hanya terbukti
di laptop pemilik. Setiap milestone wajib disertai
checklist tes sekali jalan untuk laptop pemilik, dan jangan klaim
fitur Windows bekerja sebelum pemilik mengonfirmasi di perangkatnya.


## v0.1.1 — Auto-scroll Shorts + anti-adblock YouTube (terbit 2026-12-31)

Auto-scroll Shorts (`src/shorts.rs`, logika murni + JS
idempotent `window.__yukisurfShorts`, polling 500ms): config
`auto_scroll_shorts` bawaan mati termasuk config lama; tombol
Shorts toolbar (sembunyi < 900px, lebar cadangan terukur dari
label nyata) + checkbox Pengaturan > Umum; shell mengirim flag
ke tab Shorts aktif tidak beku saja (`apply_shorts_auto_scroll`
di activate/freeze/resume/Source/NavCompleted/toggle), tab lain
menerima flag mati. Guard host ketat youtube/www/m +
`/shorts/<id>`; advance sekali per id (ended/dekat akhir
0,35 dtk/loop), jeda pengguna/mengetik/latar tidak advance;
klik tombol next Shorts, fallback ArrowDown + scroll container.
Advance rutin sengaja tidak dilog; toggle + kegagalan injeksi
dilog tanpa URL privat. Jangan longgarkan guard host/path.

Anti-adblock YouTube: pemilik kena dinding 2026-12-31 dengan
perisai "scriptlet tidak ada yang cocok" padahal 13 daftar +
273 sumber daya segar. Reproduksi lokal unduhan resmi hari itu:
14 scriptlet cocok www.youtube.com/watch (154 sumber daya uBO
persis pemilik), rakitan lolos node --check + jalan. Jadi bukan
format baru/izin trusted/host. Celah nyata yang diperbaiki:
jaminan injeksi scriptlet di `apply_cosmetic` (sebelumnya hanya
CSS/prosedural) dengan penanda per host
`scriptlets::wrap_scriptlet_script`; tab terbuka menerima ulang
cosmetic+scriptlet + nama perisai segar setelah mesin
terpasang/diupdate (`TabView::reapply_cosmetic`, cosmetic
dibagi Rc ke TabView); validasi uBO mewajibkan
`UBO_KEY_SCRIPTLETS` (salinan lama tanpa dependensi induk/
scriptlet anti-adblock ditolak disebut namanya, diunduh ulang);
unduhan dicoba 3 kali; perisai/log menyebut sumber
mati/gagal/basi + log khusus YouTube tanpa scriptlet cocok.
Batas: scriptlet lama host sama tidak diganti di tempat
(penanda), muat ulang setelah update daftar; deteksi YouTube
kucing-kucingan, dinding bisa kembali. Tes live ignorable
`live_scriptlet_resources` kini menegaskan scriptlet kunci
YouTube; jangan bundel daftar/sumber unduhan ke repo.

## v0.1.3 — scriptletGlobals (2026-12-31; belum terbit)

Bukti pemilik v0.1.2: perisai 14 scriptlet diterapkan, 55
diblokir, dinding tetap kena sesi login; cookie pihak
ketiga dimatikan tidak membantu; tab privat tanpa login
jalan. Akar terbukti di `wrap_scriptlet_script`
(src/scriptlets.rs): `scriptletGlobals` tidak didefinisikan
penyuntik. Scriptlet uBO mengharapkannya (bcSecret/
warOrigin/logLevel); pemanggil pertama safeSelf() melempar
ReferenceError dan invokasi pertama mati diam-diam — di
YouTube json-prune utama playerResponse.adPlacements
(Node VM 2026-12-31: 36 invokasi, pertama gagal, sisanya
jalan karena safeSelf.safe ter-cache); prevent-xhr mati
membaca warOrigin. Perbaikan: `var scriptletGlobals={};`
sebelum script; objek kosong = tanpa logger/WAR seperti
uBO logger tertutup. JANGAN hapus baris itu. Jujur:
penandaan akun/server masih mungkin; `$replace` tidak
didukung adblock-rust. Belum terbit/teruji perangkat.
Tombol Hapus data situs ini (panel perisai, v0.1.3):
`cookie_domains_to_clear` host+induk terdekat (akhiran
co.id/co.uk/com.au dsb. tidak pernah induk),
`clear_site_action` konfirmasi dua langkah (privat
Blocked), TabView::clear_site_data enumerasi GetCookies
per domain + DeleteCookie (DeleteCookies* mewajibkan nama)
+ local/sessionStorage origin aktif, SiteDataCleared ->
log jumlah/gagal + reload otomatis; host privat tidak
dilog. Jangan ganti jadi DeleteAllCookies.

## v0.1.2 — Timing injeksi scriptlet (terbit 2026-12-31)

Umpan balik pemilik di v0.1.1: auto-scroll Shorts jalan
lancar tanpa kendala (terverifikasi 2026-12-31), dinding
"Pemblokir iklan" YouTube masih kena. Akar timing:
`AddScriptToExecuteOnDocumentCreated` asinkron; Microsoft
hanya menjamin script sebelum script halaman pada navigasi
berikutnya setelah handler registrasi selesai. Registrasi
di NavigationStarting (cara lama) berlomba dengan pembuatan
dokumen tujuan.

Perbaikan di `src/web.rs` + `src/app.rs`:
`TabView::navigate` memanggil `prepare_cosmetic(wait=true)`
— registrasi ditunggu (`wait_for_async_operation`) sebelum
`Navigate` dari shell. `CosmeticState.prepared_key` = hash
host+CSS+scriptlet+prosedural; isi sama = registrasi
persisten dipertahankan antar-navigasi sehost (muat ulang,
kembali/maju, klik sehost), jangan cabut-pasang ulang.
Mesin/daftar update mengubah isi = re-registrasi ditunggu
lewat `reapply_cosmetic`. Kegagalan registrasi (jalur
tunggu maupun asinkron) dilog "Registrasi scriptlet
document-created gagal" + prepared_key dikosongkan agar
dicoba lagi; jangan buat diam-diam lagi.

Perisai: akar nama cocok kosong = urutan event.
NavigationStarting lama mengantrekan Scriptlets (dari
prepare_cosmetic) sebelum NavStarting; shell mengosongkan
`tab.scriptlet_names` di NavStarting sehingga laporan
cocok terhapus — perisai selalu kosong di YouTube/Shorts
(bukti pemilik 13:23 WIB, 575 diblokir). Jangan balik
urutan: NavStarting dulu, baru prepare_cosmetic.
`apply_cosmetic` (jaminan sesudah NavigationCompleted/
SPA SourceChanged/reapply) kini juga mengantrekan
Scriptlets dengan nama sebenarnya untuk URL itu; log
di-dedupe `tab.scriptlet_log_key` (reset NavStarting);
cocok=0 di youtube.com dilog alasannya lewat
`scriptlet_empty_reason` (mesin/sumber/pembaruan/
whitelist/tidak ada aturan). Cache engine deserialize
sudah memasang ulang resources (`use_resources`) +
fn_names — bukan akar masalah.

Batas jujur: klik tautan pindah host dari dalam halaman —
registrasi host baru untuk dokumen itu tetap asinkron
(tidak ada deferral NavigationStarting; jaminan
ExecuteScript di NavigationCompleted bisa terlambat).
Enforcement akun/IP server-side YouTube bisa tetap kena.
Deteksi kucing-kucingan. Terbit 2026-12-31; teruji:
perisai 14 scriptlet, dinding tetap kena sesi login.
