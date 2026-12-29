# Kontribusi YukiSurf

Terima kasih sudah mau ikut membangun. YukiSurf berlisensi Unlicense:
bebas fork, ubah, dan kirim pull request tanpa izin khusus.

## Sebelum mulai

- Baca [HANDOFF.md](HANDOFF.md) (keputusan terkunci + arsitektur) dan
  [ROADMAP.md](ROADMAP.md) (urutan milestone + daftar tertunda).
  Satu milestone = satu modul selesai; jangan melompat ke modul
  berikutnya sebelum fitur tertunda modul berjalan ditutup.
- Tema UI Yukino Glass (`docs/DESIGN.md`): tanpa aksen hijau, tanpa
  nomor versi/teknologi di UI utama, layout ringkas tanpa ruang
  terbuang, log/daftar panjang collapsible tertutup bawaan.
- Pengaturan dan sesi pengguna tidak boleh ter-reset diam-diam.
  Field config baru wajib punya nilai bawaan serde.
- Log diagnostik harus live dan mencatat kegagalan nyata; tidak ada
  penolakan/error yang ditelan diam-diam.
- Filter list adblock tidak dibundel di repo (lisensi GPL/CC BY-SA);
  aplikasi mengunduhnya dari sumbernya. Jangan commit daftar filter,
  data pengguna, atau berkas log.
- `YukiSurf.ps1` offline (exe tertanam) adalah bahan bersama agen:
  sumber launcher 1.1.1 di `tools/yukisurf_ps1_template.ps1`,
  generator `tools/make_offline_ps1.py`. Jangan edit `.ps1` hasil
  generate atau payload base64-nya manual; ubah template, regenerate
  (`python3 tools/make_offline_ps1.py <versi> <zip-berisi-tepat-YukiSurf.exe> <YukiSurf.exe> dist/YukiSurf.ps1`),
  dan jaga perilaku bawaan: pasang sekali lalu jalankan exe terpasang,
  update sesudahnya hanya dari dalam YukiSurf, script lama tidak
  menurunkan versi hasil updater. CI membuat + menguji
  `-VerifyOnly`/`-SelfTest` dan mengunggah ps1 pada tag (8 aset).

Versi saat ini **v0.1.0 rilis penuh terkunci 2026-12-30**
(isi sama milestone 6.1; publish menyusul). CNAME uncloaking
sengaja ditunda dan beberapa hal terbangun belum terbukti di
perangkat pemilik (isolasi privat, Mode Beku terukur/mini
player/pemicu AutoCAD-Revit, ukur ulang 10 lagu, kategori
unduhan lain/Nanti/Batal) — jangan klaim lolos tanpa bukti
perangkat; daftar jujurnya di ROADMAP.

## Pemeriksaan wajib sebelum PR

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Kode khusus Windows juga harus lolos clippy target Windows:

```sh
cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings
```

Perilaku WebView2 tidak bisa diverifikasi dari Linux; sebutkan di PR
apa yang sudah dites di Windows asli dan apa yang belum.
