# Changelog YukiSurf

## v0.1.3 — scriptletGlobals (2026-12-31; belum terbit)

Umpan balik pemilik di v0.1.2 (terbit 2026-12-31): perisai
jujur menyebut 14 scriptlet diterapkan, 55 request
diblokir, dinding "Pemblokir iklan" tetap kena di sesi
login; mematikan "Jangan kirim cookie pihak ketiga" tidak
membantu; tab privat tanpa login jalan.

Akar terbukti: wrapper penyuntik tidak mendefinisikan
`scriptletGlobals` yang diharapkan scriptlet uBO (uBO
mengisinya bcSecret/warOrigin/logLevel). Pemanggil pertama
`safeSelf()` melempar ReferenceError, invokasi pertamanya
mati diam-diam — di YouTube itu json-prune utama
`playerResponse.adPlacements...` (terbukti Node VM
2026-12-31: 36 invokasi, pertama gagal, sisanya jalan
karena safeSelf.safe ter-cache); prevent-xhr juga mati
membaca warOrigin.

Fitur sekalian: tombol **Hapus data situs ini** di panel
perisai — konfirmasi inline dua langkah (peringatan akan
logout), cookie host + domain induk terdekat dihapus satu
per satu via CookieManager (GetCookies + DeleteCookie;
nama cookie wajib untuk DeleteCookies*, jadi enumerasi),
storage lokal origin aktif dibersihkan, situs lain tidak
disentuh, hasil + jumlah cookie dilog, halaman otomatis
dimuat ulang. Tab privat: tombol nonaktif, host privat
tidak dicatat. Logika domain (akhiran co.id dsb. tidak
pernah jadi induk) + konfirmasi teruji unit.

Perbaikan: `wrap_scriptlet_script` mendefinisikan
`var scriptletGlobals={};` sebelum script scriptlet;
objek kosong = jalur tanpa logger/WAR, persis uBO saat
logger tertutup. Teruji unit (globals terdefinisi sebelum
script). Versi 0.1.3 di updater/Cargo/installer/CI
fallback, urutan 0.1.3 > 0.1.2 teruji.

Batas jujur: penandaan akun/server YouTube masih mungkin
(tab privat tanpa login jalan, sesi login kena bisa juga
enforcement akun); `$replace` tidak didukung adblock-rust.
Belum terbit, belum teruji di perangkat; rilis penuh 8 aset
menyusul. Jangan klaim dinding sembuh sebelum pemilik
membuktikannya di sesi login.

## v0.1.2 — Timing injeksi scriptlet (terbit 2026-12-31)

Umpan balik pemilik setelah v0.1.1 terbit 2026-12-31:
auto-scroll YouTube Shorts jalan lancar, belum ada kendala;
tetapi dinding "Pemblokir iklan" YouTube masih kena.

Diagnosis: `AddScriptToExecuteOnDocumentCreated` bersifat
asinkron dan Microsoft hanya menjamin script jalan sebelum
script halaman pada navigasi berikutnya setelah handler
registrasi selesai. Cara lama mendaftarkan scriptlet di
NavigationStarting, berlomba dengan pembuatan dokumen
tujuan — scriptlet anti-adblock bisa kalah cepat dari script
halaman walau perisai menyebut scriptlet cocok.

Perbaikan:

- Pre-registrasi ditunggu sebelum navigasi shell:
  `TabView::navigate` memanggil `prepare_cosmetic(wait=true)`
  dan menunggu handler registrasi selesai
  (`wait_for_async_operation`) sebelum `Navigate`.
- Registrasi persisten per isi: kunci hash
  host+CSS+scriptlet+prosedural; isi sama = registrasi
  dipertahankan antar-navigasi sehost (muat ulang,
  kembali/maju, klik tautan sehost), tidak dicabut-pasang
  ulang yang membuka lomba baru.
- Re-registrasi saat mesin/daftar update: isi berubah =
  registrasi lama dicabut, yang baru didaftarkan dan
  ditunggu (`reapply_cosmetic` setelah mesin
  terpasang/diperbarui).
- Kegagalan registrasi dilog: jalur tunggu maupun asinkron
  mencatat "Registrasi scriptlet document-created gagal"
  ke log diagnostik dan mengosongkan kunci prepared supaya
  dicoba lagi, tidak diam-diam.
- Perisai jujur: akar nama cocok kosong terbukti urutan
  event — handler NavigationStarting mengantrekan
  Scriptlets dari prepare_cosmetic SEBELUM NavStarting,
  lalu shell mengosongkan nama tab di NavStarting, jadi
  laporan cocok selalu terhapus (bukti pemilik 2026-12-31
  13:23 WIB di halaman Shorts: 575 request diblokir,
  "tidak ada yang cocok"). Kini NavStarting diantrekan
  dulu, dan jaminan sesudah navigasi selesai/SPA
  (`apply_cosmetic`) melaporkan ulang jumlah/nama cocok
  sebenarnya untuk URL itu. Log scriptlet di-dedupe per
  host+nama; cocok=0 di youtube.com dilog dengan alasan
  (mesin belum siap / sumber mati-gagal / pembaruan
  berjalan / adblock mati-whitelist / tidak ada aturan
  cocok), teruji unit.
- Versi 0.1.2 di updater/Cargo/installer/CI fallback,
  urutan 0.1.2 > 0.1.1 teruji.

Batas jujur: klik tautan pindah host dari dalam halaman —
registrasi host baru untuk dokumen itu tetap asinkron
(tidak ada deferral di NavigationStarting; jaminan
ExecuteScript menyusul di NavigationCompleted, mungkin
terlambat untuk script halaman yang jalan sangat awal).
Enforcement akun/IP dari sisi server YouTube bisa tetap
kena walau scriptlet tepat waktu. Deteksi YouTube
kucing-kucingan, dinding bisa kembali. Terbit rilis penuh
2026-12-31, 8 aset. Teruji perangkat: perisai 14 scriptlet
diterapkan, dinding tetap kena sesi login — lanjut v0.1.3.

## v0.1.1 — Auto-scroll Shorts + anti-adblock YouTube (terbit 2026-12-31)

Permintaan pemilik 2026-12-31: auto-scroll YouTube Shorts bisa
on/off, langsung dibangun; di hari yang sama YouTube menampilkan
dinding "Pemblokir iklan melanggar Persyaratan Layanan YouTube"
dan panel perisai di www.youtube.com/watch berkata scriptlet
"tidak ada yang cocok", padahal Pengaturan > Adblock menunjukkan
13 daftar aktif segar, scriptlet 273 sumber daya (uBO 154, Brave
71, redirect 50), pembaruan terakhir hari itu juga.

Diagnosis terbukti: reproduksi lokal dengan unduhan resmi
2026-12-31 (13 daftar + scriptlet uBO/Brave) menghasilkan 14
scriptlet cocok untuk www.youtube.com/watch dan rakitan JS lolos
`node --check` + jalan di Node — mesin, daftar, izin trusted, dan
pencocokan host sehat. Celah nyata di kode: (1) tab yang navigasi
sebelum mesin siap / sebelum registrasi document-created selesai
tidak pernah menerima scriptlet dan nama perisai tidak
disegarkan; (2) jaminan injeksi saat navigasi selesai/SPA hanya
CSS/prosedural, bukan scriptlet; (3) validasi sumber daya uBO
terlalu longgar (salinan tanpa scriptlet kunci/dependensi induk
diterima diam-diam); (4) unduhan sumber tanpa coba-ulang, satu
kegagalan jaringan sesaat menggagalkan pembaruan scriptlet.
Jalur update sendiri sudah memaksa semua sumber (13 daftar +
scriptlet uBO + Brave + redirect) pada tombol manual maupun
auto-update 24 jam. Dugaan yang belum terbukti di perangkat:
celah mana persisnya yang mengenai tab pemilik hari itu.

