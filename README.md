# YukiSurf ❄

Browser ringan untuk Windows dengan adblock yang sangat kuat dan
**Mode Beku**: prioritas dan pemakaian sumber dayanya jatuh ke titik
terendah saat kamu main Valorant atau kerja dengan AutoCAD/Revit,
sementara musik dari web mana pun tetap jalan.

Shell-nya Rust murni (egui, tema Yukino Glass), halaman web dirender
mesin WebView2 bawaan Windows supaya kompatibilitas situs setara
Edge/Chrome dan update keamanan mesinnya diurus Microsoft.

## Status

Milestone 2.1 — fondasi (shell, multi-tab, navigasi, session restore,
pengaturan tersimpan, log diagnostik live, cek komponen web,
copy-paste address bar + menu klik-kanan),
updater dua klik di Pengaturan > Pembaruan, dan adblock inti:
mesin adblock-rust (Brave) dengan network blocking + cosmetic
filtering, delapan daftar filter yang diunduh dari sumber resminya
saat pertama jalan (uBlock, EasyList, EasyPrivacy, Fanboy
Annoyance/anti-cookie, ABPindo), perisai + penghitung diblokir di
toolbar, toggle per situs, dan log request diblokir. Iklan
first-party (Spotify/YouTube) tetap kucing-kucingan, tanpa jaminan
100%. Mode Beku menyusul di milestone 4; lihat
[ROADMAP.md](ROADMAP.md) untuk urutan dan daftar tertundanya.

## Menjalankan

Unduh zip dari GitHub Releases, ekstrak, jalankan `YukiSurf.exe`.
Versi berikutnya cukup lewat Pengaturan > Pembaruan di dalam
aplikasi.
Butuh komponen WebView2 resmi Microsoft; di Windows 11 umumnya sudah
terpasang, di sebagian edisi LTSC mungkin belum — YukiSurf akan
menampilkan halaman bantuan dengan tombol unduh resminya dan tidak
menginstal apa pun otomatis. Binary belum ditandatangani kode, jadi
Windows SmartScreen mungkin memberi peringatan.

Data pengguna (pengaturan, sesi tab, profil, log, daftar filter)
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
mesin WebView2 (Microsoft), adblock-rust (MPL-2.0), dan daftar
filter yang diunduh dari sumbernya saat pertama jalan (GPL-3.0 /
CC BY-SA / CC BY; atribusi lengkap di Pengaturan > Adblock).
