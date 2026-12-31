# Roadmap YukiSurf

Satu milestone = satu modul selesai. Fitur tertunda ditulis eksplisit
dan ditutup sebelum pindah modul berikutnya; jangan melompat.

## Milestone 1 — Fondasi (selesai)

- [x] Shell egui Yukino Glass, toolbar ringkas: tab strip,
      back/forward/reload-stop, address bar, tab baru, pengaturan
- [x] Multi-tab WebView2 (controller child HWND, tab tidak aktif
      disembunyikan, controller session-restore dibuat malas/lazy)
- [x] Navigasi: parsing URL vs pencarian, DuckDuckGo bawaan
      (Google/Bing di pengaturan), judul + favicon tab, jendela baru
      menjadi tab baru, shortcut Ctrl+T/W/L/R, F5, Ctrl+Tab,
      Ctrl+Shift+Tab, Ctrl+1..9
- [x] Halaman tab baru, panel pengaturan, log diagnostik live
      (collapsible, tertutup bawaan, state diingat, salin/bersihkan)
- [x] Cek runtime WebView2 di awal + halaman bantuan unduh resmi
      (penting untuk Windows LTSC); tidak instal otomatis
- [x] Data di `%LOCALAPPDATA%\YukiSurf\`: config/session atomik,
      berkas rusak dicadangkan + dicatat, session restore
- [x] Izin situs ditolak bawaan + dicatat; unduhan dasar ke folder
      Downloads + dicatat di log

## Milestone 1.1 — Updater dalam aplikasi (selesai)

- [x] Bagian Pembaruan di Pengaturan: update cukup dua klik —
      "Periksa pembaruan", lalu "Unduh dan pasang" (hanya aktif
      bila ada versi lebih baru); versi saat ini hanya tampil di
      bagian ini
- [x] Cek GitHub Releases termasuk prerelease: jalur API +
      fallback Atom feed anti rate limit 403, hasil cek di-cache
      1 menit, cek otomatis saat dibuka (bawaan menyala, bisa
      dimatikan, tersimpan persisten)
- [x] Catatan rilis tampil terbaca (collapsible), progres unduhan,
      verifikasi SHA-256 sebelum pasang, self-replace + buka ulang,
      sesi/pengaturan tetap utuh; tidak ada update diam-diam
- [x] Log pembaruan live tiap tahap (memeriksa, ditemukan/tidak,
      unduhan, verifikasi, pemasangan, kegagalan + sebab), bisa
      disalin/dibersihkan, juga masuk log diagnostik utama

## Milestone 2 — Adblock inti (selesai)

- [x] Mesin adblock-rust (Brave): network blocking lewat
      WebResourceRequested (exception @@, $third-party, $domain,
      tipe request, $removeparam; dokumen utama tidak pernah
      diblokir) + cosmetic filtering (selector spesifik situs
      sejak document-created, selector generik dari class/id
      halaman, tahan SPA)
- [x] Filter list diunduh dari sumbernya saat pertama jalan
      (uBlock filters/privacy/badware/quick-fixes, EasyList,
      EasyPrivacy, Fanboy Annoyance termasuk anti-cookie, ABPindo)
      ke folder data filters/ + metadata — TIDAK dibundel di
      repo/rilis karena lisensinya GPL/CC BY-SA/CC BY; atribusi
      lisensi di Pengaturan; status per daftar + tombol perbarui
      manual; cache kompilasi mesin agar start cepat; gagal unduh
      tercatat dan browser tetap jalan
- [x] Perisai + penghitung diblokir per halaman di toolbar, panel
      per situs dengan toggle whitelist persisten, toggle global,
      log request diblokir live (300 baris terakhir, salin/
      bersihkan, collapsible state diingat)

## Milestone 2.1 — Perbaikan copy-paste (selesai)

- [x] Bug copy-paste address bar + tombol "Salin log" tidak
      menyalin: akar masalah feature `clipboard` eframe mati
      (hanya clipboard internal aplikasi). Feature diaktifkan;
      Ctrl+V/C/X/A berfungsi di address bar dan kolom tab baru;
      "Salin log" lewat clipboard native Windows + cadangan,
      sukses/gagal tercatat di log; menu klik-kanan address bar
      (Tempel, Salin, Potong, Pilih semua)

## Milestone 3 — Scriptlet anti-iklan (selesai)

- [x] Aturan `##+js(...)` dari delapan daftar filter diterapkan
      lewat `Engine::use_resources` +
      `url_cosmetic_resources(url).injected_script` adblock-rust;
      scriptlet disuntik sejak dokumen dibuat per navigasi/host,
      script lama dicabut, toggle global dan whitelist per situs
      dihormati, dan SPA tidak disuntik ulang agar proxy tidak
      dobel
