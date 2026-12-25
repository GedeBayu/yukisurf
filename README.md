# YukiSurf ❄

Browser ringan untuk Windows dengan adblock yang sangat kuat dan
**Mode Beku**: prioritas dan pemakaian sumber dayanya jatuh ke titik
terendah saat kamu main Valorant atau kerja dengan AutoCAD/Revit,
sementara musik dari web mana pun tetap jalan.

Shell-nya Rust murni (egui, tema Yukino Glass), halaman web dirender
mesin WebView2 bawaan Windows supaya kompatibilitas situs setara
Edge/Chrome dan update keamanan mesinnya diurus Microsoft.

## Status

Milestone 3 — fondasi (shell, multi-tab, navigasi, session restore,
pengaturan tersimpan, log diagnostik live, cek komponen web,
copy-paste address bar + menu klik-kanan), updater dua klik di
Pengaturan > Pembaruan, dan adblock dengan network blocking,
cosmetic filtering, serta scriptlet anti-iklan/anti-anti-adblock
sejak dokumen dibuat. Delapan daftar filter dan sumber daya
scriptlet uBlock Origin/Brave diunduh dari sumber resminya saat
pertama jalan (tidak dibundel karena lisensinya), lengkap status,
atribusi, perisai + penghitung diblokir, toggle per situs, dan log
diagnostik. Scriptlet membantu iklan first-party seperti
YouTube/YouTube Music, tetapi tetap kucing-kucingan dan tanpa
jaminan 100%. Element picker, aturan kustom, auto-update terjadwal,
dan izin per situs tertunda eksplisit ke milestone 3.1; Mode Beku
tetap milestone 4. Lihat [ROADMAP.md](ROADMAP.md).

## Menjalankan

Unduh zip dari GitHub Releases, ekstrak, jalankan `YukiSurf.exe`.
Versi berikutnya cukup lewat Pengaturan > Pembaruan di dalam
aplikasi.
Butuh komponen WebView2 resmi Microsoft; di Windows 11 umumnya sudah
terpasang, di sebagian edisi LTSC mungkin belum — YukiSurf akan
menampilkan halaman bantuan dengan tombol unduh resminya dan tidak
menginstal apa pun otomatis. Binary belum ditandatangani kode, jadi
Windows SmartScreen mungkin memberi peringatan.

Data pengguna (pengaturan, sesi tab, profil, log, daftar filter,
dan sumber daya scriptlet)
tersimpan di `%LOCALAPPDATA%\YukiSurf\`.

## Membangun dari sumber

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

Cross-compile dari Linux memakai `cargo-xwin`
(lihat [docs/RELEASING.md](docs/RELEASING.md)).

## Lisensi

Unlicense — bebas dipakai, diubah, dan disebarluaskan tanpa syarat.
Komponen pihak ketiga tetap tunduk pada lisensi masing-masing:
mesin WebView2 (Microsoft), adblock-rust (MPL-2.0), daftar filter,
dan sumber daya scriptlet yang diunduh dari sumbernya saat pertama
jalan (uBlock Origin GPL-3.0, Brave adblock-resources MPL-2.0,
daftar lain GPL-3.0/CC BY-SA/CC BY; atribusi lengkap di
Pengaturan > Adblock).
