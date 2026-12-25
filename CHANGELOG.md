# Changelog YukiSurf

## v0.1.0-milestone.1.1 — Updater dalam aplikasi

- Bagian Pembaruan di Pengaturan: update cukup dua klik —
  "Periksa pembaruan", lalu "Unduh dan pasang" (hanya aktif bila
  ada versi lebih baru). Versi saat ini hanya tampil di bagian ini.
- Pemeriksaan ke GitHub Releases termasuk prerelease, dengan jalur
  cadangan Atom feed bila API kena rate limit; hasil cek di-cache
  1 menit. Cek otomatis saat aplikasi dibuka (bawaan menyala, bisa
  dimatikan, tersimpan persisten; config lama tetap terbaca).
- Catatan rilis versi baru tampil terbaca (collapsible), progres
  unduhan tampil, unduhan diverifikasi SHA-256 sebelum dipasang,
  lalu aplikasi membuka ulang dirinya; sesi tab dan pengaturan
  tetap utuh. Tidak ada pembaruan diam-diam.
- Log pembaruan live mencatat tiap tahap dan kegagalan beserta
  sebabnya, bisa disalin dan dibersihkan, juga masuk log
  diagnostik utama.

Sekali ini saja unduh manual dari GitHub dan timpa exe lama;
setelah itu semua update dari dalam aplikasi. Adblock menyusul di
milestone 2. Lihat ROADMAP.md.

## v0.1.0-milestone.1 — Fondasi

- Shell egui tema Yukino Glass dengan toolbar ringkas: tab strip,
  tombol kembali/maju/muat ulang, address bar, tab baru, pengaturan.
- Multi-tab WebView2; tab tidak aktif disembunyikan dan tab hasil
  pemulihan sesi dibuat malas saat pertama diaktifkan.
- Pencarian bawaan DuckDuckGo (Google/Bing di pengaturan), parsing
  alamat vs kata pencarian, judul dan favicon tab, jendela baru
  menjadi tab baru.
- Shortcut Ctrl+T/W/L/R, F5, Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+1..9.
- Halaman tab baru dengan tautan cepat, panel pengaturan, dan log
  diagnostik live yang bisa disalin/dibersihkan.
- Cek komponen web saat dibuka; bila belum ada, halaman bantuan
  dengan tombol unduh resmi (tidak instal otomatis).
- Pengaturan dan sesi tersimpan di `%LOCALAPPDATA%\YukiSurf\`,
  ditulis atomik; berkas rusak dicadangkan dan dicatat di log.
- Izin situs ditolak secara bawaan dan dicatat; unduhan dasar masuk
  folder Downloads dan dicatat di log.

Belum ada di milestone ini: adblock (milestone 2), bookmark/history/
download manager dan Mode Beku (milestone 4). Lihat ROADMAP.md.