Perbaikan:

- Jaminan injeksi scriptlet di setiap navigasi selesai/SPA
  dengan penanda `window.__yukisurfScriptlets` per host (tidak
  dobel, host berubah tetap terinjeksi); setelah mesin
  terpasang/diupdate, semua tab terbuka tidak beku menerima
  cosmetic + scriptlet dan nama perisai disegarkan. Scriptlet
  lama host yang sama di halaman tidak diganti di tempat —
  muat ulang halaman setelah update daftar bila perlu.
- Validasi sumber daya uBO mewajibkan scriptlet kunci
  (json-prune, set-constant, safe-self, arglist-parser,
  jsonpath, trusted-edit-inbound-object,
  json-prune-fetch-response, trusted-replace-xhr-response);
  salinan tidak lengkap ditolak dengan nama yang hilang dan
  diunduh ulang. Unduhan daftar/sumber dicoba 3 kali.
- Panel perisai + log menyebut sumber uBO/scriptlet/redirect
  yang mati/gagal/basi beserta langkah pemulihan; log khusus
  bila YouTube tanpa scriptlet cocok.
- Auto-scroll YouTube Shorts: toggle persisten
  `auto_scroll_shorts` bawaan MATI (config lama terbaca),
  tombol **Shorts** di toolbar (sembunyi di jendela < 900px) +
  checkbox Pengaturan > Umum, berlaku langsung tanpa reload.
  Hanya youtube.com/www/m `/shorts/<id>`, tab aktif tidak beku;
  selesai (ended/dekat akhir/loop terdeteksi) pindah sekali per
  video lewat tombol next, fallback ArrowDown + scroll; tidak
  saat dijeda, mengetik, tab latar, atau toggle mati. Advance
  rutin tidak dilog; toggle + kegagalan injeksi dilog; URL tab
  privat tidak masuk log.
- Versi 0.1.1 di updater/Cargo/installer/CI fallback, urutan
  0.1.1 > 0.1.0 teruji.

Batas jujur: deteksi YouTube kucing-kucingan — dinding bisa
kembali walau scriptlet cocok; auto-scroll bergantung struktur
halaman Shorts; keduanya belum teruji di perangkat pemilik.
Belum terbit; rilis penuh (bukan prerelease) 8 aset menyusul,
Setup + ps1 dari CI tag. Tertunda lama tetap: CNAME
uncloaking ditunda; isolasi privat, Mode Beku CPU/RAM + mini
player + pemicu AutoCAD/Revit, ukur ulang 10 lagu, kategori
unduhan lain/Nanti/Batal, jalan PowerShell launcher, dan
konfirmasi update dua klik 6.1 -> 0.1.0 belum terbukti.

## v0.1.0 — Rilis penuh (2026-12-30)

Isi sama persis dengan milestone 6.1, tanpa perubahan fitur;
nomor versi dikunci jadi rilis penuh setelah gerbang tes lolos
di laptop pemilik 2026-12-30. Tes satu jalan 6 langkah semua
berhasil: Setup 6.1 terpasang, data lama utuh, browser default
+ link dari aplikasi lain membuka tab di jendela yang sama,
popup tidak terpental lagi, uninstall menjawab No (simpan
data) lalu pasang lagi data kembali. Belum diklaim terbit —
publish GitHub menyusul sebagai rilis penuh (bukan prerelease)
dengan 8 aset: Setup, zip, exe lepas, `YukiSurf.ps1`,
masing-masing `.sha256`; Setup + ps1 diunggah CI pada tag.
`compare_versions("0.1.0", "0.1.0-milestone.6.1")` teruji
Greater, jadi pengguna 6.1 ditawari update dua klik.

Tetap jujur tertunda/belum terbukti (tidak diklaim lolos):
CNAME uncloaking sengaja ditunda (ongkos latensi/privasi DNS);
isolasi tab privat, ukuran CPU/RAM Mode Beku + mini player +
pemicu AutoCAD/Revit, ukur ulang 10 lagu, dan kategori unduhan
lain/Nanti/Batal masih built-but-untested di perangkat.

Termasuk di rilis ini, YukiSurf.ps1 offline launcher 1.1.1 —
bahan agar agen lain bisa ikut mengerjakan (sudah diterapkan
ke repo dan ditambahkan ke rilis 6.1 pada 2026-12-30): satu
berkas PowerShell offline dengan
`YukiSurf.exe` tertanam (zip base64, SHA-256 payload + exe
diverifikasi) untuk pasang pertama/repair/laptop baru.

- Sumber launcher `tools/yukisurf_ps1_template.ps1` +
  generator `tools/make_offline_ps1.py`; jangan edit
  `YukiSurf.ps1` hasil generate atau payload manual.
  Regenerate: `python3 tools/make_offline_ps1.py <versi> <zip-berisi-tepat-YukiSurf.exe> <YukiSurf.exe> dist/YukiSurf.ps1`.
- Launcher 1.1.0 dari agen lain (payload byte-identik,
  terverifikasi; instalasi atomik + cadangan + rollback, kunci
  antar-proses, pengutipan argumen Windows benar, mode
  `-VerifyOnly`/`-Info`/`-SelfTest`/`-InstallOnly`/`-Upgrade`/
  `-Repair`/`-RestoreBackup`/shortcut/`-Uninstall` data
  dipertahankan kecuali `-RemoveData` + konfirmasi, kode keluar
  jelas) diaudit Shota menjadi 1.1.1: lubang downgrade
  `-Upgrade` ditutup — penanda tidak mengikuti update dua klik,
  jadi penanda sama/tidak dikenal kini ditolak (exit 4) agar exe
  hasil updater yang lebih baru tidak ditimpa script lama.
- Perilaku bawaan: pasang sekali ke
  `%LOCALAPPDATA%\Programs\YukiSurf`, lalu jalankan exe terpasang
  apa adanya. Sesudah pasang pertama update hanya dari dalam
  YukiSurf (updater dua klik).
- CI membuat `YukiSurf.ps1` dari exe build CI, menguji
  `-VerifyOnly` + `-SelfTest` di Windows, upload artifact, dan
  pada tag mengunggah ps1 + SHA-256 bersama Setup (total 8 aset
  bersama exe/zip manual).
- Screenshot pemilik 2026-12-30: 6.1 terpasang dan sudah versi
  terbaru, log pembaruan bersih. Jalan PowerShell 1.1.1 di
  perangkat pemilik masih pending (tidak termasuk 6 langkah
  tes gerbang v0.1.0).

## v0.1.0-milestone.6.1 — Pemblokir popup/popunder

Screenshot pemilik 2026-12-29: saat menonton YouTube
terpental ke tab about:blank, terkadang langsung masuk
Shopee — pola popunder afiliasi window.open('about:blank')
lalu diarahkan skrip. Kebijakan popup berlapis di
NewWindowRequested (toggle "Blokir popup iklan
(popunder)" di Pengaturan > Adblock, bawaan menyala
termasuk config lama, situs whitelist bebas):

- Popup about:blank/about:srcdoc/data:/javascript:/blob:/
  vbscript:/kosong diblokir di sumber walau hasil klik —
  tidak pernah jadi tab, jadi tidak sempat diarahkan ke
  Shopee. Popup tanpa klik pengguna (IsUserInitiated
  WebView2) diblokir. Popup yang cocok aturan $popup/$all
  mesin adblock diblokir walau hasil klik (pengecualian
  @@$popup dihormati; aturan jaringan tanpa tipe tidak
  memblokir popup, semantik uBO/adblock-rust).
