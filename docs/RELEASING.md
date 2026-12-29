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
   `YukiSurf-v<versi>-windows-x64.zip` (zip berisi tepat satu
   berkas itu), buat berkas `.sha256` untuk zip dan untuk exe
   lepas di `dist/`.
4. Buat `YukiSurf.ps1` offline (exe tertanam) dari template
   launcher `tools/yukisurf_ps1_template.ps1` — jangan edit
   `.ps1` hasil generate atau payload-nya manual:

   ```sh
   python3 tools/make_offline_ps1.py <versi> dist/YukiSurf-v<versi>-windows-x64.zip dist/YukiSurf.exe dist/YukiSurf.ps1
   cd dist && sha256sum YukiSurf.ps1 > YukiSurf.ps1.sha256
   ```

   Launcher 1.1.1 (1.1.0 dari agen lain diaudit Shota, lubang
   downgrade `-Upgrade` diperbaiki): perilaku bawaan pasang
   sekali ke `%LOCALAPPDATA%\Programs\YukiSurf` lalu jalankan exe
   terpasang apa adanya; sesudah pasang pertama pengguna hanya
   update dari dalam YukiSurf (updater dua klik) dan script lama
   tidak menurunkan versi. Mode `-VerifyOnly`/`-SelfTest`/`-Info`/
   `-Repair`/`-Upgrade`/`-RestoreBackup`/shortcut/`-Uninstall`
   ada di `Get-Help .\YukiSurf.ps1 -Examples`.
5. Buat GitHub Release dengan tag `v<versi>` (prerelease untuk
   milestone yang belum lengkap; v0.1.0 adalah rilis penuh
   terkunci 2026-12-30 setelah tes gerbang installer/default/
   uninstall-simpan-data/popup lolos di laptop pemilik, jadi
   publish-nya BUKAN prerelease), unggah zip + `.sha256` +
   `YukiSurf.exe` + `YukiSurf.exe.sha256` (boleh sekalian
   `YukiSurf.ps1` + `.sha256`; CI akan menimpanya `--clobber`
   dengan hasil build CI), tulis catatan rilis berbahasa
   Indonesia: isi, cara menjalankan, dan batas kemampuan apa
   adanya. Perbarui README/HANDOFF/ROADMAP/CHANGELOG.
6. Installer Inno Setup (`installer/YukiSurf.iss`, milestone 6)
   dikompilasi CI di setiap push. CI juga membuat
   `YukiSurf.ps1` dari exe hasil build CI (staging `YukiSurf.exe`,
   zip berisi tepat berkas itu, generator di atas; versi dari tag
   tanpa `v`, fallback non-tag `0.1.0`), menulis
   `YukiSurf.ps1.sha256` format `<hash>  YukiSurf.ps1`, menguji
   `pwsh -NoProfile -File dist/YukiSurf.ps1 -VerifyOnly` dan
   `-SelfTest` di Windows CI (gagal bila exit bukan 0), dan
   mengunggah artifact ps1 + sha. Pada push tag `v*` CI
   mengunggah `YukiSurf-Setup-v<versi>.exe` + `.sha256` dan
   `YukiSurf.ps1` + `.sha256` ke rilis tag itu (menunggu rilis
   manual dibuat, `--clobber`), sehingga rilis berisi 8 aset:
   Setup, zip, exe lepas, `YukiSurf.ps1`, masing-masing
   `.sha256`. Payload ps1 CI berasal dari exe build CI, jadi
   hash-nya bisa beda dari exe manual; updater tetap mengonsumsi
   aset `YukiSurf.exe` manual. Kompilasi installer lokal di
   Windows: `ISCC.exe installer\YukiSurf.iss` (memakai
   `dist\YukiSurf.exe`). Binary belum ditandatangani kode, jadi
   Windows SmartScreen mungkin memberi peringatan.