- [x] Sumber daya scriptlet diunduh saat pertama jalan ke folder
      data `filters/scriptlets/`, tidak dibundel: modul resmi
      uBlock Origin (GPL-3.0, graf impor dari `scriptlets.js`)
      dan Brave adblock-resources (MPL-2.0). Status/jumlah/
      atribusi tampil sejajar daftar filter di Pengaturan >
      Adblock; tombol perbarui memperbarui daftar + scriptlet;
      gagal unduh tercatat, bisa dicoba lagi, dan network/
      cosmetic tetap jalan dengan salinan lama bila ada
- [x] Izin scriptlet tepercaya hanya untuk empat daftar uBlock
      Origin; daftar lain tidak diberi izin tepercaya. Cache
      kompilasi mesin ikut batal bila sumber daya berubah
- [x] Diagnostik live: log nama/jumlah scriptlet per halaman,
      panel perisai menampilkan status halaman aktif, dan
      Pengaturan menampilkan status sumber daya. Target uji
      YouTube Music adalah mendekati hasil Brave pada lagu yang
      sama, bukan jaminan bebas iklan 100% karena iklan
      first-party tetap kucing-kucingan

## Milestone 3.1 — Adblock lanjut + penguatan maksimal (selesai)

- [x] Element picker (sorot hover, klik, pratinjau, Simpan/Batal,
      Esc) + aturan kustom pengguna tervalidasi (penolakan tampil
      + tercatat), aktif/nonaktif/hapus, berlaku tanpa restart,
      persisten; daftar aturan picker/kustom di Pengaturan
- [x] Auto-update daftar filter dan sumber daya scriptlet
      terjadwal (>24 jam, latar belakang, toggle, status terakhir,
      gagal = salinan lama + log)
- [x] Pengaturan izin situs per situs (panel Izinkan sekali /
      Selalu / Tolak, deferral, timeout 60 detik = tolak,
      keputusan persisten bisa dicabut)
- [x] Log request diblokir: baris berulang digabung hitungan ×N
- [x] $redirect sumber daya jinak uBO (manifest +
      web_accessible_resources diunduh dari sumber resmi)
- [x] Filter prosedural penuh lewat mesin JS terjaga host
      (:has-text/:xpath/:upward/:matches-*/aksi remove/style)
- [x] Daftar tambahan: uBlock Annoyances + Cookie Notices,
      Adblock Warning Removal (menyala bawaan); AdGuard Base +
      Tracking Protection (bawaan mati, agresif); toggle per
      daftar persisten untuk semua daftar
- [x] Lapisan privasi: tracking prevention ketat, pembersihan
      parameter pelacak URL, opsi jangan kirim cookie pihak
      ketiga (bawaan mati); whitelist mengecualikan
- [ ] CNAME uncloaking — DITUNDA eksplisit: membongkar tracker
      yang menyamar sebagai subdomain butuh pemeriksaan DNS per
      request (ongkos latensi + privasi DNS); dinilai lagi setelah
      milestone 4

## Milestone 3.1.1 — Perbaikan validasi unduhan daftar (selesai)

- [x] Bug laptop pemilik di 3.1: Adblock Warning Removal +
      AdGuard Base + AdGuard Tracking Protection gagal diunduh
      ("isi unduhan tidak tampak seperti daftar filter") karena
      berkas resminya tidak diakhiri newline dan validasi lama
      mewajibkan `\n` akhir; 10 daftar lain aktif 226.485 aturan,
      scriptlet 270 sumber daya
- [x] Validasi baru: header daftar + minimal 10 aturan + baris
      terakhir utuh + content-length; HTML/JSON error dan
      unduhan terpotong tetap ditolak; alasan penolakan spesifik
      + ukuran byte di log
- [x] Konfirmasi di laptop pemilik (2026-12-27): 13 daftar
      aktif semua, 919.304 aturan, scriptlet 270 sumber daya,
      1.636 request diblokir dalam sesi

## Milestone 3.1.2 — Layout Pengaturan sidebar (selesai dibangun)

- [x] Bug layout dari screenshot pemilik: kartu Pengaturan
      dikunci lebar 520 sehingga separuh kanan jendela kosong,
      teks kepotong di tepi scroll dan log rapat
- [x] Pemilik memilih Pilihan B dari tiga pilihan layout:
      sidebar kategori tetap (Umum/Adblock/Izin situs/
      Pembaruan/Data) + isi kanan lebar penuh; jendela sempit
      kategori jadi baris tombol di atas
- [x] Daftar filter jadi tabel kolom terkunci (toggle | nama |
      status | jumlah | tanggal); kontrol pembaruan/privasi dan
      aturan kustom berdampingan di kartu lebar; jarak baris log
      diperlega, label wrap eksplisit