- Penjaga tab asal-popup: popup yang lolos (klik,
  http/https) tidak boleh berpindah sendiri tanpa klik
  ke domain ketiga (bukan host awal, bukan host pembuka)
  dalam 60 detik pertama — rantai perantara -> Shopee
  ditutup. Balik ke host pembuka (callback OAuth/bayar)
  dan gerbang masuk dikenal (accounts.google.com dsb.)
  selalu boleh; klik pengguna di dalam tab popup atau
  navigasi address bar/bookmark mematikan penjaga.
  Shopee yang dibuka/diklik sendiri di tab biasa tidak
  pernah diblokir.
- Popup terblokir dihitung perisai + log request
  diblokir ter-dedupe xN dengan alasan; tab privat hanya
  dihitung, URL tidak dicatat.
- Batas jujur: popup https langsung ke situs afiliasi
  hasil klik jebakan yang tidak cocok aturan $popup
  masih bisa lolos sebagai tab (tidak bisa dibedakan
  dari tautan target=_blank sah oleh WebView2); penjaga
  domain ketiga dan aturan daftar menutup rantai
  lanjutannya. Situs yang popup sahnya terganggu:
  whitelist perisai atau matikan toggle.

## v0.1.0-milestone.6 — Installer + browser default

Disetujui pemilik 2026-12-29 setelah 5.2.1 lolos uji
laptop. Pola installer YukiType yang sudah terbukti,
diadaptasi untuk browser.

- Installer Inno Setup per-pengguna
  (`installer/YukiSurf.iss`): pasang ke
  `%LOCALAPPDATA%\Programs\YukiSurf` tanpa admin,
  shortcut Start Menu, Desktop opsional (tidak
  tercentang), jalankan setelah instal opsional,
  AppMutex meminta YukiSurf yang berjalan menutup
  sebelum berkas diganti, uninstaller menanyakan hapus
  data `%LOCALAPPDATA%\YukiSurf` dengan bawaan simpan
  (uninstall diam juga simpan). Belum ditandatangani
  kode: SmartScreen mungkin memperingatkan.
- Satu instance (`src/instance.rs`): mutex bernama per
  sesi + named pipe. Peluncuran kedua meneruskan
  URL/berkas .html/.htm dari argumen CLI ke instance
  berjalan, yang membuka tab baru dan memfokuskan
  jendelanya (pulih dari minimize); tanpa target cukup
  fokus. Updater membuka exe baru dengan
  `--after-update`: instance baru menunggu mutex bebas
  maks 10 detik, tidak deadlock dan tidak menyerah
  sebagai instance kedua. Target awal dibuka sebagai
  tab malas di atas sesi yang dipulihkan.
- Browser default (`src/default_browser.rs`):
  registrasi HKCU StartMenuInternet + Capabilities
  (URLAssociations http/https, FileAssociations
  .htm/.html), ProgId YukiSurfHTML, RegisteredApplications,
  OpenWithProgids — ditulis installer dan aplikasi dari
  daftar yang sama, path exe disegarkan saat start bila
  registrasi menunjuk folder yang sama (salinan portabel
  tidak merebut registrasi terpasang). Pengaturan > Umum
  menampilkan status jujur dari UserChoice Windows dan
  tombol "Jadikan browser default" yang mendaftarkan
  ulang lalu membuka Pengaturan Aplikasi default
  Windows; Windows 11 mewajibkan pilihan akhir oleh
  pengguna, aplikasi tidak menjanjikan sebaliknya.
  Semua hasil tercatat di log diagnostik.
- CI: installer dikompilasi tiap push sebagai verifikasi
  skrip; push tag `v*` mengunggah
  `YukiSurf-Setup-v<versi>.exe` + `.sha256` dan
  `YukiSurf.ps1` + `.sha256` ke rilis tag (menunggu rilis
  manual muncul, `--clobber`), total 8 aset bersama
  exe/zip + SHA-256.
- Setelah tes instal/default/uninstall di laptop
  pemilik lolos (checklist di ROADMAP), v0.1.0 dikunci
  sebagai rilis penuh.

## v0.1.0-milestone.5.2.1 — Layout dialog + notifikasi unduhan

Uji laptop 5.2 pemilik (screenshot 2026-12-28): dialog
Compressed + Downloads\Compressed dan notifikasi
"Unduhan selesai" terbukti jalan, tetapi kartu dialog
melebar ±975 di kiri atas dengan isian hanya ±560
(kanan kartu kosong) dan area notifikasi berupa strip
gelap selebar jendela. Pemilik: rapikan kartu dialog
kompak di tengah dan perbaiki area notifikasi.

- Kartu dialog dikunci rect geometri murni
  (`download_dialog_rect`, dites): maks 620, di tengah
  horizontal + vertikal area konten (1920: kiri 650;
  1280/800: 620 tengah; 480: 448 margin 16), isian
  588 mengisi lebar dalam kartu persis. Penyebab lama:
  Frame di dalam vertical_centered tidak dikunci
  rect-nya sehingga melebar mengikuti layout.
- Kartu notifikasi maks 400 (dari 460), padding dalam
  12, strip bawah yang dipesan 92 untuk 1 kartu (dari
  106), maks tampil 2 = 178.
- Satu kartu per unduhan: selesai/gagal menggantikan
  kartu mulai berkas yang sama (screenshot pemilik
  13:59: dua kartu bertumpuk), antre dibatasi 4. Jujur soal batasnya: halaman
  WebView2 adalah HWND persegi panjang (airspace),
  tidak bisa berbentuk L mengelilingi kartu, jadi
  strip tetap selebar jendela — yang diperkecil
  tingginya dan lebar kartunya; overlay egui biasa
  akan tertutup halaman.
- Perilaku 5.2 lain tidak berubah. 86 unit test.

## v0.1.0-milestone.5.2 — Unduhan gaya IDM

Pemilik menguji unduhan (zip 224,6 KB selesai, panel
Buka berkas/folder jalan) lalu meminta pemberitahuan
seperti IDM dan folder sesuai jenis berkas, persis foto
konfigurasi IDM-nya; memilih opsi A dialog penuh.

- Dialog sebelum unduh (Yukino Glass, rata kiri):
  nama berkas bisa diedit + validasi, ukuran bila
  diketahui (jujur bila tidak), kategori terdeteksi
  otomatis dengan dropdown, folder tujuan + tombol
  Pilih folder (dialog folder Windows), URL sumber
  terpotong/tooltip, Unduh sekarang / Nanti / Batal.
  Mekanisme: DownloadStarting ditahan deferral
  WebView2, shell menjawab SetResultFilePath/
  SetHandled/SetCancel lalu deferral Complete.
  Batal = unduhan tidak jalan, tercatat log + panel.
  Antre FIFO satu tampil; timeout 5 menit sejak tampil
  lalu batal + log; tab lain tetap bisa dipakai.
  Toggle "Tanya sebelum mengunduh" bawaan menyala.
- "Nanti" = antrean panel Unduhan: WebView2 tidak bisa
  menahan operasi sebelum mulai, jadi operasi dimulai
  lalu Pause segera, label jujur "antre (dijeda)",
  tombol Mulai (Resume) / Batal. Pause dicoba lagi
  tiap progres; bila byte tetap masuk >1 MB,
  peringatan log sekali.
