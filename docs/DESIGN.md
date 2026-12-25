# Desain — Tema Yukino Glass (adaptasi YukiSurf)

Tema UI resmi pemilik, ditetapkan 2026-12-17, dipakai semua program
ber-UI untuknya kecuali diminta lain. Ini adaptasi desktop/browser;
spesifikasi asal ada di berkas tema pemilik.

- Latar `#0B1220`, aksen ice-blue `#7FD4FF`, teks `#F5F9FF`, teks
  sekunder `#A9BCD6`, peringatan merah lembut `#FF9E9E`.
  **Tanpa aksen hijau.**
- Kartu kaca navy semi-transparan, border ice-blue tipis, sudut
  membulat 20, tanpa bayangan. Tombol kaca sudut membulat, keadaan
  aktif lebih terang dengan glow ice-blue.
- Aksen snowflake secukupnya (digambar manual; font bawaan egui
  tidak punya glyph snowflake).
- **Tanpa nomor versi di UI. Tanpa sebutan bahasa
  pemrograman/teknologi di UI utama.**
- Daftar/log panjang collapsible, tertutup bawaan, state diingat.
- Layout ringkas tanpa ruang terbuang: toolbar browser padat,
  grid untuk tautan cepat/pengaturan, bukan daftar satu kolom
  longgar.
- Label jujur: perkiraan disebut perkiraan, batas kemampuan
  dinyatakan apa adanya (mis. izin ditolak bawaan, komponen web
  belum ditemukan).
- Ikon aplikasi: navy + huruf Y ice-blue + snowflake, dibuat
  programatis oleh `tools/make_icon.py`.