- [x] Konfirmasi di laptop pemilik (2026-12-27): 3.1.2
      terpasang, sudah versi terbaru, cek otomatis jalan;
      keluhan ruang kosong vertikal diteruskan ke 3.1.3

## Milestone 3.1.3 — Layout Pengaturan setinggi penuh (selesai dibangun)

- [x] Keluhan pemilik dari screenshot 3.1.2: terlalu banyak
      ruang kosong vertikal, panel menggantung di atas
- [x] Sidebar + isi mengisi seluruh tinggi di bawah toolbar;
      ringkasan adblock di dasar sidebar (tanpa nomor versi)
- [x] Pembaruan/Umum dua kolom dengan log mengembang, Data grid
      2x2, Izin situs panel penuh scroll internal, Adblock
      scroll internal setinggi penuh; sempit/pendek tetap benar
- [x] Konfirmasi di laptop pemilik (2026-12-27): "bagus tapi
      bagian kiri terlalu mepet"; log menunjukkan 3.1.3 sudah
      terbaru, adblock aktif 919.304 aturan/270 scriptlet

## Milestone 3.1.4 — Poles napas layout Pengaturan (selesai dibangun)

- [x] Keluhan pemilik dari screenshot 3.1.3 kategori Umum:
      sisi kiri sempit/mepet, kolom kiri lebih sempit dari
      panel log, shortcut satu kolom longgar
- [x] Padding halaman 16->24, sidebar 196->224, celah kolom
      12->16, padding dalam kartu 16->20 (semua kategori)
- [x] Umum/Pembaruan seimbang 45:55; shortcut grid dua kolom
      kolom tombol terkunci; kalimat keterangan wrap normal
- [x] Tinggi penuh 3.1.3 dipertahankan; sempit/pendek benar
- [x] Konfirmasi layout di laptop pemilik (2026-12-27):
      "okay sudah bagus" (screenshot Umum + Pembaruan);
      layout Pengaturan ditutup

## Milestone 4 — Mode Beku + tab tidur + mini player (selesai dibangun)

Disetujui pemilik 2026-12-27 termasuk mini player sekalian di
milestone ini (bukan 4.1). Fitur harian geser ke milestone 5.

- [x] **Mode Beku hybrid** tiga keadaan: Normal / Beku Ringan
      (pemicu berjalan, pengguna di YukiSurf: tab latar beku,
      tab aktif normal) / Beku Penuh (pemicu jendela depan:
      semua tab tanpa audio beku). Pemicu preset Valorant hanya
      proses game `VALORANT-Win64-Shipping.exe` (bukan launcher
      Riot), AutoCAD `acad.exe`, Revit `Revit.exe`; daftar bisa
      diedit pengguna (validasi, persisten). Deteksi jendela
      depan + proses berjalan read-only, polling 1 detik.
- [x] Tab tanpa audio dibekukan `TrySuspend` + target memori
      rendah; ikon salju di tab beku; bangun satu-satu saat
      diklik/alt-tab/navigasi/audio, bukan serentak.
- [x] Musik web mana pun dikecualikan: deteksi audio sungguhan
      `IsDocumentPlayingAudio` (event + polling), masa tenggang
      60 detik bisa diatur, tanda manual "jangan bekukan" per
      tab (klik kanan tab / kategori Mode Beku, persisten di
      sesi). Tab audio/ditandai tidak pernah dibekukan.
- [x] Prioritas Beku Penuh: shell Idle + EcoQoS, pohon proses
      WebView2 milik sendiri Below Normal + EcoQoS; pulih
      Normal saat bangun. Hanya proses YukiSurf sendiri;
      proses Valorant/pemicu tidak disentuh (Vanguard).
- [x] Pekerjaan latar ditunda saat Beku Penuh (pembaruan
      otomatis daftar filter + cek pembaruan aplikasi);
      unduhan yang sudah berjalan dibiarkan selesai.
- [x] Tombol manual toolbar (Otomatis/Paksa Beku/Paksa
      Bangun) + status keadaan; kategori Mode Beku di sidebar
      Pengaturan (toggle, pemicu, tenggang, tab tidur, status
      live, log live salin/bersihkan).
- [x] **Tab tidur umum**: tab latar tak disentuh 15 menit
      (bisa 5/15/30/mati) dibekukan kecuali audio/ditandai/
      aktif; bangun saat diklik.
- [x] **Mini player** di tab strip saat ada tab musik: judul
      lagu/tab, prev/play-pause/next, klik judul melompat ke
      tab musik. Kontrol lewat elemen media/tombol halaman
      yang dikenal; tombol yang tidak terdeteksi nonaktif
      dengan keterangan jujur. Tombol media keyboard
      (play/pause/next/prev) mengendalikan tab musik hanya
      selama Mode Beku aktif (RegisterHotKey, dilepas saat
      bangun; kegagalan dicatat di log).