- Folder per jenis berkas persis IDM pemilik di dalam
  Downloads: Compressed (zip rar r0* r1* arj gz sit
  sitx sea ace bz2 7z), Documents (doc pdf ppt xls
  docx pptx), Music (mp3 wav wma mpa ra aac aif m4a
  tsa), Programs (exe msi), Video (avi mpg mpeg asf
  wmv mov qt rm mp4 flv m4v webm ogv ogg mkv ts) di
  subfolder senama; General langsung Downloads.
  Case-insensitive, .tar.gz -> Compressed, query URL
  tidak mengacaukan, tanpa ekstensi -> General.
  Folder dibuat otomatis; gagal = fallback Downloads
  + log + notifikasi, unduhan tetap jalan.
- Pengaturan kategori baru Unduhan: toggle dialog +
  pisah folder (bawaan menyala), daftar kategori
  ekstensi/subfolder bisa diedit, tambah/hapus
  kustom, reset bawaan IDM, validasi ekstensi dobel
  antar kategori + subfolder traversal/absolut
  ditolak tampil, persisten, config lama terbaca.
- Notifikasi kartu pojok kanan bawah saat mulai
  (nama + kategori/folder + progres ringkas) dan
  selesai/gagal (Buka berkas, Buka folder, Tutup),
  hilang otomatis, antre maks tampil 3. Panel bawah
  mengecilkan bounds WebView2 sebentar agar tidak
  tertutup halaman (airspace); toolbar tersembunyi
  tidak dipaksa tampil.
- Panel Unduhan menampilkan kategori + folder tujuan;
  riwayat persisten menyimpan kategori. Nama bentrok
  unik (1), (2), nama akhir tampil di dialog/panel/
  notifikasi. Unduhan privat: folder kategori sama,
  dialog/notifikasi sesi tampil, nama/alamat tidak
  masuk log/riwayat persisten. Mode Beku: unduhan
  berjalan dibiarkan selesai; dialog memaksa toolbar
  tampil supaya bisa dijawab saat Beku Penuh.

## v0.1.0-milestone.5.1.2 — Strip tab banyak tab

Screenshot pemilik: 5 tab, judul tab pertama terpotong
dan judul "Tab baru" rata tengah menggantung dengan ruang
judul terbuang. Akar masalah rata tengah: `ui.add_sized`
memakai layout centered_and_justified, jadi label pendek
tetap tengah walau `.halign(Align::Min)` — perbaikan
5.1.1 karena itu belum benar-benar bekerja untuk label
berlebar tetap. Sekarang label judul tab, Riwayat,
Bookmark, mini player, dan pemicu Mode Beku memakai
`left_label` (kotak lebar tetap, layout kiri-ke-kanan)
dan benar-benar rata kiri apa pun panjangnya.

- Ruang kanan strip (mini player + tombol label) diukur
  dari lebar teks nyata, bukan tebakan tetap yang
  membuang ±100px; judul tab dapat ruang lebih.
- Lebar tab seragam maks 220, menyusut rata sampai lantai
  92 (turun dari 110) supaya lebih banyak tab muat;
  judul penuh di tooltip hover. Di tab sempit label
  "Privat" dan pin disembunyikan (gembok/tooltip tetap)
  agar isi tidak meluber.
- Overflow: strip scroll horizontal (roda mouse di atas
  strip menggeser), tab aktif digeser masuk tampilan saat
  berpindah/buka tab baru, tombol + selalu terlihat di
  luar area scroll, dan tombol daftar tab (chevron)
  membuka menu semua tab — klik pindah, × tutup, menu
  tetap terbuka saat menutup.
- Jendela sangat sempit (<900) judul mini player
  disembunyikan, kontrol tetap; tombol kanan tidak
  terpotong. Perilaku fitur/data tidak berubah.

## v0.1.0-milestone.5.1.1 — Judul daftar rata kiri

Screenshot pemilik 5.1: judul Riwayat panjang rata kiri
tetapi judul pendek ("(190) YouTube", "YouTube Music")
rata tengah. Penyebab: label judul diberi lebar tetap
dan teks pendek diratakan tengah bawaan. Sekarang semua
judul + baris alamat/detail item Riwayat, Bookmark, dan
Unduhan rata kiri eksplisit apa pun panjangnya; tombol
Hapus/Edit tetap kanan. Pola sama diterapkan ke saran
alamat, daftar pemicu Mode Beku, mini player, dan kartu
izin. Lebar tab kini seragam persis (maks 220, menyusut
rata sampai minimum 110 lalu strip scroll horizontal):
judul panjang terpotong rapi dan tombol tutup selalu di
posisi kanan yang sama, apa pun favicon/label Privat/
indikator audio/beku/pin. Layout drawer 5.1 dan
perilaku fitur tidak berubah.

## v0.1.0-milestone.5.1 — Layout panel diperbaiki

