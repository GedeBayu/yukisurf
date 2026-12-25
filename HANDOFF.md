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
  pengaturan, panel log, shortcut sisi shell, sinkronisasi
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
- `src/adblock.rs` — adblock milestone 2+3: definisi 8 daftar
  filter dan 2 sumber scriptlet + URL sumber resmi, unduhan worker
  thread ke `filters/` + `metadata.json`, validasi unduhan (bukan
  HTML, tidak terpotong: content-length + baris terakhir utuh),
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
  (Ctrl+T/W/L/R, F5, Ctrl+Tab/Shift+Tab, Ctrl+1..9); saat fokus di
  shell ditangani egui. Keduanya harus tetap jalan — tes di dalam
  dan di luar halaman.
- Izin situs (kamera/mikrofon/lokasi/notifikasi/dll.) ditolak
  bawaan di milestone 1 dan dicatat di log; pengaturan per situs
  tertunda eksplisit ke milestone 3.1.
- Unduhan dasar: `DownloadStarting` diarahkan ke folder Downloads
  pengguna (nama unik bila bentrok), dialog bawaan disembunyikan,
  status dicatat di log. Download manager penuh milestone 4.
- Favicon lewat `ICoreWebView2_15::GetFavicon` (PNG) saat
  `FaviconChanged`; sebelum ada favicon, tab menampilkan inisial.

## Adblock (milestone 2+3 selesai; lanjut milestone 3.1)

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
HTML kosong, sisanya 204. Redirect resource ($redirect) belum
belum dilayani sebagai respons pengganti; request-nya tetap
diblokir kosong. Sumber daya scriptlet sekarang tersedia, tetapi
jalur `$redirect` belum dihubungkan ke `WebResourceRequested`.

Cosmetic: CSS spesifik situs disuntik dua jalur — script
`AddScriptToExecuteOnDocumentCreated` dipasang di
NavigationStarting (dijaga cek host di dalam script, script lama
dicabut, MutationObserver memasang ulang style bila SPA
membuangnya) dan `ExecuteScript` di NavigationCompleted/
SourceChanged sebagai jaminan + rute SPA. Selector generik:
class/id halaman dikumpulkan sekali per navigasi (dibatasi
2000+2000) lalu `hidden_class_id_selectors`, kecuali $generichide.
Filter prosedural yang bisa jadi CSS murni ikut dipakai. Situs
dengan ribuan selector spesifik (mis. detik.com ±5 ribu) berarti
script kosmetik besar; pantau di perangkat pemilik.

Filter list **diunduh dari sumbernya saat pertama jalan**, tidak
dibundel di repo maupun rilis (uBlock GPL-3.0, EasyList/EasyPrivacy
GPL-3.0/CC BY-SA 3.0, Fanboy CC BY 3.0, ABPindo GPL-3.0); atribusi
di Pengaturan > Adblock. Daftar: uBlock filters/privacy/badware/
quick-fixes (ublockorigin.github.io/uAssets), EasyList,
EasyPrivacy (easylist.to), Fanboy Annoyance termasuk anti-cookie
(secure.fanboy.co.nz), ABPindo (raw.githubusercontent.com).
Pembaruan manual lewat tombol; auto-update terjadwal tertunda ke
milestone 3.1.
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

Jujur soal batas: iklan first-party (Spotify/YouTube) perang
kucing-tikus, tidak ada jaminan 100%. Konteks milestone 3 adalah
uji pemilik 7/10 lagu YouTube Music kena iklan di milestone 2.1
lawan 2/10 di Brave; targetnya mendekati Brave pada lagu yang sama,
bukan janji bebas iklan. Spotify/YouTube/YouTube Music/GitHub/
Discord web tidak boleh rusak: tidak ada aturan kustom agresif di
luar daftar resmi, exception daftar dihormati. Element picker,
aturan kustom pengguna, auto-update terjadwal, dan izin per situs
tetap tertunda eksplisit ke milestone 3.1; Mode Beku milestone 4.

## Mode Beku (milestone 4) — spesifikasi terkunci

Fitur khas pemilik: prioritas dan pemakaian YukiSurf jatuh ke titik
terendah saat main Valorant (sambil dengar lagu) dan saat kerja
AutoCAD/Revit.

- Pemicu **hybrid**: penuh saat aplikasi pemicu jadi jendela depan;
  tab latar tetap beku saat pengguna di YukiSurf (tab aktif normal).
  Preset: Valorant, AutoCAD (`acad.exe`), Revit (`Revit.exe`);
  daftar pemicu bisa diedit pengguna.
- Tab tanpa audio dibekukan `TrySuspend` (timer/animasi berhenti,
  CPU minimum, memori boleh dipakai ulang OS). Tab bangun satu-satu
  saat diklik, bukan serentak.
- Tab musik tetap hidup dari **web mana pun** (paling sering
  YouTube, YouTube Music, Spotify web): pengecualian lewat deteksi
  audio `IsDocumentPlayingAudio`, bukan kunci domain; masa tenggang
  ~1 menit setelah audio berhenti; tanda manual "jangan bekukan".
  Mini player di toolbar + tombol media keyboard tetap berfungsi.
- Prioritas proses YukiSurf + WebView2 turun ke Below Normal +
  EcoQoS (shell boleh Idle); tab musik tidak Idle agar audio tidak
  patah-patah. Update filter/aplikasi dan unduhan ditunda, animasi
  shell mati.
- Hanya prioritas YukiSurf yang diubah; proses Valorant tidak
  disentuh sama sekali (keputusan keamanan Vanguard pemilik, sama
  seperti FerraTune).

## Build & rilis

Lihat [docs/RELEASING.md](docs/RELEASING.md). Ringkasnya: fmt +
clippy (termasuk target Windows) + tes, cross-compile
`cargo xwin build --release --target x86_64-pc-windows-msvc` dari
Linux, kemas zip + exe lepas, masing-masing `.sha256`, rilis
prerelease per milestone di GitHub, CI Windows sebagai verifikasi.
Sejak milestone 1.1 pengguna update dari dalam aplikasi (dua klik);
unduh manual hanya untuk memasang 1.1 pertama kali.

## Batas verifikasi

Perilaku WebView2 (fokus, shortcut, resize/DPI, airspace panel,
favicon, runtime LTSC, login persisten), self-replace/relaunch
updater, dan adblock WebView2 asli (WebResourceRequested, injeksi
CSS/scriptlet document-created, timing sebelum player YouTube,
SPA) **tidak bisa dites dari Linux** — hanya terkompilasi. Mesin
adblock dan perakitan scriptlet teruji di Linux dengan daftar serta
sumber daya sungguhan; hasil anti-iklan YouTube tetap hanya terbukti
di laptop pemilik. Setiap milestone wajib disertai
checklist tes sekali jalan untuk laptop pemilik, dan jangan klaim
fitur Windows bekerja sebelum pemilik mengonfirmasi di perangkatnya.