- [ ] Konfirmasi terukur di laptop pemilik: Task Manager
      CPU/RAM sebelum-sesudah Valorant di depan, lagu tidak
      putus, alt-tab, klik tab beku, mini player + tombol
      media, AutoCAD/Revit, tab tidur.
- [ ] Ukur ulang 10 lagu yang sama (YouTube Music/YouTube/
      Spotify lawan Brave 2/10) — masih pending dari 3.1,
      penutup modul adblock.

## Milestone 4.1 — Toolbar sembunyi otomatis (selesai dibangun)

Diminta pemilik 2026-12-27: tampilan lebih bersih saat di
website, pilihan "toolbar atas sembunyi otomatis, hover
muncul". Milestone 4 sudah terbit sebelum ini.

- [x] Toggle persisten Pengaturan > Umum + tombol cepat
      Auto-sembunyi di toolbar; bawaan menyala termasuk
      config lama tanpa field `toolbar_auto_hide` (permintaan
      pemilik), pilihan mati dihormati.
- [x] Tab website aktif: tab strip + nav/address bar + mini
      player + Log/Pengaturan/Mode Beku sembunyi, website
      memakai seluruh jendela di bawah title bar. Muncul/
      hilang instan (tanpa animasi geser: panel egui vs HWND
      anak WebView2, animasi = resize bounds tiap frame =
      halaman reflow/berkedip).
- [x] Muncul lagi: hover zona tepi atas 6px dengan jeda
      120ms (posisi kursor dibaca Windows read-only karena
      mouse di atas WebView2 tidak sampai ke egui; gerbang
      jendela depan proses sendiri), Ctrl+L, Ctrl+T, pindah
      tab (Ctrl+Tab/Ctrl+1..9), panel Pengaturan/Log/
      perisai/izin/picker terbuka, address bar diedit, menu
      konteks terbuka. Sembunyi lagi 1,2 detik setelah mouse
      pergi + tenggang shortcut habis; hysteresis anti-kedip.
- [x] Ctrl+Shift+H kunci tampil/otomatis (sesi ini saja,
      bekerja dari halaman saat toolbar sembunyi lewat
      AcceleratorKeyPressed); tampil di daftar shortcut Umum.
- [x] Halaman tab baru + Pengaturan toolbar selalu tampil.
      Tab beku Mode Beku tidak dibangunkan perubahan bounds
      toolbar; mini player berfungsi saat toolbar muncul,
      tombol media tetap jalan saat toolbar sembunyi.
- [x] Konfirmasi di laptop pemilik (2026-12-27): toolbar
      hilang sendiri "bisa dan jalan sempurna", hover tepi
      atas muncul, Ctrl+L/Ctrl+Shift+H bisa, tab baru dan
      Pengaturan selalu tampil.

## Milestone 4.1.1 — Redam kedip deteksi audio (selesai dibangun)

Dari log perangkat pemilik 2026-12-27: deteksi audio tab
YouTube berosilasi (pasangan berhenti/terdeteksi belasan
kali, kadang detik yang sama) karena event + polling
IsDocumentPlayingAudio menulis state tanpa debounce. Di log
yang sama Mode Beku terbukti: Ringan/Penuh, tab latar beku
TrySuspend, tombol media 3 terdaftar, prioritas shell
Idle+EcoQoS + WebView2 8/8 Below Normal+EcoQoS dan pulih
Normal, pekerjaan latar ditunda.

- [x] Debounce asimetris per tab (`freeze::AudioDebounce`):
      mulai diakui segera, berhenti setelah "tidak audio"
      stabil 3 detik; event + polling satu pintu; polling
      mengumpan semua bacaan untuk konfirmasi/pembatalan.
- [x] Masa tenggang dari awal senyap tak terputus, tidak
      di-reset kedip; tab audio tidak pernah beku selama
      audio + tenggang, berhenti nyata lewat tenggang
      tetap boleh beku.
- [x] Log hanya transisi stabil (kedip diringkas hitungan);
      ikon tab + mini player mengikuti state stabil.
- [ ] Konfirmasi di laptop pemilik: video YouTube beberapa
      menit log audio tidak spam; pause >60 detik saat
      Valorant jalan tab boleh beku; play lagi dikecualikan.
      Ukuran CPU/RAM Mode Beku, mini player, launcher Riot,
      dan ukur ulang 10 lagu masih pending.

## Milestone 5 — Kebutuhan harian + profil privat (selesai dibangun)

Profil privat masuk sekalian atas permintaan pemilik
(rencana 5.1 dibatalkan). 4.1.1 terpasang di laptop pemilik;
log audio tanpa spam, CPU/RAM Mode Beku, mini player, ukur
ulang 10 lagu masih pending.

