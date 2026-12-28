# Rilis YukiSurf

Rilis dibuat per versi di GitHub Releases. Binary Windows
dikompilasi di mesin Linux pengembang dengan cross-compile (target
MSVC yang sama seperti CI), lalu diunggah sebagai aset rilis. CI
GitHub tetap jalan sebagai verifikasi di Windows asli, bukan jalur
distribusi utama.

## Langkah

1. Pastikan `cargo fmt --check`, clippy (termasuk target Windows),
   dan `cargo test` lolos.
2. Cross-compile dari Linux:

   ```sh
   cargo xwin build --release --target x86_64-pc-windows-msvc
   ```

   Persiapan sekali saja: `rustup target add x86_64-pc-windows-msvc`,
   pasang `cargo-xwin` dan `llvm` (untuk `llvm-rc`, penyematan ikon).
   Unduhan Windows SDK/CRT pertama kali besar; build berikutnya
   incremental dan cepat.
3. Kemas `yukisurf.exe` sebagai `YukiSurf.exe` dalam
   `YukiSurf-v<versi>-windows-x64.zip`, buat berkas `.sha256` untuk
   zip dan untuk exe lepas di `dist/`.
4. Buat GitHub Release dengan tag `v<versi>` (prerelease untuk
   milestone yang belum lengkap), unggah zip + `.sha256` +
   `YukiSurf.exe` + `YukiSurf.exe.sha256`, tulis catatan rilis
   berbahasa Indonesia: isi, cara menjalankan, dan batas kemampuan
   apa adanya. Perbarui README/HANDOFF/ROADMAP/CHANGELOG.
5. Installer Inno Setup (`installer/YukiSurf.iss`, milestone 6)
   dikompilasi CI di setiap push; pada push tag `v*` CI mengunggah
   `YukiSurf-Setup-v<versi>.exe` + `.sha256` ke rilis tag itu
   (menunggu rilis manual dibuat, `--clobber`), sehingga rilis
   berisi 6 aset: Setup, zip, exe lepas, masing-masing `.sha256`.
   Kompilasi lokal di Windows: `ISCC.exe installer\YukiSurf.iss`
   (memakai `dist\YukiSurf.exe`). Binary belum ditandatangani
   kode, jadi Windows SmartScreen mungkin memberi peringatan.
