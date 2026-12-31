# YukiSurf ❄

Browser ringan untuk Windows dengan adblock yang sangat kuat dan
**Mode Beku**: prioritas dan pemakaian sumber dayanya jatuh ke titik
terendah saat kamu main Valorant atau kerja dengan AutoCAD/Revit,
sementara musik dari web mana pun tetap jalan.

Shell-nya Rust murni (egui, tema Yukino Glass), halaman web dirender
mesin WebView2 bawaan Windows supaya kompatibilitas situs setara
Edge/Chrome dan update keamanan mesinnya diurus Microsoft.

## Status

**v0.1.3 — disiapkan 2026-12-31, belum terbit.** Perbaikan
akar scriptlet: `scriptletGlobals` tidak pernah didefinisikan
penyuntik, sehingga pemanggil pertama `safeSelf()` melempar
ReferenceError dan invokasi pertama mati diam-diam — di
YouTube itu json-prune utama
`playerResponse.adPlacements...`; prevent-xhr juga mati
membaca warOrigin. Kini wrapper mendefinisikan
`var scriptletGlobals={};` sebelum scriptlet (objek kosong =
jalur tanpa logger/WAR, seperti uBO saat logger tertutup).
Latar bukti pemilik 2026-12-31 di v0.1.2 (terbit hari yang
sama): perisai jujur menyebut 14 scriptlet diterapkan, 55
request diblokir, dinding tetap kena di sesi login; cookie
pihak ketiga dimatikan tidak membantu; tab privat tanpa
login jalan. Jujur: penandaan akun/server YouTube masih
mungkin walau scriptlet kini utuh; `$replace` tidak
didukung adblock-rust. Belum teruji di perangkat; jangan
klaim dinding sembuh sebelum pemilik membuktikannya di sesi
login. Sekalian tombol baru di panel perisai: **Hapus data
situs ini** (konfirmasi dua langkah, peringatan logout;
cookie host + domain induk terdekat dan storage lokal
dihapus, situs lain tidak disentuh, lalu halaman dimuat
ulang; nonaktif di tab privat).

**v0.1.2 — terbit 2026-12-31.** Perbaikan
timing injeksi scriptlet: registrasi document-created kini
ditunggu selesai sebelum navigasi dari shell dimulai
(pre-registrasi), registrasi yang isinya sama dipertahankan
persisten antar-navigasi sehost (termasuk muat ulang dan
kembali/maju), mesin/daftar yang diperbarui memicu
re-registrasi, dan kegagalan registrasi dicatat di log
diagnostik — tidak lagi diam-diam. Panel perisai juga
diperbaiki: nama scriptlet cocok kini dilaporkan sesudah
navigasi selesai/SPA dan tidak lagi terhapus event
NavStarting (urutan event lama membuat perisai selalu
"tidak ada yang cocok" di YouTube/Shorts walau scriptlet
terdaftar); cocok=0 di YouTube dilog dengan alasannya
(mesin belum siap/sumber mati/pembaruan berjalan/tidak ada
aturan cocok). Latar: di v0.1.1
(terbit 2026-12-31) auto-scroll Shorts terverifikasi pemilik
jalan lancar tanpa kendala, tetapi dinding "Pemblokir iklan"
YouTube masih kena; registrasi scriptlet di
NavigationStarting berlomba dengan pembuatan dokumen tujuan
sehingga scriptlet anti-adblock bisa kalah cepat dari script
halaman. Batas jujur: klik tautan pindah host dari dalam
halaman — registrasi host baru untuk dokumen itu tetap
asinkron (jaminan ExecuteScript menyusul setelah navigasi
selesai); enforcement akun/IP dari sisi server YouTube bisa
tetap kena walau scriptlet tepat waktu; deteksi YouTube
kucing-kucingan, dinding bisa kembali. Teruji perangkat
2026-12-31: perisai menyebut 14 scriptlet diterapkan tetapi
dinding tetap kena di sesi login (lanjut v0.1.3 di atas).

