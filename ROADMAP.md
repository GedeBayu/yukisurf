# Roadmap YukiSurf

Satu milestone = satu modul selesai. Fitur tertunda ditulis eksplisit
dan ditutup sebelum pindah modul berikutnya; jangan melompat.

## Milestone 1 — Fondasi (sekarang)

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

## Milestone 2 — Adblock inti + updater

- [ ] Mesin adblock-rust (Brave): network blocking lewat
      WebResourceRequested + cosmetic filtering
- [ ] Filter list diunduh dari sumbernya saat pertama jalan
      (uBlock Origin, EasyList, EasyPrivacy, anti-cookie, daftar
      Indonesia) — TIDAK dibundel di repo/rilis karena lisensinya
      GPL/CC BY-SA; halaman atribusi lisensi di pengaturan
- [ ] Penghitung iklan diblokir, toggle per situs, log request
      yang diblokir (live)
- [ ] Updater dalam aplikasi dari GitHub Releases (dengan fallback
      feed/cache agar tahan rate limit API) + log salin/bersihkan

## Milestone 3 — Adblock lanjut

- [ ] Scriptlet injection sejak dokumen dimuat (anti-anti-adblock)
- [ ] Element picker + aturan kustom
- [ ] Auto-update filter list terjadwal + whitelist per situs
- [ ] Pengaturan izin situs per situs (ganti tolak-bawaan milestone 1)

## Milestone 4 — Kebutuhan harian + tab tidur + Mode Beku

- [ ] Bookmark, history, download manager, find in page, zoom
- [ ] Profil privat terpisah
- [ ] Tab tidur otomatis (TrySuspend) hemat RAM
- [ ] **Mode Beku hybrid**: pemicu preset Valorant, AutoCAD
      (`acad.exe`), Revit (`Revit.exe`), daftar bisa diedit.
      Penuh saat aplikasi pemicu jadi jendela depan (tab tanpa audio
      dibekukan, prioritas Below Normal + EcoQoS, pekerjaan latar
      ditunda); tab latar tetap beku saat pengguna di YukiSurf.
      Musik dari web mana pun dikecualikan lewat deteksi audio
      (IsDocumentPlayingAudio) + masa tenggang ~1 menit + tanda
      manual "jangan bekukan"; mini player + tombol media keyboard.
      Hanya prioritas YukiSurf yang diturunkan, proses game tidak
      disentuh.

## Tertunda / belum dijadwalkan

- Workspace/profil berganda, split view, reader mode, penerjemah
  halaman, screenshot, command palette
- Sinkronisasi antar perangkat, pengelola kata sandi
- Ekstensi browser (API ekstensi WebView2 terbatas; fitur bawaan
  diprioritaskan)
- Installer (Inno Setup) setelah MVP lengkap; sebelum itu zip
  portable per milestone
- Tanda tangan kode (code signing)