- [x] Bookmark Ctrl+D/bintang, panel + cari + edit/hapus,
      atomik `bookmarks.json`, URL tidak dobel
- [x] History Ctrl+H, batas 5000, dedupe 30 detik, saran
      alamat bookmark>history, toggle jangan simpan history
- [x] Download manager Ctrl+J: progres/kecepatan/perkiraan,
      jeda/lanjut/batal DownloadOperation, riwayat persisten
      maks 200, nama bentrok aman
- [x] Find Ctrl+F API Find native ICoreWebView2_28, cadangan
      JS window.find (iframe di luar hitungan)
- [x] Zoom Ctrl+Plus/Minus/0 langkah standar, per host
      persisten, indikator toolbar
- [x] Profil privat Ctrl+Shift+N InPrivate WebView2 terpisah:
      tanpa history/sesi/zoom persisten/izin persisten/
      alamat unduhan persisten, log tersamar; bookmark
      eksplisit + berkas unduhan tetap tersimpan (jujur)
- [ ] Konfirmasi laptop pemilik: isolasi login privat vs
      biasa + bersih setelah tab privat terakhir ditutup,
      jeda/lanjut unduhan, find, zoom per host, saran alamat

### Milestone 5.1 — Layout panel (selesai dibangun)

Screenshot pemilik milestone 5: panel harian kartu raksasa
isi menggantung tengah, cari menyusut, teks terpotong;
paragraf Tab privat justified bercelah.

- [x] Drawer kanan 520 (maks 92% sempit) tinggi penuh,
      header atas, cari lebar penuh, daftar dua baris
      scroll internal, kosong wrap tidak terpotong
- [x] Tab privat baris pendek rata tengah; perisai/izin/
      picker/saran/find/toolbar sempit pola sama diperbaiki
- [x] 5.1.1: judul item daftar rata kiri konsisten
      (judul pendek tidak lagi rata tengah); lebar tab
      seragam, tutup selalu posisi sama
- [x] 5.1.2: judul tab/list rata kiri sejati (add_sized
      centered, halign tidak cukup — pakai left_label);
      ruang kanan strip terukur; lantai tab 92, overflow
      scroll roda mouse + tab aktif digeser masuk + tombol
      + selalu terlihat + menu daftar semua tab
- [ ] Konfirmasi laptop pemilik: tiga panel + tab privat
      fullscreen dan jendela sempit vs screenshot lama

### Milestone 5.2 — Unduhan gaya IDM (selesai dibangun)

Pemilik memilih dialog IDM penuh (opsi A) dari foto
konfigurasi IDM-nya: unduhan langsung terunduh tanpa
pemberitahuan dan folder belum dipisah per jenis berkas.

- [x] Dialog sebelum unduh dari DownloadStarting +
      deferral WebView2: nama edit, ukuran jujur,
      kategori dropdown, folder + SHBrowseForFolderW,
      Unduh sekarang/Nanti/Batal, antre FIFO, timeout
      5 menit sejak tampil lalu batal + log
- [x] "Nanti" = operasi dimulai lalu Pause segera,
      label jujur "antre (dijeda)", Mulai/Batal di panel;
      Pause dicoba lagi tiap progres, peringatan log
      sekali bila byte tetap masuk
- [x] Folder kategori persis IDM pemilik: Compressed
      (zip rar r0* r1* arj gz sit sitx sea ace bz2 7z),
      Documents, Music, Programs, Video di subfolder
      senama; General langsung Downloads; .tar.gz ->
      Compressed; folder gagal dibuat = fallback
      Downloads + log + notifikasi
- [x] Pengaturan > Unduhan: toggle tanya (bawaan
      menyala) + pisah folder (bawaan menyala), edit
      nama/ekstensi/subfolder, tambah/hapus kustom,
      reset bawaan IDM, validasi dobel/traversal,
      persisten, config lama terbaca
- [x] Notifikasi pojok bawah mulai (progres ringkas) +
      selesai/gagal (Buka berkas/folder), hilang
      otomatis, antre maks tampil 3, toolbar tersembunyi
      tidak dipaksa tampil (panel bawah mengecilkan
      bounds WebView2 sebentar, anti-airspace)
- [x] Panel/riwayat menyimpan kategori + folder; nama
      bentrok unik; privat: folder sama, nama/alamat
      tidak masuk log/riwayat persisten
- [ ] Konfirmasi laptop pemilik: unduh zip/pdf/mp3/exe/
      mp4/lainnya cek folder, ganti kategori/folder di
      dialog, Nanti lalu Mulai, Batal, toggle mati,
      notifikasi selesai, unduhan privat

