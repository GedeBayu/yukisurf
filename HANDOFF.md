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
  masuk milestone 3.
- Unduhan dasar: `DownloadStarting` diarahkan ke folder Downloads
  pengguna (nama unik bila bentrok), dialog bawaan disembunyikan,
  status dicatat di log. Download manager penuh milestone 4.
- Favicon lewat `ICoreWebView2_15::GetFavicon` (PNG) saat
  `FaviconChanged`; sebelum ada favicon, tab menampilkan inisial.

## Adblock (milestone 2–3) — catatan lisensi

Filter list **diunduh dari sumbernya saat pertama jalan dan saat
update**, tidak dibundel di repo maupun rilis: uBlock filters GPL-3.0,
EasyList/EasyPrivacy GPL-3.0 atau CC BY-SA 3.0. Sediakan halaman
atribusi lisensi. Mesinnya `adblock` (adblock-rust dari Brave,
MPL-2.0): network blocking + cosmetic filtering + scriptlet +
sintaks uBlock Origin. Jujur soal batas: iklan first-party
(YouTube dsb.) perang kucing-tikus, tidak ada jaminan 100%.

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
favicon, runtime LTSC, login persisten) dan self-replace/relaunch
updater **tidak bisa dites dari Linux** — hanya terkompilasi. Setiap milestone wajib disertai
checklist tes sekali jalan untuk laptop pemilik, dan jangan klaim
fitur Windows bekerja sebelum pemilik mengonfirmasi di perangkatnya.
