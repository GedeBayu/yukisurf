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