### Milestone 5.2.1 — Layout dialog + notifikasi (selesai dibangun)

- [x] Kartu dialog kompak maks 620 di tengah area
      konten, isian mengisi lebar kartu (geometri murni
      dites 1920/1280/800/480); kartu 5.2 melebar ±975
      kiri atas dengan kanan kosong
- [x] Kartu notifikasi maks 400, strip dipesan 92/1
      kartu (dari 106), satu kartu per unduhan (selesai
      menggantikan mulai), maks tampil 2; strip tetap
      selebar jendela karena HWND persegi panjang
- [x] Konfirmasi laptop pemilik: dialog di tengah,
      notifikasi tidak lagi strip lebar tinggi
      (disetujui 2026-12-29, "okay bisa di lanjut")

### Milestone 6 — Installer + browser default (selesai dibangun)

Disetujui pemilik 2026-12-29, pola installer YukiType
yang sudah terbukti di laptop pemilik.

- [x] Installer Inno Setup per-pengguna
      `%LOCALAPPDATA%\Programs\YukiSurf` tanpa admin,
      shortcut Start Menu, Desktop opsional tidak
      tercentang, jalankan setelah instal opsional,
      uninstaller tanya hapus data `%LOCALAPPDATA%\YukiSurf`
      bawaan simpan, SmartScreen jujur (belum
      ditandatangani), AppMutex meminta YukiSurf yang
      berjalan menutup sebelum berkas diganti
- [x] Satu instance: mutex bernama + named pipe;
      peluncuran kedua dengan URL/berkas .html membuka
      tab baru di jendela berjalan + fokus, tanpa target
      fokus saja; argumen CLI URL + .html/.htm lokal;
      updater `--after-update` menunggu mutex bebas
      (tidak deadlock, tidak menyerah jadi instance kedua)
- [x] Registrasi browser default HKCU ditulis installer
      dan aplikasi (sumber kebenaran
      `src/default_browser.rs::registry_entries`, installer
      menulis daftar yang sama): StartMenuInternet +
      Capabilities (http/https, .htm/.html), ProgId
      YukiSurfHTML, RegisteredApplications,
      OpenWithProgids; path disegarkan saat start bila
      sudah terdaftar di folder yang sama
- [x] Pengaturan > Umum: status default jujur dari
      UserChoice + tombol "Jadikan browser default"
      (daftar ulang + buka Pengaturan Aplikasi default
      Windows; pilihan akhir tetap pengguna, aturan
      Windows 11) + "Periksa lagi", semua tercatat di log
- [x] CI mengompilasi installer tiap push; push tag
      mengunggah Setup + SHA-256 dan YukiSurf.ps1 +
      SHA-256 ke rilis tag (8 aset total bersama
      exe/zip + SHA-256 manual)
- [x] Konfirmasi laptop pemilik (sekali jalan, lolos
      2026-12-30): Setup 6.1 terpasang, data lama utuh,
      browser default + link aplikasi lain satu jendela,
      uninstall No simpan data + pasang lagi data kembali.
      Rincian checklist asal:
      1. Pasang Setup: tanpa admin, masuk
         `%LOCALAPPDATA%\Programs\YukiSurf`, shortcut
         Start Menu ada, Desktop hanya bila dicentang,
         data/pengaturan lama utuh
      2. Pengaturan > Umum > Jadikan browser default:
         Pengaturan Windows terbuka, pilih YukiSurf,
         "Periksa lagi" menunjukkan default
      3. Klik link di Discord/aplikasi lain: tab baru di
         jendela YukiSurf yang berjalan (tidak jendela
         baru), jendela ke depan; ulangi saat diminimalkan
      4. Buka berkas .html dari Explorer: tab baru
      5. Klik shortcut YukiSurf lagi: fokus jendela lama
      6. Update dua klik dari versi terpasang: tetap
         jalan, sesi/pengaturan utuh (serah-terima mutex)
      7. Uninstall: tanya hapus data, pilih No = data
         utuh dan registrasi default bersih; pasang lagi
         data kembali; (opsional) uninstall pilih Yes =
         data terhapus
- [x] Kunci v0.1.0 rilis penuh setelah tes di atas lolos
      (terkunci + terbit 2026-12-30)

### Milestone 6.1 — Pemblokir popup/popunder (selesai; popup terkonfirmasi)

Screenshot pemilik 2026-12-29: YouTube terpental ke
tab about:blank, terkadang langsung Shopee (popunder
afiliasi).

- [x] NewWindowRequested: blokir skema bukan web
      (about/data/javascript/blob/vbscript/kosong) walau
      hasil klik, blokir tanpa IsUserInitiated, blokir
      aturan $popup/$all (pengecualian dihormati)