**v0.1.0 — rilis penuh terbit 2026-12-30** (Latest, bukan
prerelease; 8 aset: Setup, zip, exe lepas, `YukiSurf.ps1`,
masing-masing `.sha256`; Setup + ps1 dari CI tag). Isinya sama
dengan milestone 6.1; gerbang tes satu jalan 6 langkah lolos di
laptop pemilik hari yang sama. Update dua klik 6.1 -> 0.1.0
belum terkonfirmasi pemilik. Yang tetap jujur belum selesai:
CNAME uncloaking sengaja ditunda, dan beberapa hal terbangun
belum terbukti di perangkat (isolasi tab privat, ukuran
CPU/RAM Mode Beku + mini player + pemicu AutoCAD/Revit, ukur
ulang 10 lagu, kategori unduhan lain/Nanti/Batal) — lihat
ROADMAP.

Milestone 3.1.4 — fondasi (shell, multi-tab, navigasi, session
restore, pengaturan tersimpan, log diagnostik live, cek komponen
web, copy-paste address bar + menu klik-kanan), updater dua klik di
Pengaturan > Pembaruan, dan adblock maksimal: network blocking,
cosmetic + filter prosedural, scriptlet sejak dokumen dibuat,
$redirect sumber daya jinak, element picker, aturan kustom,
auto-update daftar terjadwal, izin situs per situs, dan lapisan
privasi (tracking prevention ketat, pembersihan parameter pelacak,
cookie pihak ketiga opsional). Tiga belas daftar filter (AdGuard
bawaan mati) dan sumber daya scriptlet/redirect uBlock Origin +
Brave diunduh dari sumber resminya saat pertama jalan (tidak
dibundel karena lisensinya), lengkap status, toggle per daftar,
atribusi, perisai + penghitung diblokir, toggle per situs, dan log
diagnostik. Hasil uji pemilik milestone 3: YouTube 4/10, YouTube
Music 3/10 (dari 7/10; Brave 2/10), Spotify 3/10 (dari 8/10) kena
iklan. Uji laptop milestone 3.1: 10 daftar aktif (226.485 aturan),
scriptlet 270 sumber daya, tetapi Adblock Warning Removal dan
kedua daftar AdGuard gagal diunduh karena validasi lama menolak
daftar sah yang tidak diakhiri newline; diperbaiki di 3.1.1
(validasi header + baris terakhir utuh + alasan penolakan
spesifik di log). Uji laptop 3.1.1: 13 daftar aktif semua
(919.304 aturan, scriptlet 270 sumber daya, 1.636 request
diblokir dalam sesi). Layout Pengaturan diperbaiki di 3.1.2:
sidebar kategori (Umum/Adblock/Izin situs/Pembaruan/Data) +
isi lebar penuh — pilihan pemilik dari tiga pilihan layout —
menggantikan kartu sempit yang menyisakan separuh jendela
kosong; daftar filter jadi tabel kolom terkunci. Uji laptop
3.1.2: terpasang dan sudah versi terbaru, tetapi pemilik
melaporkan terlalu banyak ruang kosong vertikal (panel
menggantung di atas, separuh bawah jendela kosong); 3.1.3
membuat sidebar + isi mengisi seluruh tinggi jendela, kategori
jarang isi (Pembaruan/Umum/Data/Izin situs) ditata dua kolom/
grid dengan log dan panel mengembang mengisi sisa tinggi.
Uji laptop 3.1.3: pemilik menilai "bagus tapi bagian kiri
terlalu mepet" (log menunjukkan 3.1.3 sudah terbaru, adblock
aktif 919.304 aturan/270 scriptlet); 3.1.4 memberi napas:
padding halaman 24, sidebar 224, celah kolom 16, padding
dalam kartu 20, kolom Umum/Pembaruan seimbang 45:55, dan
daftar shortcut grid dua kolom. Pemilik menyetujui layout
3.1.4 ("okay sudah bagus", 2026-12-27).
Milestone 4 — **Mode Beku + tab tidur + mini player**:
hybrid Normal/Beku Ringan/Beku Penuh dengan pemicu Valorant
(hanya proses game, bukan launcher), AutoCAD, dan Revit yang
bisa diedit; tab tanpa audio dibekukan TrySuspend, musik web
mana pun dikecualikan lewat deteksi audio + masa tenggang +
tanda "jangan bekukan"; prioritas shell Idle dan WebView2
Below Normal + EcoQoS saat Beku Penuh (hanya proses YukiSurf
sendiri, proses game tidak disentuh); pekerjaan latar
ditunda; tombol manual di toolbar; kategori Mode Beku di
Pengaturan dengan status live dan log; tab tidur 15 menit;
mini player di tab strip dan tombol media keyboard selama
Mode Beku aktif. Log pemilik 2026-12-27 membuktikan di
perangkat: Normal->Beku Ringan pemicu proses game Valorant,
tab latar beku TrySuspend berhasil, tombol media 3 terdaftar,
Ringan->Penuh prioritas shell Idle+EcoQoS + WebView2 8/8
Below Normal+EcoQoS, pekerjaan latar ditunda, Penuh->Ringan
prioritas pulih Normal 8/8. Ukuran CPU/RAM, mini player, dan
launcher Riot belum dilaporkan.
Milestone 4.1 — **toolbar atas sembunyi otomatis** atas
permintaan pemilik (tampilan lebih bersih saat di website):
tab strip + address bar + mini player hilang dan website
memakai seluruh jendela; muncul lagi saat mouse menyentuh
tepi atas jendela, Ctrl+L, atau pindah tab; sembunyi lagi
setelah mouse pergi ±1,2 detik. Bawaan menyala (termasuk
config lama), bisa dimatikan di Pengaturan > Umum atau tombol
Auto-sembunyi di toolbar; Ctrl+Shift+H mengunci toolbar tetap
tampil. Halaman tab baru dan Pengaturan selalu menampilkan
toolbar. Muncul/hilang instan tanpa animasi geser supaya
bounds WebView2 tidak di-resize tiap frame. Terverifikasi
sempurna di laptop pemilik 2026-12-27 ("bisa dan jalan
sempurna", Ctrl+L/Ctrl+Shift+H bisa, tab baru/Pengaturan
selalu tampil).
Milestone 4.1.1 — **redam kedip deteksi audio**: log pemilik
menunjukkan IsDocumentPlayingAudio berosilasi di tab YouTube
biasa (pasangan "audio berhenti"/"tab audio terdeteksi"
belasan kali, kadang detik yang sama) karena event + polling
menulis state tanpa debounce, tiap osilasi jadi log dan
me-reset masa tenggang. Sekarang debounce asimetris per tab:
audio mulai diakui segera, berhenti hanya setelah "tidak
audio" stabil 3 detik; masa tenggang dihitung dari awal
senyap yang tidak terputus; log hanya transisi stabil (kedip
teredam diringkas hitungannya); mini player tidak berkedip.
Milestone 5 — **fitur harian + profil privat** (profil
privat masuk sekalian atas permintaan pemilik, bukan 5.1):
bookmark Ctrl+D + bintang toolbar dan panel pencarian;
history Ctrl+H (batas 5000, dedupe 30 detik) + saran alamat
bookmark/history dan toggle "Jangan simpan history";
download manager Ctrl+J dengan progres/kecepatan/perkiraan
sisa waktu dan jeda/lanjut/batal; find in page Ctrl+F
(API Find native WebView2, cadangan JS bila runtime tidak
mendukung); zoom Ctrl+Plus/Minus/0 tersimpan per host; tab
privat Ctrl+Shift+N dengan profil InPrivate WebView2
terpisah — history/sesi/zoom/izin persisten/alamat unduhan
tidak dicatat, log menyamarkan URL/judul privat, hanya
bookmark eksplisit dan berkas unduhan yang tetap tersimpan,
situs/penyedia jaringan tetap melihat kunjungan.
Milestone 5.1 — **layout panel diperbaiki** dari screenshot
pemilik ("layout nya masih kacau"): panel Bookmark/Riwayat/
Unduhan kini drawer kanan selebar 520 (maks 92% jendela
sempit), tinggi penuh, header di atas, kolom cari lebar
penuh, daftar dua baris terbaca dengan scroll internal —
bukan lagi kartu raksasa dengan isi menggantung di tengah
dan teks terpotong tepi. Paragraf halaman Tab privat jadi
baris pendek rata tengah. Toolbar dipadatkan di jendela
sempit. 5.1.1: judul item daftar (Riwayat/Bookmark/
Unduhan) rata kiri konsisten apa pun panjangnya — judul
pendek sebelumnya rata tengah; lebar tab seragam persis
dengan tombol tutup selalu di posisi yang sama. 5.1.2:
judul tab benar-benar rata kiri (label berlebar tetap
sebelumnya tetap tengah karena layout add_sized), ruang
kanan strip diukur dari label nyata, tab menyusut seragam
sampai lantai 92 lalu strip scroll horizontal dengan roda
mouse, tab aktif digeser masuk tampilan, tombol + selalu
terlihat, dan menu daftar semua tab saat overflow.
Milestone 5.2 — **unduhan gaya IDM** (pilihan pemilik
dari foto konfigurasi IDM-nya): dialog sebelum unduh
(nama bisa diedit, ukuran, kategori terdeteksi, folder
tujuan + pilih folder Windows, Unduh sekarang/Nanti/
Batal; toggle di Pengaturan > Unduhan, bawaan menyala),
folder per jenis berkas persis kategori IDM —
Compressed/Documents/Music/Programs/Video di subfolder
senama dalam Downloads, General langsung di Downloads —
kategori/ekstensi/subfolder bisa diedit, ditambah, dan
direset; notifikasi kartu pojok saat mulai (progres
ringkas) dan selesai/gagal (Buka berkas/folder);
"Nanti" masuk antrean panel Unduhan dalam keadaan
dijeda dengan tombol Mulai. Nama bentrok unik (1), (2).
Unduhan privat masuk folder kategorinya tetapi nama/
alamat tidak masuk log/riwayat persisten.
Uji laptop 5.2 (2026-12-28): dialog Compressed +
folder Downloads\Compressed dan notifikasi selesai
pojok kanan terbukti jalan; pemilik meminta kartu
dialog dirapikan kompak di tengah dan area notifikasi
diperkecil — 5.2.1: kartu dialog maks 620 di tengah
area konten dengan isian mengisi lebar kartu, kartu
notifikasi maks 400 dan strip bawah yang dipesan hanya
92, satu kartu per unduhan (selesai menggantikan
mulai), maks tampil 2 (halaman WebView2 persegi
panjang, strip tetap
selebar jendela tetapi jauh lebih pendek).
Uji laptop 5.2.1 disetujui pemilik ("okay bisa di
lanjut", 2026-12-29). Milestone 6 — **installer +
browser default** (disetujui pemilik 2026-12-29):
installer Inno Setup per-pengguna ke
`%LOCALAPPDATA%\Programs\YukiSurf` tanpa admin
(shortcut Start Menu, Desktop opsional tidak tercentang,
jalankan setelah instal opsional, uninstaller menanyakan
hapus data dengan bawaan simpan, belum ditandatangani
jadi SmartScreen mungkin memperingatkan), satu instance
saja (klik link di aplikasi lain / buka berkas .html /
klik shortcut lagi membuka tab baru di jendela yang
berjalan dan memfokuskannya, lewat mutex + named pipe;
serah-terima updater `--after-update` tidak deadlock),
registrasi browser default HKCU (StartMenuInternet +
Capabilities http/https + .htm/.html, ProgId
YukiSurfHTML, RegisteredApplications) ditulis installer
dan tombol Pengaturan > Umum "Jadikan browser default"
yang membuka Pengaturan Aplikasi default Windows —
Windows 11 mewajibkan pilihan akhir oleh pengguna,
status default dibaca jujur dari UserChoice. CI
mengompilasi installer tiap push dan mengunggah
Setup + SHA-256 serta `YukiSurf.ps1` + SHA-256 ke
rilis tag (total 8 aset bersama exe/zip). Tes
instal/default/uninstall-simpan-data itu lolos di laptop
pemilik 2026-12-30, jadi v0.1.0 dikunci sebagai rilis
penuh (publish menyusul). Milestone 6.1 — **pemblokir popup/popunder**
(screenshot pemilik 2026-12-29 terpental about:blank/
Shopee saat YouTube): popup about:blank/data:/
javascript:, popup tanpa klik, dan popup aturan
$popup diblokir di sumber; tab asal-popup yang
berpindah sendiri ke domain ketiga dalam 60 detik
ditutup (callback OAuth balik ke pembuka boleh, klik
pengguna mematikan penjaga, Shopee yang dibuka sendiri
tidak diblokir); toggle di Pengaturan > Adblock,
whitelist bebas, terhitung perisai + log ter-dedupe.
Screenshot pemilik 2026-12-30: 6.1 terpasang dan
sudah versi terbaru, log pembaruan bersih; tes satu jalan
hari yang sama mengonfirmasi popup tidak terpental lagi.
Tes isolasi privat dan sebagian fitur harian masih
pending (belum diklaim lolos). Iklan first-party tetap kucing-kucingan tanpa
jaminan 100%.
CNAME uncloaking ditunda (ongkos latensi/privasi DNS).
Lihat [ROADMAP.md](ROADMAP.md).

## Menjalankan

Unduh `YukiSurf-Setup-v<versi>.exe` dari GitHub Releases dan
jalankan (per-pengguna, tanpa admin; belum ditandatangani, jadi
SmartScreen mungkin memberi peringatan — More info > Run anyway),
atau unduh zip portable, ekstrak, jalankan `YukiSurf.exe`.
Versi berikutnya cukup lewat Pengaturan > Pembaruan di dalam
aplikasi. Untuk menjadikannya browser default: Pengaturan >
Umum > "Jadikan browser default", lalu pilih YukiSurf di
Pengaturan Aplikasi default Windows yang terbuka.
Butuh komponen WebView2 resmi Microsoft; di Windows 11 umumnya sudah
terpasang, di sebagian edisi LTSC mungkin belum — YukiSurf akan
menampilkan halaman bantuan dengan tombol unduh resminya dan tidak
menginstal apa pun otomatis. Binary belum ditandatangani kode, jadi
Windows SmartScreen mungkin memberi peringatan.

Data pengguna (pengaturan, sesi tab, profil, log, daftar filter,
dan sumber daya scriptlet)
tersimpan di `%LOCALAPPDATA%\YukiSurf\`.

## YukiSurf.ps1 (offline, exe tertanam)

Alternatif satu berkas PowerShell untuk pasang pertama/repair/laptop
baru: `YukiSurf.ps1` memuat `YukiSurf.exe` versi rilis itu di
dalamnya (zip base64, diverifikasi SHA-256 payload + exe), tanpa
internet dan tanpa admin.

```powershell
powershell -ExecutionPolicy Bypass -File .\YukiSurf.ps1
powershell -ExecutionPolicy Bypass -File .\YukiSurf.ps1 -VerifyOnly
powershell -ExecutionPolicy Bypass -File .\YukiSurf.ps1 -SelfTest
```

Perilaku bawaan: jalan pertama memasang ke
`%LOCALAPPDATA%\Programs\YukiSurf`, jalan berikutnya menjalankan exe
yang sudah ada tanpa menimpanya. **Sesudah pasang pertama, update
hanya dari dalam YukiSurf** (Pengaturan > Pembaruan, dua klik);
script lama tidak menurunkan versi hasil updater. Mode eksplisit:
`-Info`, `-InstallOnly`, `-Repair`/`-ForceReinstall`, `-Upgrade`
(hanya bila penanda terbukti lebih lama), `-RestoreBackup`,
`-CreateShortcut`/`-RemoveShortcut`, `-Uninstall` (data dipertahankan
kecuali `-RemoveData` + konfirmasi). Bantuan lengkap:
`Get-Help .\YukiSurf.ps1 -Examples`. Pola script-mengeluarkan-exe
bisa dicurigai Defender/antivirus; periksa `.sha256` atau
`-VerifyOnly` bila ragu. Browser default tetap menunjuk exe hasil
ekstrak, bukan berkas `.ps1`.

Untuk agen/pengembang lain: sumber launcher 1.1.1 adalah
`tools/yukisurf_ps1_template.ps1` (launcher 1.1.0 dari agen lain
diaudit Shota; lubang downgrade `-Upgrade` diperbaiki di 1.1.1) dan
generatornya `tools/make_offline_ps1.py`. **Jangan edit
`YukiSurf.ps1` hasil generate atau payload-nya manual** — ubah
template, lalu regenerate:

```sh
python3 tools/make_offline_ps1.py <versi> <zip-berisi-tepat-YukiSurf.exe> <YukiSurf.exe> dist/YukiSurf.ps1
```

CI membuat `YukiSurf.ps1` dari exe hasil build CI, mengujinya dengan
`-VerifyOnly` + `-SelfTest` di Windows, dan pada tag mengunggahnya
ke rilis (total 8 aset). Jalan PowerShell 1.1.1 di perangkat pemilik
masih pending.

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