Dari 4 screenshot pemilik milestone 5 ("layout nya masih
kacau"): panel Bookmark/Riwayat/Unduhan berupa kartu raksasa
mulai x±550 dengan kiri kosong, isi menggantung di tengah
vertikal, kolom Cari menyusut jadi "...", dan teks keadaan
kosong terpotong tepi kanan. Akar masalah: panel dibangun
di dalam layout horizontal tanpa kolom vertikal di dalam
kartu, sehingga isi mewarisi baris horizontal sejajar
tengah. Perilaku fitur tidak berubah.

- Panel harian jadi **drawer kanan**: lebar 520 (maks 92%
  lebar jendela sempit), tinggi penuh di bawah toolbar,
  menempel tepi kanan dengan napas 16. Isi vertikal dari
  atas: header judul kiri + Tutup kanan satu baris, kolom
  cari lebar penuh (placeholder terbaca), aksi (Hapus
  semua) satu baris rapi, daftar scroll internal mengisi
  sisa tinggi.
- Item daftar dua baris lebar penuh: judul (font normal,
  terpotong rapi) + Edit/Hapus sejajar kanan, lalu URL
  (+ waktu/hitungan riwayat) baris kedua. Keadaan kosong
  pesan ringkas wrap normal di bawah header, tidak
  terpotong. Unduhan: nama/detail/sumber terpotong rapi,
  tombol aksi membungkus di panel sempit.
- Halaman Tab privat: paragraf justified bercelah diganti
  baris pendek rata tengah lebar maks 560. Quick link tab
  baru membungkus di jendela sempit; kolom cari tab baru
  tidak keluar jendela.
- Pola sama diperbaiki di panel perisai, kartu izin situs,
  kartu element picker (lebar maks persentase jendela, isi
  vertikal, tombol membungkus), saran alamat (lebar dibatasi
  jendela, URL terpotong rapi), dan bar find (lebar
  menyesuaikan jendela sempit).
- Toolbar jendela sempit (<1150): label kanan dipadatkan
  (Privat/Auto/Atur) dan mini player menyempit supaya tab
  + tombol tidak tumpuk/potong.
- Layout Pengaturan 3.1.4 yang disetujui pemilik tidak
  diubah. Tes aritmetika drawer ditambah (1920/1280/800/
  480/320). Tes isolasi privat, jeda unduhan, find, zoom,
  dan saran alamat di laptop pemilik masih pending.

## v0.1.0-milestone.5 — Fitur harian + profil privat

Atas permintaan pemilik, profil privat masuk milestone 5
sekalian (rencana awal 5.1 dibatalkan). Milestone 4.1.1 sudah
terpasang di laptop pemilik dan melaporkan versi terbaru;
log audio tanpa spam, ukuran CPU/RAM Mode Beku, mini player,
dan ukur ulang 10 lagu masih pending.

- **Bookmark** (Ctrl+D / bintang toolbar, terisi bila sudah
  dibookmark, klik lagi membuka edit/hapus): panel daftar +
  pencarian, edit nama, hapus, klik buka tab aktif,
  Ctrl+klik/klik tengah tab baru. Persisten atomik
  `bookmarks.json` di folder data, berkas rusak di-backup +
  log, URL sama tidak dobel, tidak reset saat update.
- **History** (Ctrl+H): judul, alamat, waktu relatif,
  hitungan kunjungan; pencarian, hapus per item, hapus semua
  dengan konfirmasi, klik buka. Hanya navigasi utama berhasil
  http/https; redirect/SPA dobel dalam 30 detik tidak
  menggandakan hitungan; kunjungan ulang memperbarui waktu +
  hitungan; batas 5000 entri, tertua dibuang. Saran alamat
  saat mengetik dari bookmark (bintang) lalu history,
  keyboard atas/bawah + Enter + Esc, menu konteks
  salin/tempel tetap. Toggle persisten "Jangan simpan
  history" di Pengaturan > Umum: tidak mencatat dan saran
  history mati, bookmark tetap.
- **Download manager** (Ctrl+J / tombol Unduhan dengan
  indikator aktif): progres %, ukuran terunduh/total,
  kecepatan, sisa waktu berlabel perkiraan, jeda/lanjut/
  batal lewat ICoreWebView2DownloadOperation (kegagalan
  dicatat log, tidak diam), buka berkas, buka folder, hapus
  dari daftar, riwayat persisten `downloads.json` (maks 200,
  nama sumber tujuan ukuran status waktu). Selesai/gagal/
  batal satu baris log; nama bentrok tidak menimpa diam-diam;
  Mode Beku membiarkan unduhan berjalan selesai.
- **Find in page** (Ctrl+F): bar cari kompak, Enter berikut,
  Shift+Enter sebelumnya, hitungan "3/12" / "tidak ditemukan",
  Esc tutup + fokus halaman, toolbar tampil selama terbuka.
  API Find native WebView2 (ICoreWebView2_28) utama; bila
  runtime tidak mendukung, cadangan JS window.find +
  hitungan teks dokumen utama (iframe tidak ikut, indeks
  aktif tidak diketahui) dan kegagalan native dicatat log.
- **Zoom** Ctrl+Plus/Ctrl+Minus/Ctrl+0 dari shell dan halaman
  (AcceleratorKeyPressed), langkah
  25/33/50/67/75/80/90/100/110/125/150/175/200/250/300/400/
  500%, indikator persen toolbar klik = reset 100%,
  tersimpan per host persisten, diterapkan saat navigasi ke
  host itu, tab baru/Pengaturan 100%, Ctrl+roda mouse ikut
  tercatat. ZoomFactor controller WebView2.
- **Profil privat** (Ctrl+Shift+N / tombol Tab privat):
  isolasi InPrivate resmi WebView2
  (CreateCoreWebView2ControllerWithOptions +
  IsInPrivateModeEnabled, profil "yukisurf-private"); semua
  tab privat satu sesi berbagi profil privat, terpisah dari
  profil biasa, dibersihkan WebView2 saat tab privat
  terakhir ditutup. Indikator kunci + label Privat, halaman
  tab baru privat menjelaskan batas jujur. Tidak dicatat:
  history, saran dari kunjungan privat, session restore,
  zoom per-host persisten, izin "selalu" persisten (sesi
  privat saja), alamat sumber unduhan (unduhan privat hanya
  tampil sesi berjalan, tidak masuk downloads.json),
  URL/judul di log (disamarkan "tab privat"), whitelist/
  element picker dinonaktifkan di tab privat agar host tidak
  tersimpan. Yang tetap tersimpan hanya tindakan sadar:
  bookmark eksplisit Ctrl+D/bintang dan berkas unduhan di
  folder unduhan. Situs dan penyedia jaringan tetap melihat
  kunjungan. NewWindowRequested mewarisi sifat privat.
  Adblock/scriptlet/Mode Beku/mini player/toolbar sembunyi/
  find/zoom sesi tetap bekerja di tab privat.
- Panel bookmark/riwayat/unduhan kompak Yukino Glass, daftar
  scroll internal, toolbar tampil selama panel terbuka, Esc
  menutup, shortcut di Pengaturan > Umum. Config lama terbaca
  (field baru serde default), pengaturan/sesi/toggle lama
  tidak reset.

## v0.1.0-milestone.4.1.1 — Redam kedip deteksi audio Mode Beku

Dari log perangkat pemilik 2026-12-27 (tab YouTube video
biasa): pasangan "Audio berhenti ... masa tenggang 60 detik"
lalu "Tab audio terdeteksi ... dikecualikan" berulang
belasan kali, kadang pada detik yang sama, sebelum dan selama
Mode Beku. Toolbar sembunyi 4.1 terverifikasi sempurna oleh
pemilik ("bisa dan jalan sempurna"). Mode Beku terbukti di log
yang sama: Normal->Beku Ringan pemicu
VALORANT-Win64-Shipping.exe, tab latar beku (TrySuspend
berhasil), tombol media 3 terdaftar, Ringan->Penuh prioritas
shell Idle+EcoQoS + WebView2 8/8 Below Normal+EcoQoS,
pekerjaan latar ditunda, Penuh->Ringan prioritas pulih
Normal 8/8. Ukuran CPU/RAM, mini player, dan launcher Riot
belum dilaporkan; ukur ulang 10 lagu pending; fitur harian
tetap milestone 5.

- **Akar penyebab**: event IsDocumentPlayingAudioChanged dan
  polling shell tiap detik sama-sama menulis state audio tab
  langsung tanpa debounce, jadi osilasi nilai mentah
  WebView2 (buffering/pause singkat) langsung jadi transisi,
  dua baris log, dan reset masa tenggang.
- **Debounce asimetris per tab** (`freeze::AudioDebounce`,
  logika murni teruji): audio mulai diakui segera (tab yang
  mungkin memutar audio tidak pernah dibekukan), berhenti
  hanya diakui setelah nilai "tidak audio" stabil 3 detik
  tanpa disela. Semua sumber (event + polling) masuk lewat
  pintu yang sama; polling mengumpan semua hasil bacaan
  supaya berhenti stabil terkonfirmasi/dibatalkan.
- **Masa tenggang** dihitung dari awal senyap yang tidak
  terputus, tidak di-reset kedip singkat. Tab audio tetap
  tidak pernah dibekukan selama audio nyata + tenggang;
  tab yang benar-benar berhenti melewati tenggang tetap
  boleh beku.
- **Log anti-spam**: hanya transisi stabil yang dicatat,
  satu baris per transisi nyata; kedip yang diredam
  diringkas sebagai hitungan pada baris berhenti stabil.
  Ikon audio tab dan mini player mengikuti state stabil,
  tidak berkedip hilang/muncul.
- Navigasi ke dokumen baru tetap me-reset keadaan audio dan
  memulai masa tenggang seperti sebelumnya.

## v0.1.0-milestone.4.1 — Toolbar sembunyi otomatis

Diminta pemilik 2026-12-27 supaya tampilan lebih bersih saat
di website; pilihan pemilik: "toolbar atas sembunyi otomatis,
hover muncul". Milestone 4 Mode Beku sudah terbit; tes Mode
Beku terukur dan ukur ulang 10 lagu masih pending. Fitur
harian tetap milestone 5.

- **Sembunyi otomatis**: saat tab website aktif, tab strip +
  nav/address bar + mini player + tombol Log/Pengaturan/Mode
  Beku hilang dan website memakai seluruh jendela di bawah
  title bar. Muncul/hilang instan tanpa animasi geser —
  panel egui dan HWND anak WebView2 beda airspace, animasi
  berarti me-resize bounds halaman tiap frame (reflow/
  berkedip); instan bersih lebih aman.
- **Muncul lagi** saat mouse menyentuh zona tepi atas 6px
  (jeda 120ms supaya lintasan ke title bar tidak memicu;
  posisi kursor dibaca Windows read-only karena mouse di
  atas WebView2 tidak sampai ke egui, dan hanya saat jendela
  YukiSurf di depan), Ctrl+L, Ctrl+T, pindah tab
  (Ctrl+Tab/Ctrl+1..9), panel Pengaturan/Log/perisai/izin/
  picker terbuka, address bar sedang diedit, atau menu
  konteks terbuka. Sembunyi lagi 1,2 detik setelah mouse
  meninggalkan toolbar dan tenggang shortcut (1,6 detik)
  habis; hysteresis mencegah kedip di perbatasan. Drag
  title bar tidak menyembunyikan toolbar.
- **Kontrol**: toggle persisten di Pengaturan > Umum dan
  tombol cepat Auto-sembunyi di toolbar. Bawaan menyala,
  termasuk config lama tanpa field ini, sesuai permintaan
  pemilik; pilihan mati tersimpan dan dihormati.
  Ctrl+Shift+H mengunci toolbar tetap tampil / kembali
  otomatis (sesi ini saja, bekerja dari halaman saat toolbar
  sembunyi), tercantum di daftar shortcut Umum. Toggle dan
  kunci dicatat di log; hover rutin tidak (anti spam).
- Halaman tab baru dan Pengaturan selalu menampilkan
  toolbar. Perubahan bounds karena toolbar tidak
  membangunkan tab beku Mode Beku; mini player berfungsi
  saat toolbar muncul dan tombol media keyboard tetap jalan
  saat toolbar sembunyi. Pengaturan/sesi/toggle lain tidak
  reset, config lama terbaca.

## v0.1.0-milestone.4 — Mode Beku + tab tidur + mini player

Disetujui pemilik 2026-12-27 termasuk mini player sekalian di
milestone ini. Fitur harian (bookmark, history, download
manager, find in page, zoom, profil privat) geser ke
milestone 5 dan dicatat eksplisit di ROADMAP. Layout
Pengaturan 3.1.4 disetujui pemilik ("okay sudah bagus").
Ukur ulang 10 lagu yang sama masih pending.

- **Mode Beku hybrid tiga keadaan**: Normal / Beku Ringan
  (pemicu berjalan tapi pengguna di YukiSurf: tab latar beku,
  tab aktif normal) / Beku Penuh (pemicu jadi jendela depan:
  semua tab tanpa audio beku). Pemicu preset Valorant hanya
  proses game `VALORANT-Win64-Shipping.exe` (bukan launcher
  Riot), AutoCAD `acad.exe`, Revit `Revit.exe`; daftar bisa
  diedit pengguna dengan validasi dan persisten. Deteksi
  jendela depan + proses berjalan read-only, polling 1 detik.
- **Pembekuan tab**: `TrySuspend` + target memori rendah,
  ikon salju di tab beku, bangun satu-satu saat diklik,
  alt-tab ke tab aktif, navigasi, atau audio — bukan
  serentak. Kegagalan TrySuspend dicatat spesifik di log dan
  dicoba lagi paling cepat 30 detik kemudian.
- **Pengecualian musik web mana pun**: deteksi audio
  sungguhan `IsDocumentPlayingAudio` (event + polling),
  masa tenggang 60 detik setelah audio berhenti (bisa
  diatur 0-300), tanda manual "jangan bekukan" per tab
  (klik kanan tab atau kategori Mode Beku, persisten di
  sesi). Tab audio/ditandai tidak pernah dibekukan.
- **Prioritas**: Beku Penuh menurunkan shell ke Idle +
  EcoQoS dan pohon proses WebView2 milik YukiSurf sendiri
  ke Below Normal + EcoQoS (tab musik tidak Idle agar audio
  tidak patah-patah); pulih Normal saat bangun dan saat
  aplikasi ditutup. Hanya proses YukiSurf sendiri yang
  diubah; proses Valorant/pemicu tidak disentuh sama sekali
  (keamanan Vanguard). Setiap perubahan/kegagalan dicatat.
- **Pekerjaan latar ditunda** selama Beku Penuh: pembaruan
  otomatis daftar filter dan cek pembaruan aplikasi tidak
  jalan sampai bangun. Unduhan yang sudah berjalan
  dibiarkan selesai (batas WebView2, dinyatakan jujur).
- **Kontrol**: tombol Mode Beku di toolbar (klik berputar
  Otomatis/Paksa Beku/Paksa Bangun, status keadaan terlihat)
  dan kategori Mode Beku baru di sidebar Pengaturan: toggle,
  daftar pemicu edit, masa tenggang, tab tidur, status live
  (keadaan, pemicu aktif, tab beku, tab musik, tombol media,
  prioritas), log Mode Beku live salin/bersihkan. Layout
  3.1.4 dipertahankan (tinggi penuh, napas kiri).
- **Tab tidur umum**: tab latar tidak disentuh 15 menit
  (bisa 5/15/30 menit/mati) dibekukan kecuali audio,
  ditandai, atau aktif; bangun saat diklik.
- **Mini player** di tab strip saat ada tab musik: judul
  lagu/tab, prev/play-pause/next, klik judul melompat ke
  tab musik. Kontrol lewat elemen media dan tombol halaman
  yang dikenal (YouTube/YouTube Music/Spotify + label umum,
  hanya dalam konteks media); tombol yang tidak terdeteksi
  nonaktif dengan keterangan, tidak pura-pura bisa. Hasil
  tiap aksi dicatat di log.
- **Tombol media keyboard** (play/pause/next/prev)
  mengendalikan tab musik hanya selama Mode Beku aktif,
  lewat RegisterHotKey di thread sendiri; dilepas saat
  bangun supaya kembali ke aplikasi lain. Bila tombol sudah
  dipakai aplikasi lain, kegagalannya dicatat jujur.
- Semua transisi keadaan, pembekuan/pembangunan tab,
  perubahan prioritas, dan penundaan pekerjaan latar masuk
  log diagnostik live dengan alasan. Pengaturan, sesi,
  whitelist, dan toggle adblock tidak ter-reset; config lama
  terbaca dengan bawaan Mode Beku menyala.
- Batas verifikasi: logika keadaan/pengecualian/tab tidur/
  pemicu/mini player teruji unit di Linux; TrySuspend,
  deteksi audio, prioritas/EcoQoS, dan tombol media asli
  hanya terkompilasi untuk Windows dan menunggu tes terukur
  di laptop pemilik.

## v0.1.0-milestone.3.1.4 — Poles napas layout Pengaturan

- **Hasil uji pemilik 3.1.3**: "bagus tapi bagian kiri terlalu
  mepet" — screenshot kategori Umum fullscreen: sidebar + isi
  sudah setinggi penuh dan ringkasan adblock di dasar sidebar,
  tetapi sidebar rapat ke tepi jendela, tombol kategori hampir
  selebar kartu, kolom kiri lebih sempit dibanding panel log,
  dan daftar shortcut satu kolom longgar di separuh bawah
  kartu. Log di screenshot menunjukkan 3.1.3 sudah versi
  terbaru, adblock aktif 919.304 aturan/270 scriptlet.
- **Napas ditambah konsisten semua kategori**: padding tepi
  halaman 16->24 (kiri/kanan seimbang), sidebar 196->224,
  celah antar kolom 12->16, padding dalam kartu 16->20,
  supaya tombol kategori, ringkasan adblock, teks, dan
  kontrol tidak mepet tepi kartu. Tabel filter tetap kolom
  terkunci sejajar dan tidak kepotong.
- **Kolom seimbang**: Umum dan Pembaruan 45:55 (sebelumnya
  Umum 42:58); panel log tetap lega untuk baris panjang.
- **Umum lebih padat**: daftar shortcut grid dua kolom dengan
  kolom tombol terkunci 96px sejajar (kartu sempit <380px
  kembali satu kolom); kalimat "Pengaturan tersimpan otomatis
  dan tidak ter-reset saat aplikasi diperbarui" sekarang wrap
  normal tanpa renggang aneh.
- Tinggi penuh 3.1.3 dipertahankan persis; jendela
  sempit/pendek tetap benar, kontrol tidak diregangkan.
  Perilaku adblock/updater/izin tidak berubah; pengaturan,
  sesi, whitelist, dan toggle daftar tidak ter-reset.

## v0.1.0-milestone.3.1.3 — Layout Pengaturan setinggi penuh

- **Hasil uji pemilik 3.1.2**: terpasang di laptop, updater
  melaporkan sudah versi terbaru dan cek otomatis jalan;
  keluhan: "terlalu banyak ruang kosong" — screenshot kategori
  Pembaruan fullscreen menunjukkan sidebar dan kartu isi hanya
  di atas, lebih dari separuh bawah jendela kosong. Lebar sudah
  penuh, tinggi tidak dipakai.
- **Perbaikan**: sidebar dan area isi sekarang mengisi seluruh
  tinggi tersedia di bawah toolbar di kategori mana pun.
  Sidebar setinggi penuh dengan ringkasan adblock nyata di
  dasarnya (status, jumlah aturan, diblokir sesi ini, scriptlet;
  tanpa nomor versi).
- **Kategori jarang isi ditata ulang**: Pembaruan dua kolom
  (kontrol + catatan rilis mengembang di kiri, Log pembaruan
  setinggi penuh di kanan); Umum dua kolom (mesin pencari +
  sesi/tampilan/shortcut di kiri, log diagnostik mengembang di
  kanan); Data grid kartu info 2x2 setinggi penuh; Izin situs
  panel penuh dengan daftar scroll internal. Adblock tetap
  padat dengan scroll internal setinggi penuh.
- Jendela sempit/pendek: kategori baris di atas, isi satu kolom
  mengisi tinggi, log tetap mengembang; scroll hanya bila isi
  memang melebihi tinggi. Kontrol tidak diregangkan — yang
  mengembang panel/log/catatan.
- Perilaku adblock/updater/izin tidak berubah; pengaturan,
  sesi, whitelist, dan toggle daftar pemilik tidak ter-reset.

## v0.1.0-milestone.3.1.2 — Layout Pengaturan sidebar kategori

- **Hasil uji pemilik 3.1.1**: 13 daftar aktif semua (919.304
  aturan, scriptlet 270 sumber daya, 1.636 request diblokir
  dalam sesi) — perbaikan validasi newline terbukti.
- **Bug layout (screenshot pemilik)**: halaman Pengaturan hanya
  memakai separuh kiri jendela (kartu dikunci lebar 520),
  separuh kanan kosong; teks kepotong di tepi area scroll dan
  baris log tampak rapat/tumpang tindih.
- **Layout baru Pilihan B** (dipilih pemilik dari tiga pilihan):
  sidebar kategori tetap di kiri (Umum, Adblock, Izin situs,
  Pembaruan, Data) dengan sorotan aksen ice-blue, isi kanan
  memakai sisa lebar penuh dan scroll sendiri; jendela sempit
  kategori jadi baris tombol di atas, isi satu kolom.
- **Adblock**: daftar filter + sumber scriptlet jadi tabel lebar
  kolom terkunci sejajar (toggle | nama | status | jumlah |
  tanggal), nama panjang AdGuard tidak kepotong; kontrol
  pembaruan/privasi dan aturan kustom berdampingan dua kolom di
  kartu lebar; izin situs pindah ke kategorinya sendiri.
- **Teks**: jarak baris log diperlega, label log wrap eksplisit,
  area scroll tidak menyusut (auto_shrink mati).
- Perilaku adblock/updater/izin tidak berubah; pengaturan,
  sesi, whitelist, dan toggle daftar pemilik tidak ter-reset.

## v0.1.0-milestone.3.1.1 — Perbaikan validasi unduhan daftar filter

- **Bug (dilaporkan pemilik dari laptop, milestone 3.1)**: tiga
  daftar gagal diunduh dengan status "gagal: isi unduhan tidak
  tampak seperti daftar filter" — Adblock Warning Removal
  (anti-adblock), AdGuard Base, AdGuard Tracking Protection —
  padahal 10 daftar lain aktif (226.485 aturan) dan scriptlet 270
  sumber daya. Akar masalah: ketiga berkas resmi itu tidak
  diakhiri newline (antiadblockfilters.txt berakhir komentar
  penutup; daftar AdGuard CRLF dengan baris terakhir tanpa
  newline), dan validasi anti-terpotong lama menolak teks yang
  tidak berakhir `\n`.
- **Perbaikan**: validasi tidak lagi mewajibkan newline akhir.
  Penggantinya: header daftar (`[Adblock Plus…]`/`! Title:`/
  `! Checksum:`) di 40 baris pertama, minimal 10 aturan, dan
  baris terakhir utuh (komentar penutup atau aturan yang lolos
  parse mesin), di samping pemeriksaan content-length yang sudah
  ada. Halaman HTML/error, JSON error, dan unduhan yang
  benar-benar terpotong di tengah aturan tetap ditolak.
- **Log spesifik**: penolakan unduhan kini mencatat alasan persis
  + ukuran byte (juga untuk sumber scriptlet/redirect), supaya
  kegagalan berikutnya bisa didiagnosis dari log. Unduhan biner
  redirect kini ikut memeriksa content-length.
- Uji: fixture ketiga daftar (tanpa newline akhir, CRLF) diterima,
  fixture HTML/terpotong ditolak, dan unduhan sungguhan ketiga URL
  resmi lolos validasi.

## v0.1.0-milestone.3.1 — Tutup modul adblock + penguatan maksimal

- **Element picker**: tombol "Sembunyikan elemen" di panel perisai;
  hover menyorot, klik menyembunyikan sebagai pratinjau, Simpan/
  Batal di panel, Esc membatalkan. Aturan `host##selector` dengan
  selector stabil (id/class bermakna, token acak dihindari)
  tersimpan persisten dan bisa dihapus di Pengaturan > Adblock.
- **Aturan kustom**: editor di Pengaturan > Adblock dengan
  validasi mesin adblock; penolakan tampil + tercatat di log,
  tidak diam-diam. Aktif/nonaktif/hapus berlaku langsung tanpa
  restart, persisten melewati update, tanpa izin tepercaya.
- **Auto-update daftar filter + scriptlet** bila >24 jam, di latar
  belakang (mesin lama tetap jalan), toggle persisten, status
  pembaruan terakhir tampil, gagal unduh mempertahankan salinan
  lama + tercatat. Tombol manual tetap ada.
- **Izin situs per situs**: kamera/mikrofon/lokasi/notifikasi/dll.
  ditanyakan lewat panel (Izinkan sekali / Selalu izinkan / Tolak
  / Selalu tolak) dengan deferral WebView2; tanpa jawaban 60 detik
  ditolak otomatis + tercatat. Keputusan "selalu" persisten per
  host dan bisa dicabut di Pengaturan.
- **Log request diblokir dirapikan**: baris berulang (mis.
  `api/stats/qoe` tiap 10 detik) digabung satu baris hitungan ×N.
- **$redirect**: script iklan yang diblokir diganti sumber daya
  jinak uBlock Origin (noop.js, google-ima.js, fuckadblock, 1x1
  gif, dst.; manifest + berkas web_accessible_resources diunduh
  dari sumber resmi, tidak dibundel), bukan respons kosong.
- **Filter prosedural penuh**: `:has-text`, `:matches-attr`,
  `:matches-css(-before/-after)`, `:matches-path`,
  `:min-text-length`, `:upward`, `:xpath`, dan aksi
  remove/remove-attr/remove-class/style diterapkan mesin JS
  terjaga host, anti-dobel, MutationObserver ter-throttle.
- **Daftar tambahan + toggle per daftar**: uBlock Annoyances +
  Cookie Notices dan Adblock Warning Removal menyala bawaan;
  AdGuard Base + Tracking Protection tersedia tapi bawaan mati
  (agresif/tumpang tindih). Semua daftar bisa dimatikan/dinyalakan
  persisten, berlaku tanpa restart, diunduh dari sumber resmi,
  atribusi tampil. Izin scriptlet tepercaya tetap hanya daftar uBO.
- **Lapisan privasi**: tracking prevention ketat WebView2
  (bawaan menyala), pembersihan parameter pelacak URL (utm_*,
  fbclid, gclid, dst.; bawaan menyala), dan opsi jangan kirim
  cookie pihak ketiga (bawaan mati karena bisa merusak login
  embed; WebView2 tidak menyediakan pemblokiran penyimpanan
  cookie, jadi header Cookie pihak ketiga yang dibuang). Situs
  whitelist bebas dari pembersihan parameter/cookie.
- **CNAME uncloaking ditunda eksplisit** (latensi/privasi DNS);
  Mode Beku tetap milestone 4. Konteks uji pemilik milestone 3:
  YouTube 4/10, YouTube Music 3/10, Spotify 3/10 kena iklan lawan
  Brave 2/10; ukur ulang dengan 10 lagu yang sama.

Update dari milestone 3 cukup dua klik di Pengaturan > Pembaruan.
Lihat ROADMAP.md.

## v0.1.0-milestone.3 — Scriptlet anti-iklan

- Aturan scriptlet `##+js(...)` dari daftar filter sekarang benar-
  benar diterapkan, bukan lagi terabaikan. Scriptlet disuntik sejak
  dokumen dibuat sesuai host sebelum player membaca respons,
  termasuk aturan YouTube/YouTube Music seperti `json-prune` dan
  `set-constant` untuk `adPlacements`, `playerAds`, dan `adSlots`.
  Script lama dicabut tiap navigasi dokumen utama; toggle global
  dan whitelist per situs mematikan injeksi; rute SPA tidak
  disuntik ulang agar tidak dobel.
- Sumber daya scriptlet resmi uBlock Origin (GPL-3.0) dan Brave
  adblock-resources (MPL-2.0) diunduh dari sumbernya saat pertama
  jalan ke folder data `filters/scriptlets/`, tidak dibundel di
  repo/rilis. Status, jumlah sumber daya, dan atribusi tampil di
  Pengaturan > Adblock sejajar daftar filter; tombol
  "Perbarui daftar filter" ikut memperbaruinya. Gagal unduh
  tercatat dan bisa dicoba lagi; adblock jaringan/kosmetik tetap
  jalan, memakai salinan lama bila tersedia.
- Scriptlet tepercaya hanya diizinkan untuk empat daftar uBlock
  Origin, bukan semua daftar. Cache kompilasi mesin batal sendiri
  bila daftar atau sumber daya scriptlet berubah.
- Diagnostik: log mencatat jumlah dan nama scriptlet yang
  diterapkan per halaman, panel perisai menampilkan status
  scriptlet halaman aktif, dan Pengaturan menampilkan status
  sumber dayanya.
- Konteks uji pemilik: pada milestone 2.1, 7 dari 10 lagu YouTube
  Music kena iklan di YukiSurf lawan 2 dari 10 di Brave. Milestone
  ini menargetkan mendekati angka Brave pada 10 lagu yang sama,
  tetapi iklan YouTube first-party tetap kucing-kucingan dan tidak
  dijanjikan bebas 100% selamanya.
- Element picker, aturan kustom pengguna, auto-update terjadwal,
  dan izin per situs tetap tertunda eksplisit ke milestone 3.1;
  Mode Beku tetap milestone 4.

Update dari milestone 2.1 cukup dua klik di Pengaturan >
Pembaruan. Lihat ROADMAP.md.

## v0.1.0-milestone.2.1 — Perbaikan copy-paste

- Bug: copy-paste di address bar tidak bisa (harus mencari lewat
  kolom pencarian situs), dan tombol "Salin log" tidak benar-benar
  menyalin. Akar masalah: eframe dibangun tanpa feature
  `clipboard`, sehingga hanya clipboard internal aplikasi yang
  bekerja — tempelan dari aplikasi lain kosong dan salinan tidak
  pernah sampai ke clipboard Windows.
- Perbaikan: feature `clipboard` diaktifkan (Ctrl+V/Ctrl+C/Ctrl+X/
  Ctrl+A berfungsi di address bar dan kolom pencarian tab baru,
  tempelan mengganti seleksi dan kursor berhenti di akhir
  tempelan); tombol "Salin log" (diagnostik, pembaruan, request
  diblokir) memakai clipboard native Windows dengan jalur
  cadangan, dan sukses/gagalnya tercatat di log.
- Menu klik-kanan di address bar: Tempel, Salin, Potong, Pilih
  semua.

Update dari milestone 2 cukup dua klik di Pengaturan >
Pembaruan. Lihat ROADMAP.md.

## v0.1.0-milestone.2 — Adblock inti

- Mesin adblock-rust (yang dipakai Brave): request iklan/tracker
  diblokir sebelum dimuat, aturan pengecualian dan opsi
  $third-party/$domain/tipe dihormati, parameter pelacak dibuang
  ($removeparam). Dokumen utama yang kamu buka tidak pernah
  diblokir.
- Cosmetic filtering: elemen iklan disembunyikan lewat CSS sejak
  dokumen dibuat, termasuk selector generik untuk class/id yang
  ada di halaman; tetap bekerja di situs SPA.
- Delapan daftar filter (uBlock filters/privacy/badware/quick
  fixes, EasyList, EasyPrivacy, Fanboy Annoyance termasuk
  anti-cookie, ABPindo Indonesia) diunduh dari sumber resminya
  saat pertama jalan ke folder data, tidak dibundel karena
  lisensinya. Status per daftar, jumlah aturan, dan tombol
  "Perbarui daftar filter" ada di Pengaturan > Adblock, lengkap
  atribusi lisensinya. Gagal unduh tercatat jelas dan browser
  tetap jalan; salinan lama tetap dipakai bila ada.
- Perisai di toolbar menunjukkan jumlah request diblokir di
  halaman ini; klik untuk status situs dan toggle adblock per
  situs (whitelist tersimpan, berlaku setelah muat ulang).
  Toggle global dan log request diblokir live (bisa disalin/
  dibersihkan) ada di Pengaturan.
- Jujur soal batas: iklan first-party seperti Spotify/YouTube
  adalah kucing-kucingan, tanpa jaminan 100%. Scriptlet,
  element picker, dan aturan kustom menyusul di milestone 3.

Update dari milestone 1.1 cukup dua klik di Pengaturan >
Pembaruan. Lihat ROADMAP.md.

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