- [x] Penjaga tab asal-popup 60 detik: pindah sendiri
      ke domain ketiga ditutup; balik ke pembuka dan
      gerbang masuk dikenal boleh; klik pengguna /
      navigasi sendiri mematikan penjaga
- [x] Toggle Pengaturan > Adblock bawaan menyala,
      whitelist bebas, hitungan perisai + log
      ter-dedupe beralasan, privat tersamar
- [x] Konfirmasi laptop pemilik 2026-12-30: popup tidak
      terpental lagi (bagian tes gerbang v0.1.0)
- [ ] Belum terkonfirmasi terpisah: log diblokir
      menunjukkan baris popup xN; tautan target=_blank dan
      login OAuth tetap jalan; buka Shopee sendiri tetap
      jalan

### YukiSurf.ps1 offline — launcher 1.1.1 (bahan agen lain)

Satu berkas PowerShell offline, exe tertanam base64, untuk pasang
pertama/repair/laptop baru; sesudah itu update hanya dari dalam
YukiSurf (updater dua klik), script lama tidak menurunkan versi.

- [x] Template sumber `tools/yukisurf_ps1_template.ps1`
      (launcher 1.1.0 dari agen lain diaudit Shota; lubang
      downgrade `-Upgrade` saat penanda sama/tidak dikenal
      diperbaiki di 1.1.1) + generator
      `tools/make_offline_ps1.py`; jangan edit .ps1 hasil
      generate/payload manual. Regenerate:
      `python3 tools/make_offline_ps1.py <versi> <zip-berisi-tepat-YukiSurf.exe> <YukiSurf.exe> dist/YukiSurf.ps1`
- [x] Perilaku bawaan pasang sekali lalu jalankan yang ada;
      mode `-VerifyOnly`/`-SelfTest`/`-Info`/`-InstallOnly`/
      `-Repair`/`-Upgrade`/`-RestoreBackup`/shortcut/
      `-Uninstall` (data dipertahankan kecuali `-RemoveData`
      + konfirmasi), cadangan + rollback, kode keluar jelas
- [x] CI membuat YukiSurf.ps1 dari exe build CI, uji
      `-VerifyOnly` + `-SelfTest` di Windows, upload artifact,
      dan pada tag upload ps1 + SHA-256 bersama Setup
      (total 8 aset)
- [x] Screenshot pemilik 2026-12-30: 6.1 terpasang, sudah
      versi terbaru, log pembaruan bersih
- [ ] Jalan PowerShell 1.1.1 di perangkat pemilik:
      `-VerifyOnly`, `-SelfTest`, jalan biasa tanpa menimpa
      exe terpasang

### v0.1.0 — Rilis penuh (terbit 2026-12-30)

- [x] Tes gerbang satu jalan 6 langkah lolos di laptop
      pemilik: Setup, data utuh, browser default + link
      aplikasi lain satu jendela, popup tidak terpental,
      uninstall No + pasang lagi data kembali
- [x] Versi dikunci 0.1.0 (updater/Cargo/installer/CI
      fallback), isi sama 6.1 tanpa perubahan fitur,
      urutan versi 0.1.0 > milestone.6.1 teruji
- [x] Publish GitHub rilis penuh v0.1.0 (bukan prerelease,
      Latest), 8 aset: Setup, zip, exe, YukiSurf.ps1,
      masing-masing .sha256; Setup + ps1 diunggah CI tag
- [ ] Konfirmasi pemilik update dua klik 6.1 -> 0.1.0

- [ ] Dinding anti-adblock YouTube sesi login setelah
      v0.1.3 (v0.1.2: perisai 14 scriptlet, tetap kena;
      privat tanpa login jalan; penandaan akun/server
      masih mungkin; kucing-kucingan)

### v0.1.3 — scriptletGlobals (disiapkan 2026-12-31; belum terbit)

Akar: `scriptletGlobals` tidak didefinisikan penyuntik;
pemanggil pertama safeSelf() ReferenceError, json-prune
utama YouTube + prevent-xhr mati diam-diam.

- [x] Tombol Hapus data situs ini di panel perisai:
      konfirmasi dua langkah, cookie host+induk +
      storage lokal, log hasil, muat ulang otomatis,
      nonaktif di privat, logika domain teruji
- [x] `var scriptletGlobals={};` di wrapper sebelum
      scriptlet, teruji unit urutannya
- [x] Versi 0.1.3 semua permukaan + urutan 0.1.3 > 0.1.2
- [ ] Publish rilis penuh v0.1.3, 8 aset (Setup + ps1 CI)
- [ ] Uji perangkat sesi login: dinding hilang/masih
      kena dicatat jujur ($replace tidak didukung
      adblock-rust; enforcement akun bisa tetap kena)

### v0.1.2 — Timing injeksi scriptlet (terbit 2026-12-31)

Di v0.1.1 auto-scroll Shorts terverifikasi pemilik jalan
lancar (2026-12-31), dinding YouTube masih kena: registrasi
scriptlet document-created di NavigationStarting berlomba
dengan pembuatan dokumen tujuan.

- [x] Pre-registrasi ditunggu selesai sebelum navigasi
      shell (`prepare_cosmetic(wait=true)` sebelum Navigate)
- [x] Registrasi persisten per isi (hash
      host+CSS+scriptlet+prosedural) antar-navigasi sehost;
      re-registrasi ditunggu saat mesin/daftar update
- [x] Kegagalan registrasi dilog diagnostik, kunci prepared
      dikosongkan untuk coba lagi
- [x] Perisai menampilkan nama scriptlet cocok sebenarnya:
      urutan event NavStarting sebelum Scriptlets (akar
      kosong terbukti), laporan ulang sesudah navigasi
      selesai/SPA, log cocok=0 YouTube beralasan + dedupe
- [x] Versi 0.1.2 semua permukaan + urutan 0.1.2 > 0.1.1
      teruji
- [x] Publish rilis penuh v0.1.2, 8 aset (Setup + ps1 CI)
- [x] Uji perangkat 2026-12-31: perisai 14 scriptlet
      diterapkan, dinding tetap kena sesi login; cookie
      pihak ketiga mati tidak membantu; privat tanpa
      login jalan — lanjut v0.1.3

### v0.1.1 — Auto-scroll Shorts + anti-adblock YouTube (terbit 2026-12-31)

Diminta pemilik 2026-12-31 ("langsung bangun saja") + dinding
"Pemblokir iklan" YouTube di hari yang sama dengan perisai
"scriptlet tidak ada yang cocok" padahal 13 daftar + 273 sumber
daya aktif segar.

- [x] Auto-scroll Shorts on/off persisten bawaan mati:
      tombol Shorts toolbar (sembunyi < 900px) + Pengaturan >
      Umum, berlaku langsung; hanya youtube/www/m
      /shorts/<id> tab aktif tidak beku; sekali per video
      (ended/dekat akhir/loop), tidak saat jeda/mengetik/latar;
      JS idempotent, logika murni teruji, advance rutin tidak
      dilog, URL privat tidak masuk log
- [x] Diagnosis anti-adblock: reproduksi resmi 2026-12-31
      memberi 14 scriptlet cocok www.youtube.com/watch;
      celah nyata = timing injeksi/tab basi, validasi sumber
      uBO longgar, unduhan tanpa coba-ulang
- [x] Jaminan injeksi scriptlet + penanda per host, terapkan
      ulang ke tab terbuka setelah mesin siap/diupdate,
      validasi scriptlet kunci, unduhan coba 3 kali, perisai/
      log menyebut sumber mati/gagal/basi
- [x] Versi 0.1.1 semua permukaan + urutan versi teruji
- [x] Publish rilis penuh v0.1.1, 8 aset (Setup + ps1 CI tag)
- [x] Uji perangkat auto-scroll Shorts: pemilik
      2026-12-31 jalan lancar, belum ada kendala
- [ ] Uji perangkat dinding YouTube: di v0.1.1 masih kena
      menurut pemilik; lanjut di v0.1.2 di atas

## Tertunda / belum dijadwalkan

Sengaja ditunda (keputusan eksplisit):

- CNAME uncloaking — ditunda sejak 3.1 (ongkos
  latensi/privasi DNS); satu-satunya fitur yang sengaja
  belum dibangun

Terbangun tetapi belum terbukti di perangkat pemilik
(jangan diklaim lolos):

- Isolasi tab privat (login privat vs biasa, bersih
  setelah tab privat terakhir ditutup)
- Mode Beku terukur: CPU/RAM sebelum-sesudah, mini
  player + tombol media, pemicu AutoCAD/Revit, log audio
  tanpa spam pasangan berhenti/terdeteksi
- Ukur ulang 10 lagu yang sama (YouTube/YouTube Music/
  Spotify lawan baseline milestone 3 dan Brave 2/10)
- Kategori unduhan lain (pdf/mp3/exe/mp4/lainnya),
  antrean Nanti, dan Batal pada dialog unduhan
- Jalan PowerShell launcher 1.1.1 di perangkat
  (-VerifyOnly/-SelfTest/jalan biasa tanpa menimpa)

- Workspace/profil berganda, split view, reader mode, penerjemah
  halaman, screenshot, command palette
- Sinkronisasi antar perangkat, pengelola kata sandi
- Ekstensi browser (API ekstensi WebView2 terbatas; fitur bawaan
  diprioritaskan)
- Tanda tangan kode (code signing)
