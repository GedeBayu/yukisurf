<#
.SYNOPSIS
    YukiSurf __VERSION__ - satu berkas PowerShell, offline, exe tertanam.
    Launcher 1.1.1: instalasi aman, verifikasi, repair/upgrade eksplisit,
    shortcut, uninstall, dan diagnostik, tanpa mengubah exe tertanam.

.DESCRIPTION
    Berkas ini memuat YukiSurf.exe __VERSION__ di dalamnya (zip
    terkompresi, dikodekan base64). Perilaku bawaan sama seperti versi
    sebelumnya:

      * Jalan pertama: exe dikeluarkan ke
        %LOCALAPPDATA%\Programs\YukiSurf\YukiSurf.exe, sidik jari SHA-256
        payload zip dan exe diverifikasi sebelum dan sesudah ditulis,
        lalu YukiSurf dijalankan.
      * Jalan berikutnya: exe yang sudah ada langsung dijalankan dan tidak
        pernah ditimpa otomatis, jadi versi yang sudah diperbarui lewat
        updater dua klik di dalam YukiSurf tidak diturunkan oleh script ini.
      * Pengecualian satu-satunya: bila exe terpasang jelas rusak (kosong
        atau bukan berkas PE/Windows yang valid), script memperbaikinya
        dari payload tertanam dan membuat cadangan terlebih dahulu.

    Tidak butuh internet, tidak butuh admin, tidak mengubah registry.
    Data YukiSurf tetap di %LOCALAPPDATA%\YukiSurf seperti biasa.

    Mode tambahan (semuanya eksplisit, tidak mengubah perilaku bawaan):
      -VerifyOnly     verifikasi payload tertanam saja, tanpa memasang
                      atau menjalankan apa pun.
      -Info           tampilkan status terpasang sebagai objek PowerShell.
      -SelfTest       uji payload, pengutipan argumen, dan perbandingan
                      versi, tanpa memasang atau menjalankan apa pun.
      -InstallOnly    pasang/perbaiki bila perlu, tetapi jangan jalankan.
      -Upgrade        ganti exe terpasang dengan versi tertanam hanya
                      bila penanda versi terpasang terbukti lebih lama.
                      Bila penanda sama/lebih baru atau tidak dikenal
                      (exe bisa hasil updater dua klik), penggantian
                      ditolak agar versi tidak turun. Cadangan dibuat;
                      lihat -RestoreBackup.
      -Repair         pasang ulang exe tertanam (alias perilaku
                      -ForceReinstall), dengan cadangan.
      -RestoreBackup  tukar exe terpasang dengan cadangan terakhir.
      -CreateShortcut buat shortcut Desktop dan Start Menu (pilih lokasi
                      dengan -ShortcutLocation). Gabungkan dengan
                      -InstallOnly bila tidak ingin langsung menjalankan.
      -RemoveShortcut hapus shortcut, tanpa menjalankan YukiSurf.
      -Uninstall      hapus exe, penanda, cadangan, dan shortcut. Data di
                      %LOCALAPPDATA%\YukiSurf dipertahankan, kecuali
                      -RemoveData juga diberikan.
      -Wait           tunggu YukiSurf selesai dan teruskan kode keluarnya.
      -Quiet          sembunyikan pesan info (galat tetap ditampilkan).
      -NoPause        jangan pernah menunggu Enter saat gagal.
      -LogFile        tulis juga pesan ke berkas log.
      -InstallDir     folder pemasangan lain (bawaan:
                      %LOCALAPPDATA%\Programs\YukiSurf).

    Kode keluar: 0 berhasil; 1 galat umum; 2 verifikasi gagal;
    3 terhalang proses YukiSurf yang sedang jalan atau kunci pemasangan;
    4 penggantian ditolak karena versi terpasang lebih baru;
    5 sistem tidak didukung. Dengan -Wait, kode keluar YukiSurf diteruskan.

    Sumber terbuka: https://github.com/GedeBayu/yukisurf
    SHA-256 YukiSurf.exe tertanam: __EXE_SHA256__
    SHA-256 payload zip tertanam:  __ZIP_SHA256__

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\YukiSurf.ps1
    Jalankan YukiSurf (pasang dulu bila belum ada).

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\YukiSurf.ps1 https://example.com
    Buka URL di YukiSurf. Argumen sesudah nama script diteruskan apa adanya.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\YukiSurf.ps1 -VerifyOnly
    Periksa integritas payload tertanam tanpa memasang/menjalankan.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\YukiSurf.ps1 -Info
    Lihat versi tertanam, status terpasang, hash, dan lokasi shortcut.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\YukiSurf.ps1 -CreateShortcut -InstallOnly
    Pasang bila perlu dan buat shortcut Desktop + Start Menu.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\YukiSurf.ps1 -Upgrade
    Ganti exe terpasang dengan versi tertanam script ini (dengan cadangan).

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\YukiSurf.ps1 -Repair
    Pasang ulang exe tertanam, misalnya bila exe terpasang rusak.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\YukiSurf.ps1 -RestoreBackup
    Kembalikan cadangan exe terakhir, lalu jalankan.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\YukiSurf.ps1 -Uninstall
    Hapus pemasangan dan shortcut; data pengguna dipertahankan.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\YukiSurf.ps1 -Uninstall -RemoveData
    Hapus pemasangan, shortcut, dan data pengguna (diminta konfirmasi;
    untuk otomatisasi tambahkan -Confirm:$false).

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\YukiSurf.ps1 -YukiArgs @('--help')
    Teruskan argumen yang diawali tanda hubung secara eksplisit.

.NOTES
    Klik kanan > Run with PowerShell juga bisa, selama ExecutionPolicy
    mengizinkan. Browser default Windows tetap menunjuk exe hasil ekstrak,
    bukan berkas .ps1 ini. Pola script-mengeluarkan-exe bisa dicurigai
    Defender/antivirus; itu wajar untuk format ini, periksa SHA-256 di
    atas atau jalankan -VerifyOnly bila ragu.

    -Upgrade, -Repair, dan -ForceReinstall adalah perintah eksplisit untuk
    mengganti exe terpasang dengan versi tertanam, yang bisa lebih lama
    daripada versi hasil updater. Script membuat cadangan
    YukiSurf.exe.bak sebelum mengganti (kecuali -NoBackup), dan
    -RestoreBackup menukarnya kembali.

    Riwayat launcher:
      1.1.1  Audit Shota atas launcher 1.1.0 dari agen lain: -Upgrade
             kini menolak juga bila penanda sama dengan versi tertanam
             tetapi exe berbeda (tanda hasil updater dua klik) atau
             penanda tidak dikenal, jadi update cukup dari dalam
             YukiSurf dan script lama tidak menurunkan versi; peringatan
             repair exe rusak dan uninstall pemasangan Setup.
      1.1.0  Penanda versi kini dibaca; exe rusak diperbaiki otomatis;
             pemasangan atomik dengan cadangan dan rollback; kunci antar-
             proses agar dua pemasangan tidak bertabrakan; pengutipan
             argumen Windows yang benar; mode -VerifyOnly/-Info/-SelfTest/
             -InstallOnly/-Upgrade/-Repair/-RestoreBackup/-CreateShortcut/
             -RemoveShortcut/-Uninstall/-Wait/-Quiet/-NoPause/-LogFile/
             -InstallDir; berkas status JSON di samping penanda lama;
             jeda Enter hanya di konsol interaktif; kode keluar jelas.
      1.0.0  Pasang sekali dari payload tertanam, lalu jalankan yang ada.
#>
[CmdletBinding(SupportsShouldProcess = $true, ConfirmImpact = 'Medium')]
param(
    [switch]$ForceReinstall,
    [switch]$Repair,
    [switch]$Upgrade,
    [switch]$RestoreBackup,
    [switch]$InstallOnly,
    [switch]$VerifyOnly,
    [switch]$Info,
    [switch]$SelfTest,
    [switch]$CreateShortcut,
    [switch]$RemoveShortcut,
    [switch]$Uninstall,
    [switch]$RemoveData,
    [switch]$NoBackup,
    [switch]$StopRunning,
    [switch]$Wait,
    [switch]$PassThru,
    [switch]$Quiet,
    [switch]$NoPause,
    [string]$InstallDir,
    [ValidateSet('Desktop', 'StartMenu', 'Both')]
    [string]$ShortcutLocation = 'Both',
    [string]$LogFile,
    [ValidateRange(0, 600)]
    [int]$LockTimeoutSeconds = 60,
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$YukiArgs
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$script:LauncherVersion = '1.1.1'
$script:EmbeddedVersion = '__VERSION__'
$script:ExpectedExeSha256 = '__EXE_SHA256__'
$script:ExpectedZipSha256 = '__ZIP_SHA256__'
$script:ExitCode = 0
$script:QuietMode = [bool]$Quiet
$script:LogFilePath = $LogFile

$PayloadBase64 = @'
__PAYLOAD_BASE64__
'@

function Write-YukiMessage {
    param(
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Message,
        [ValidateSet('Info', 'Warn', 'Error')][string]$Level = 'Info'
    )
    if ($Level -eq 'Info' -and $script:QuietMode) {
        # Tetap catat ke log di bawah.
    } elseif ($Level -eq 'Warn') {
        Write-Host $Message -ForegroundColor Yellow
    } elseif ($Level -eq 'Error') {
        Write-Host $Message -ForegroundColor Red
    } else {
        Write-Host $Message
    }
    if ($script:LogFilePath) {
        try {
            $logDir = Split-Path -Parent $script:LogFilePath
            if ($logDir -and -not (Test-Path -LiteralPath $logDir)) {
                New-Item -ItemType Directory -Path $logDir -Force | Out-Null
            }
            $stamp = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'
            Add-Content -LiteralPath $script:LogFilePath -Encoding UTF8 `
                -Value "[$stamp] [$Level] $Message"
        } catch {
            Write-Verbose "Tidak bisa menulis log: $($_.Exception.Message)"
        }
    }
}

function Get-Sha256Hex {
    param(
        [Parameter(Mandatory = $true, ParameterSetName = 'Path')][string]$Path,
        [Parameter(Mandatory = $true, ParameterSetName = 'Bytes')][byte[]]$Bytes
    )
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        if ($PSCmdlet.ParameterSetName -eq 'Path') {
            $stream = [System.IO.File]::OpenRead($Path)
            try { $hash = $sha.ComputeHash($stream) } finally { $stream.Dispose() }
        } else {
            $hash = $sha.ComputeHash($Bytes)
        }
    } finally {
        $sha.Dispose()
    }
    return ([System.BitConverter]::ToString($hash) -replace '-', '').ToLowerInvariant()
}

function ConvertTo-WindowsArgument {
    # Pengutipan argumen baris perintah Windows (aturan CommandLineToArgvW):
    # backslash hanya istimewa tepat sebelum tanda kutip atau akhir argumen.
    param([AllowEmptyString()][string]$Value)
    if ($Value.Length -gt 0 -and $Value -notmatch '[\s"]') { return $Value }
    $builder = New-Object System.Text.StringBuilder
    [void]$builder.Append('"')
    $backslashes = 0
    foreach ($char in $Value.ToCharArray()) {
        if ($char -eq '\') {
            $backslashes++
            continue
        }
        if ($char -eq '"') {
            [void]$builder.Append('\' * ($backslashes * 2 + 1))
            [void]$builder.Append('"')
        } else {
            if ($backslashes -gt 0) { [void]$builder.Append('\' * $backslashes) }
            [void]$builder.Append($char)
        }
        $backslashes = 0
    }
    if ($backslashes -gt 0) { [void]$builder.Append('\' * ($backslashes * 2)) }
    [void]$builder.Append('"')
    return $builder.ToString()
}

function Compare-YukiVersion {
    # Bandingkan versi ala semver sederhana, termasuk prerelease seperti
    # "__VERSION__". Mengembalikan -1, 0, 1, atau $null bila salah
    # satu versi tidak dikenal formatnya.
    param([string]$Left, [string]$Right)
    $pattern = '^(\d+(?:\.\d+)*)(?:-([0-9A-Za-z.-]+))?(?:\+.*)?$'
    if ($Left -notmatch $pattern) { return $null }
    $leftCore = $Matches[1]; $leftPre = $Matches[2]
    if ($Right -notmatch $pattern) { return $null }
    $rightCore = $Matches[1]; $rightPre = $Matches[2]

    $leftParts = @($leftCore -split '\.' | ForEach-Object { [int]$_ })
    $rightParts = @($rightCore -split '\.' | ForEach-Object { [int]$_ })
    $count = [Math]::Max($leftParts.Count, $rightParts.Count)
    for ($i = 0; $i -lt $count; $i++) {
        $l = if ($i -lt $leftParts.Count) { $leftParts[$i] } else { 0 }
        $r = if ($i -lt $rightParts.Count) { $rightParts[$i] } else { 0 }
        if ($l -lt $r) { return -1 }
        if ($l -gt $r) { return 1 }
    }
    if (-not $leftPre -and -not $rightPre) { return 0 }
    if (-not $leftPre) { return 1 }   # rilis > prerelease
    if (-not $rightPre) { return -1 }
    $leftIds = @($leftPre -split '\.')
    $rightIds = @($rightPre -split '\.')
    $count = [Math]::Max($leftIds.Count, $rightIds.Count)
    for ($i = 0; $i -lt $count; $i++) {
        if ($i -ge $leftIds.Count) { return -1 }
        if ($i -ge $rightIds.Count) { return 1 }
        $l = $leftIds[$i]; $r = $rightIds[$i]
        if ($l -eq $r) { continue }
        $lNum = 0; $rNum = 0
        $lIsNum = [int]::TryParse($l, [ref]$lNum)
        $rIsNum = [int]::TryParse($r, [ref]$rNum)
        if ($lIsNum -and $rIsNum) {
            if ($lNum -lt $rNum) { return -1 } else { return 1 }
        }
        if ($lIsNum) { return -1 }    # numerik < alfanumerik
        if ($rIsNum) { return 1 }
        if ([string]::Compare($l, $r, $true) -lt 0) { return -1 } else { return 1 }
    }
    return 0
}

function Get-EmbeddedExeBytes {
    # Dekode payload, verifikasi hash zip, ambil hanya entri YukiSurf.exe
    # (tanpa mengekstrak seluruh zip ke disk), lalu verifikasi hash exe.
    # Mengembalikan byte[] exe. Melempar galat berkode keluar 2 bila gagal.
    try {
        $zipBytes = [System.Convert]::FromBase64String(($PayloadBase64 -replace '\s', ''))
    } catch {
        $script:ExitCode = 2
        throw "Payload base64 tidak bisa didekode. Berkas .ps1 ini rusak atau diubah."
    }
    $zipHash = Get-Sha256Hex -Bytes $zipBytes
    if ($zipHash -ne $script:ExpectedZipSha256) {
        $script:ExitCode = 2
        throw "SHA-256 payload tidak cocok. Berkas .ps1 ini rusak atau diubah, YukiSurf tidak dijalankan."
    }
    Write-Verbose "Payload zip terverifikasi: $($zipBytes.Length) byte, SHA-256 $zipHash"

    try { Add-Type -AssemblyName System.IO.Compression -ErrorAction Stop } catch { Write-Verbose $_.Exception.Message }
    try { Add-Type -AssemblyName System.IO.Compression.FileSystem -ErrorAction Stop } catch { Write-Verbose $_.Exception.Message }

    $zipStream = New-Object System.IO.MemoryStream(, $zipBytes)
    try {
        $archive = New-Object System.IO.Compression.ZipArchive(
            $zipStream, [System.IO.Compression.ZipArchiveMode]::Read)
        try {
            $entry = $archive.GetEntry('YukiSurf.exe')
            if ($null -eq $entry) {
                $script:ExitCode = 2
                throw 'Payload tidak berisi YukiSurf.exe.'
            }
            $entryStream = $entry.Open()
            try {
                $exeStream = New-Object System.IO.MemoryStream
                try {
                    $entryStream.CopyTo($exeStream)
                    $exeBytes = $exeStream.ToArray()
                } finally { $exeStream.Dispose() }
            } finally { $entryStream.Dispose() }
        } finally { $archive.Dispose() }
    } finally { $zipStream.Dispose() }

    $exeHash = Get-Sha256Hex -Bytes $exeBytes
    if ($exeHash -ne $script:ExpectedExeSha256) {
        $script:ExitCode = 2
        throw 'SHA-256 YukiSurf.exe tertanam tidak cocok. YukiSurf tidak dijalankan.'
    }
    Write-Verbose "YukiSurf.exe tertanam terverifikasi: $($exeBytes.Length) byte, SHA-256 $exeHash"
    $script:LastZipSize = $zipBytes.Length
    return , $exeBytes
}

function Test-ValidPeFile {
    param([Parameter(Mandatory = $true)][string]$Path)
    try {
        $info = Get-Item -LiteralPath $Path -ErrorAction Stop
        if ($info.Length -lt 1024) { return $false }
        $stream = [System.IO.File]::OpenRead($Path)
        try {
            $header = New-Object byte[] 2
            if ($stream.Read($header, 0, 2) -ne 2) { return $false }
            return ($header[0] -eq 0x4D -and $header[1] -eq 0x5A)  # 'MZ'
        } finally { $stream.Dispose() }
    } catch {
        return $false
    }
}

function Get-LocalAppDataDir {
    if ($env:LOCALAPPDATA) { return $env:LOCALAPPDATA }
    $path = [Environment]::GetFolderPath([Environment+SpecialFolder]::LocalApplicationData)
    if ($path) { return $path }
    throw 'Folder LocalAppData tidak ditemukan di sistem ini.'
}

function Get-YukiPaths {
    $localAppData = Get-LocalAppDataDir
    if ($InstallDir) {
        $dir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($InstallDir)
    } else {
        $dir = Join-Path (Join-Path $localAppData 'Programs') 'YukiSurf'
    }
    return [pscustomobject]@{
        InstallDir = $dir
        ExePath    = Join-Path $dir 'YukiSurf.exe'
        BackupPath = Join-Path $dir 'YukiSurf.exe.bak'
        MarkerPath = Join-Path $dir '.yukisurf-ps1-version'
        StatePath  = Join-Path $dir '.yukisurf-ps1-state.json'
        DataDir    = Join-Path $localAppData 'YukiSurf'
    }
}

function Get-ShortcutPaths {
    $paths = @{}
    $desktop = [Environment]::GetFolderPath([Environment+SpecialFolder]::Desktop)
    $programs = [Environment]::GetFolderPath([Environment+SpecialFolder]::Programs)
    if ($desktop) { $paths['Desktop'] = Join-Path $desktop 'YukiSurf.lnk' }
    if ($programs) { $paths['StartMenu'] = Join-Path $programs 'YukiSurf.lnk' }
    return $paths
}

function Read-MarkerVersion {
    param([Parameter(Mandatory = $true)]$Paths)
    if (Test-Path -LiteralPath $Paths.MarkerPath) {
        try {
            $value = (Get-Content -LiteralPath $Paths.MarkerPath -Raw -ErrorAction Stop).Trim()
            if ($value) { return $value }
        } catch { Write-Verbose $_.Exception.Message }
    }
    return $null
}

function Write-InstallState {
    param(
        [Parameter(Mandatory = $true)]$Paths,
        [Parameter(Mandatory = $true)][string]$MarkerVersion,
        [string]$ExeSha256,
        [string]$Note
    )
    # Tulis lewat berkas sementara lalu pindahkan, agar tidak ada berkas
    # penanda/status setengah jadi bila proses terputus di tengah.
    $markerTemp = $Paths.MarkerPath + '.tmp-' + [System.Guid]::NewGuid().ToString('N')
    Set-Content -LiteralPath $markerTemp -Value $MarkerVersion -Encoding ASCII
    Move-Item -LiteralPath $markerTemp -Destination $Paths.MarkerPath -Force

    $state = [ordered]@{
        schemaVersion   = 1
        embeddedVersion = $script:EmbeddedVersion
        launcherVersion = $script:LauncherVersion
        markerVersion   = $MarkerVersion
        exeSha256       = $ExeSha256
        installDir      = $Paths.InstallDir
        note            = $Note
        updatedUtc      = (Get-Date).ToUniversalTime().ToString('o')
    }
    $stateTemp = $Paths.StatePath + '.tmp-' + [System.Guid]::NewGuid().ToString('N')
    Set-Content -LiteralPath $stateTemp -Encoding UTF8 `
        -Value ($state | ConvertTo-Json)
    Move-Item -LiteralPath $stateTemp -Destination $Paths.StatePath -Force
}

function Get-RunningYukiProcess {
    param([Parameter(Mandatory = $true)][string]$ExePath)
    $found = @()
    foreach ($process in @(Get-Process -Name 'YukiSurf' -ErrorAction SilentlyContinue)) {
        try {
            if ($process.Path -and
                [string]::Equals($process.Path, $ExePath, [System.StringComparison]::OrdinalIgnoreCase)) {
                $found += $process
            }
        } catch {
            Write-Verbose "Tidak bisa membaca path proses $($process.Id): $($_.Exception.Message)"
        }
    }
    return $found
}

function Assert-ExeNotRunning {
    param(
        [Parameter(Mandatory = $true)]$Paths,
        [Parameter(Mandatory = $true)][string]$Action
    )
    $running = @(Get-RunningYukiProcess -ExePath $Paths.ExePath)
    if ($running.Count -eq 0) { return }
    if ($StopRunning) {
        Write-YukiMessage "Menutup YukiSurf yang sedang jalan (permintaan -StopRunning)..."
        foreach ($process in $running) {
            try { [void]$process.CloseMainWindow() } catch { Write-Verbose $_.Exception.Message }
        }
        $deadline = (Get-Date).AddSeconds(10)
        while ((Get-Date) -lt $deadline -and
               @(Get-RunningYukiProcess -ExePath $Paths.ExePath).Count -gt 0) {
            Start-Sleep -Milliseconds 250
        }
        if (@(Get-RunningYukiProcess -ExePath $Paths.ExePath).Count -eq 0) { return }
    }
    $script:ExitCode = 3
    throw "YukiSurf sedang jalan dari $($Paths.ExePath). Tutup dulu (atau beri -StopRunning), lalu coba lagi untuk $Action."
}

function Enter-InstallLock {
    param([Parameter(Mandatory = $true)][string]$InstallDirPath)
    $keyBytes = [System.Text.Encoding]::UTF8.GetBytes($InstallDirPath.ToLowerInvariant())
    $key = (Get-Sha256Hex -Bytes $keyBytes).Substring(0, 16)
    $mutex = New-Object System.Threading.Mutex($false, "Local\YukiSurfPs1-$key")
    $acquired = $false
    try {
        $acquired = $mutex.WaitOne([TimeSpan]::FromSeconds($LockTimeoutSeconds))
    } catch [System.Threading.AbandonedMutexException] {
        $acquired = $true  # pemilik sebelumnya mati; kunci kini milik kita
    }
    if (-not $acquired) {
        $mutex.Dispose()
        $script:ExitCode = 3
        throw "Pemasangan YukiSurf lain sedang berlangsung dan belum selesai dalam $LockTimeoutSeconds detik. Coba lagi sebentar lagi."
    }
    return $mutex
}

function Remove-StaleTempFiles {
    param([Parameter(Mandatory = $true)]$Paths)
    if (-not (Test-Path -LiteralPath $Paths.InstallDir)) { return }
    $cutoff = (Get-Date).AddDays(-1)
    foreach ($pattern in @('.YukiSurf.exe.tmp-*', '.extract-*', '*.tmp-*')) {
        foreach ($item in @(Get-ChildItem -LiteralPath $Paths.InstallDir -Force `
                -Filter $pattern -ErrorAction SilentlyContinue)) {
            if ($item.LastWriteTime -lt $cutoff -and
                ($item.Name -like '.YukiSurf.exe.tmp-*' -or
                 $item.Name -like '.extract-*' -or
                 $item.Name -like '.yukisurf-ps1-*.tmp-*')) {
                Remove-Item -LiteralPath $item.FullName -Recurse -Force -ErrorAction SilentlyContinue
                Write-Verbose "Berkas sementara lama dibersihkan: $($item.FullName)"
            }
        }
    }
}

function Install-EmbeddedExe {
    param(
        [Parameter(Mandatory = $true)]$Paths,
        [Parameter(Mandatory = $true)][string]$Reason
    )
    Assert-ExeNotRunning -Paths $Paths -Action 'memasang/mengganti exe'
    if ((Test-Path -LiteralPath $Paths.InstallDir) -and
        -not (Test-Path -LiteralPath $Paths.InstallDir -PathType Container)) {
        throw "Folder pemasangan $($Paths.InstallDir) ada tetapi bukan folder. Pindahkan berkas itu atau gunakan -InstallDir lain."
    }
    if (-not (Test-Path -LiteralPath $Paths.InstallDir)) {
        New-Item -ItemType Directory -Path $Paths.InstallDir -Force | Out-Null
    }
    Remove-StaleTempFiles -Paths $Paths
    Write-YukiMessage "YukiSurf $($script:EmbeddedVersion): $Reason (offline)..."

    $exeBytes = Get-EmbeddedExeBytes
    $tempExe = Join-Path $Paths.InstallDir ('.YukiSurf.exe.tmp-' + [System.Guid]::NewGuid().ToString('N'))
    $backupMade = $false
    try {
        [System.IO.File]::WriteAllBytes($tempExe, $exeBytes)
        $exeBytes = $null
        if ((Get-Sha256Hex -Path $tempExe) -ne $script:ExpectedExeSha256) {
            $script:ExitCode = 2
            throw 'SHA-256 exe hasil tulis tidak cocok. Pemasangan dibatalkan.'
        }

        if ((Test-Path -LiteralPath $Paths.ExePath) -and -not $NoBackup) {
            Copy-Item -LiteralPath $Paths.ExePath -Destination $Paths.BackupPath -Force
            $backupMade = $true
            Write-Verbose "Cadangan exe sebelumnya: $($Paths.BackupPath)"
        }

        try {
            Move-Item -LiteralPath $tempExe -Destination $Paths.ExePath -Force
        } catch {
            if ($backupMade -and -not (Test-Path -LiteralPath $Paths.ExePath)) {
                Copy-Item -LiteralPath $Paths.BackupPath -Destination $Paths.ExePath -Force
            }
            $script:ExitCode = 3
            throw "Tidak bisa menulis $($Paths.ExePath). Tutup YukiSurf yang sedang jalan dulu, lalu coba lagi. ($($_.Exception.Message))"
        }

        if ((Get-Sha256Hex -Path $Paths.ExePath) -ne $script:ExpectedExeSha256) {
            if ($backupMade) {
                Copy-Item -LiteralPath $Paths.BackupPath -Destination $Paths.ExePath -Force
                Write-YukiMessage 'Verifikasi akhir gagal; exe sebelumnya dikembalikan dari cadangan.' -Level Warn
            }
            $script:ExitCode = 2
            throw 'SHA-256 exe terpasang tidak cocok sesudah pemasangan.'
        }

        Write-InstallState -Paths $Paths -MarkerVersion $script:EmbeddedVersion `
            -ExeSha256 $script:ExpectedExeSha256 -Note $Reason
        Write-YukiMessage "Terpasang: $($Paths.ExePath)"
        if ($backupMade) {
            Write-YukiMessage "Cadangan versi sebelumnya: $($Paths.BackupPath) (kembalikan dengan -RestoreBackup)."
        }
    } finally {
        if (Test-Path -LiteralPath $tempExe) {
            Remove-Item -LiteralPath $tempExe -Force -ErrorAction SilentlyContinue
        }
    }
}

function New-YukiShortcut {
    param([Parameter(Mandatory = $true)]$Paths)
    $shortcutPaths = Get-ShortcutPaths
    $targets = @()
    if ($ShortcutLocation -in @('Desktop', 'Both')) { $targets += 'Desktop' }
    if ($ShortcutLocation -in @('StartMenu', 'Both')) { $targets += 'StartMenu' }
    $shell = New-Object -ComObject WScript.Shell
    try {
        foreach ($target in $targets) {
            if (-not $shortcutPaths.ContainsKey($target)) {
                Write-YukiMessage "Folder $target tidak ditemukan; shortcut dilewati." -Level Warn
                continue
            }
            $linkPath = $shortcutPaths[$target]
            $link = $shell.CreateShortcut($linkPath)
            $link.TargetPath = $Paths.ExePath
            $link.WorkingDirectory = $Paths.InstallDir
            $link.IconLocation = "$($Paths.ExePath),0"
            $link.Description = "YukiSurf $($script:EmbeddedVersion)"
            $link.Save()
            Write-YukiMessage "Shortcut dibuat: $linkPath"
        }
    } finally {
        [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($shell)
    }
}

function Remove-YukiShortcut {
    $shortcutPaths = Get-ShortcutPaths
    $removed = 0
    foreach ($target in @($shortcutPaths.Keys)) {
        $linkPath = $shortcutPaths[$target]
        if (Test-Path -LiteralPath $linkPath) {
            Remove-Item -LiteralPath $linkPath -Force
            Write-YukiMessage "Shortcut dihapus: $linkPath"
            $removed++
        }
    }
    if ($removed -eq 0) { Write-YukiMessage 'Tidak ada shortcut YukiSurf yang ditemukan.' }
}

function Get-InstalledStatus {
    param([Parameter(Mandatory = $true)]$Paths)
    $exists = Test-Path -LiteralPath $Paths.ExePath
    $hash = $null; $size = $null; $validPe = $false
    if ($exists) {
        $size = (Get-Item -LiteralPath $Paths.ExePath).Length
        $validPe = Test-ValidPeFile -Path $Paths.ExePath
        try { $hash = Get-Sha256Hex -Path $Paths.ExePath } catch { Write-Verbose $_.Exception.Message }
    }
    return [pscustomobject]@{
        Exists       = $exists
        SizeBytes    = $size
        ValidPe      = $validPe
        Sha256       = $hash
        MatchesEmbedded = ($exists -and $hash -eq $script:ExpectedExeSha256)
        MarkerVersion = Read-MarkerVersion -Paths $Paths
        BackupExists = Test-Path -LiteralPath $Paths.BackupPath
    }
}

function Assert-WindowsForAction {
    param([Parameter(Mandatory = $true)][string]$Action)
    if ($env:OS -ne 'Windows_NT') {
        $script:ExitCode = 5
        throw "YukiSurf.exe adalah program Windows; $Action hanya bisa di Windows. -VerifyOnly, -Info, dan -SelfTest tetap bisa di sistem ini."
    }
    if (-not [Environment]::Is64BitOperatingSystem) {
        $script:ExitCode = 5
        throw 'YukiSurf.exe tertanam adalah build x64 dan membutuhkan Windows 64-bit.'
    }
    if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') {
        Write-YukiMessage 'Catatan: exe x64 di Windows ARM64 berjalan lewat emulasi.' -Level Warn
    }
}

function Invoke-YukiSurfMain {
    [CmdletBinding(SupportsShouldProcess = $true, ConfirmImpact = 'Medium')]
    param()
    $output = $null
    try {
        $readOnlyModes = @($VerifyOnly, $Info, $SelfTest) | Where-Object { $_ }
        if (@($readOnlyModes).Count -gt 1) {
            throw '-VerifyOnly, -Info, dan -SelfTest tidak bisa digabung; pilih satu.'
        }
        $replaceModes = @($ForceReinstall, $Repair, $Upgrade, $RestoreBackup) |
            Where-Object { $_ }
        if (@($replaceModes).Count -gt 1) {
            throw '-ForceReinstall, -Repair, -Upgrade, dan -RestoreBackup tidak bisa digabung; pilih satu.'
        }
        if ($CreateShortcut -and $RemoveShortcut) {
            throw '-CreateShortcut dan -RemoveShortcut tidak bisa digabung.'
        }
        $paths = Get-YukiPaths

        # --- Mode baca-saja: tidak memasang, tidak menjalankan. ---
        if ($VerifyOnly -or $SelfTest) {
            $exeBytes = Get-EmbeddedExeBytes
            if ($VerifyOnly) {
                $output = [pscustomobject]@{
                    Valid           = $true
                    EmbeddedVersion = $script:EmbeddedVersion
                    LauncherVersion = $script:LauncherVersion
                    ZipSizeBytes    = $script:LastZipSize
                    ZipSha256       = $script:ExpectedZipSha256
                    ExeSizeBytes    = $exeBytes.Length
                    ExeSha256       = $script:ExpectedExeSha256
                }
                Write-YukiMessage "Payload tertanam valid: YukiSurf $($script:EmbeddedVersion), SHA-256 cocok."
            } else {
                $checks = @()
                $checks += [pscustomobject]@{ Name = 'Payload SHA-256'; Passed = $true }
                $quoteCases = @(
                    @('', '""'), @('abc', 'abc'), @('a b', '"a b"'),
                    @('a"b', '"a\"b"'), @('a b\', '"a b\\"'),
                    @('C:\path\', 'C:\path\'), @('https://example.com', 'https://example.com')
                )
                foreach ($case in $quoteCases) {
                    $actual = ConvertTo-WindowsArgument $case[0]
                    $checks += [pscustomobject]@{
                        Name = "Pengutipan argumen [$($case[0])]"
                        Passed = ($actual -eq $case[1])
                    }
                }
                $versionCases = @(
                    @('0.1.0-milestone.6.1', '0.1.0-milestone.6.1', 0),
                    @('0.1.0-milestone.6', '0.1.0-milestone.6.1', -1),
                    @('0.1.0-milestone.6.1', '0.1.0-milestone.10', -1),
                    @('0.1.0', '0.1.0-milestone.9', 1),
                    @('0.2.0', '0.1.9', 1),
                    @('bukan-versi', '0.1.0', $null)
                )
                foreach ($case in $versionCases) {
                    $actual = Compare-YukiVersion $case[0] $case[1]
                    $checks += [pscustomobject]@{
                        Name = "Perbandingan versi $($case[0]) vs $($case[1])"
                        Passed = ($actual -eq $case[2] -or ($null -eq $actual -and $null -eq $case[2]))
                    }
                }
                $failed = @($checks | Where-Object { -not $_.Passed })
                $output = [pscustomobject]@{
                    Passed          = ($failed.Count -eq 0)
                    EmbeddedVersion = $script:EmbeddedVersion
                    LauncherVersion = $script:LauncherVersion
                    Checks          = $checks
                }
                foreach ($check in $checks) {
                    if ($check.Passed) {
                        Write-YukiMessage "  [OK]    $($check.Name)"
                    } else {
                        Write-YukiMessage "  [GAGAL] $($check.Name)" -Level Error
                    }
                }
                if ($failed.Count -gt 0) {
                    $script:ExitCode = 2
                    Write-YukiMessage "SelfTest gagal: $($failed.Name -join '; ')" -Level Error
                } else {
                    Write-YukiMessage "SelfTest lulus: $($checks.Count) pemeriksaan."
                }
            }
            return [pscustomobject]@{ ExitCode = $script:ExitCode; Output = $output }
        }

        if ($Info) {
            $status = Get-InstalledStatus -Paths $paths
            $shortcutPaths = Get-ShortcutPaths
            $output = [pscustomobject]@{
                EmbeddedVersion       = $script:EmbeddedVersion
                LauncherVersion       = $script:LauncherVersion
                EmbeddedExeSha256     = $script:ExpectedExeSha256
                EmbeddedZipSha256     = $script:ExpectedZipSha256
                InstallDir            = $paths.InstallDir
                ExePath               = $paths.ExePath
                Installed             = $status.Exists
                InstalledValidPe      = $status.ValidPe
                InstalledSizeBytes    = $status.SizeBytes
                InstalledExeSha256    = $status.Sha256
                InstalledMatchesEmbedded = $status.MatchesEmbedded
                MarkerVersion         = $status.MarkerVersion
                BackupExists          = $status.BackupExists
                BackupPath            = $paths.BackupPath
                DataDir               = $paths.DataDir
                DataDirExists         = Test-Path -LiteralPath $paths.DataDir
                DesktopShortcut       = $shortcutPaths['Desktop']
                StartMenuShortcut     = $shortcutPaths['StartMenu']
                IsWindows             = ($env:OS -eq 'Windows_NT')
                OsArchitecture        = $env:PROCESSOR_ARCHITECTURE
            }
            return [pscustomobject]@{ ExitCode = 0; Output = $output }
        }

        # --- Mode yang mengubah sistem: khusus Windows. ---
        Assert-WindowsForAction -Action 'memasang/menjalankan YukiSurf'

        if ($RemoveData -and -not $Uninstall) {
            throw '-RemoveData hanya berlaku bersama -Uninstall.'
        }
        if ($Uninstall -and ($ForceReinstall -or $Repair -or $Upgrade -or $RestoreBackup)) {
            throw '-Uninstall tidak bisa digabung dengan -ForceReinstall/-Repair/-Upgrade/-RestoreBackup.'
        }

        $mutex = Enter-InstallLock -InstallDirPath $paths.InstallDir
        try {
            if ($RemoveShortcut -and -not $Uninstall) {
                if ($PSCmdlet.ShouldProcess('shortcut YukiSurf', 'Hapus')) {
                    Remove-YukiShortcut
                }
                return [pscustomobject]@{ ExitCode = 0; Output = $null }
            }

            if ($Uninstall) {
                Write-YukiMessage 'Catatan: -Uninstall script ini hanya menghapus pemasangan dari script. Bila YukiSurf pernah dipasang lewat Setup atau dijadikan browser default, uninstall lewat Pengaturan Windows agar registrasi browser default ikut bersih.' -Level Warn
                Assert-ExeNotRunning -Paths $paths -Action 'menghapus pemasangan'
                $knownFiles = @($paths.ExePath, $paths.BackupPath,
                                $paths.MarkerPath, $paths.StatePath)
                if ($PSCmdlet.ShouldProcess($paths.InstallDir, 'Hapus pemasangan YukiSurf')) {
                    Remove-YukiShortcut
                    foreach ($file in $knownFiles) {
                        if (Test-Path -LiteralPath $file) {
                            Remove-Item -LiteralPath $file -Force
                            Write-YukiMessage "Dihapus: $file"
                        }
                    }
                    if ((Test-Path -LiteralPath $paths.InstallDir) -and
                        @(Get-ChildItem -LiteralPath $paths.InstallDir -Force).Count -eq 0) {
                        Remove-Item -LiteralPath $paths.InstallDir -Force
                        Write-YukiMessage "Folder pemasangan dihapus: $($paths.InstallDir)"
                    } elseif (Test-Path -LiteralPath $paths.InstallDir) {
                        Write-YukiMessage "Folder $($paths.InstallDir) dipertahankan karena masih berisi berkas lain." -Level Warn
                    }
                }
                if ($RemoveData) {
                    $dataFull = [System.IO.Path]::GetFullPath($paths.DataDir)
                    $installFull = [System.IO.Path]::GetFullPath($paths.InstallDir)
                    if ([string]::Equals($dataFull, $installFull,
                            [System.StringComparison]::OrdinalIgnoreCase)) {
                        throw 'Folder data sama dengan folder pemasangan; penghapusan data ditolak demi keamanan.'
                    }
                    if ((Split-Path -Leaf $dataFull) -ne 'YukiSurf') {
                        throw "Folder data tidak dikenal ($dataFull); penghapusan ditolak demi keamanan."
                    }
                    if (Test-Path -LiteralPath $paths.DataDir) {
                        $dataConfirmed = $true
                        if (-not $WhatIfPreference -and $ConfirmPreference -ne 'None') {
                            $dataConfirmed = $PSCmdlet.ShouldContinue(
                                "Hapus SELURUH data YukiSurf di $($paths.DataDir)? Tindakan ini tidak bisa dikembalikan.",
                                'Konfirmasi penghapusan data')
                        }
                        if ($dataConfirmed -and $PSCmdlet.ShouldProcess($paths.DataDir,
                                'Hapus SELURUH data YukiSurf (tidak bisa dikembalikan)')) {
                            Remove-Item -LiteralPath $paths.DataDir -Recurse -Force
                            Write-YukiMessage "Data dihapus: $($paths.DataDir)"
                        }
                    } else {
                        Write-YukiMessage 'Folder data YukiSurf tidak ditemukan; tidak ada yang dihapus.'
                    }
                } else {
                    Write-YukiMessage "Data pengguna dipertahankan di $($paths.DataDir) (hapus dengan -Uninstall -RemoveData)."
                }
                return [pscustomobject]@{ ExitCode = 0; Output = $null }
            }

            if ($RestoreBackup) {
                if (-not (Test-Path -LiteralPath $paths.BackupPath)) {
                    throw "Tidak ada cadangan di $($paths.BackupPath)."
                }
                if (-not (Test-ValidPeFile -Path $paths.BackupPath)) {
                    $script:ExitCode = 2
                    throw "Cadangan $($paths.BackupPath) bukan exe Windows yang valid; tidak dikembalikan."
                }
                Assert-ExeNotRunning -Paths $paths -Action 'mengembalikan cadangan'
                if ($PSCmdlet.ShouldProcess($paths.ExePath, 'Tukar dengan cadangan terakhir')) {
                    $swapTemp = Join-Path $paths.InstallDir ('.YukiSurf.exe.tmp-' + [System.Guid]::NewGuid().ToString('N'))
                    try {
                        if (Test-Path -LiteralPath $paths.ExePath) {
                            Move-Item -LiteralPath $paths.ExePath -Destination $swapTemp -Force
                            Move-Item -LiteralPath $paths.BackupPath -Destination $paths.ExePath -Force
                            Move-Item -LiteralPath $swapTemp -Destination $paths.BackupPath -Force
                        } else {
                            Copy-Item -LiteralPath $paths.BackupPath -Destination $paths.ExePath -Force
                        }
                    } catch {
                        if ((Test-Path -LiteralPath $swapTemp) -and
                            -not (Test-Path -LiteralPath $paths.ExePath)) {
                            Move-Item -LiteralPath $swapTemp -Destination $paths.ExePath -Force
                        }
                        throw
                    } finally {
                        if (Test-Path -LiteralPath $swapTemp) {
                            Remove-Item -LiteralPath $swapTemp -Force -ErrorAction SilentlyContinue
                        }
                    }
                    $restoredHash = Get-Sha256Hex -Path $paths.ExePath
                    $marker = if ($restoredHash -eq $script:ExpectedExeSha256) {
                        $script:EmbeddedVersion
                    } else { 'restored-backup' }
                    Write-InstallState -Paths $paths -MarkerVersion $marker `
                        -ExeSha256 $restoredHash -Note 'RestoreBackup'
                    Write-YukiMessage "Cadangan dikembalikan ke $($paths.ExePath) (exe sebelumnya kini menjadi cadangan)."
                }
            } else {
                $status = Get-InstalledStatus -Paths $paths
                $explicitReplace = $ForceReinstall -or $Repair
                if ($explicitReplace) {
                    if ($PSCmdlet.ShouldProcess($paths.ExePath,
                            "Pasang ulang YukiSurf $($script:EmbeddedVersion) tertanam")) {
                        Install-EmbeddedExe -Paths $paths `
                            -Reason 'memasang ulang exe tertanam sesuai permintaan'
                    }
                } elseif ($Upgrade) {
                    $comparison = $null
                    if ($status.MarkerVersion) {
                        $comparison = Compare-YukiVersion $status.MarkerVersion $script:EmbeddedVersion
                    }
                    if ($status.MatchesEmbedded) {
                        Write-YukiMessage "YukiSurf $($script:EmbeddedVersion) tertanam sudah terpasang; tidak ada yang diganti."
                    } elseif ($status.Exists -and $status.ValidPe -and $null -eq $comparison) {
                        # Penanda tidak ada/tidak dikenal: exe bisa berasal
                        # dari Setup atau updater dua klik yang lebih baru.
                        $script:ExitCode = 4
                        throw "Versi exe terpasang tidak bisa dipastikan lebih lama daripada versi tertanam $($script:EmbeddedVersion) (penanda tidak dikenal). Penggantian ditolak agar versi hasil updater tidak turun; perbarui dari dalam YukiSurf, atau gunakan -ForceReinstall bila memang ingin mengganti ke versi tertanam (cadangan tetap dibuat)."
                    } elseif ($status.Exists -and $status.ValidPe -and $comparison -ge 0) {
                        # Penanda sama/lebih baru tetapi hash exe berbeda:
                        # exe hampir pasti hasil updater dua klik.
                        $script:ExitCode = 4
                        throw "Exe terpasang berbeda dari versi tertanam $($script:EmbeddedVersion) dan penandanya $($status.MarkerVersion); ini tanda versi hasil updater dua klik. Penggantian ditolak agar versi tidak turun; perbarui dari dalam YukiSurf, atau gunakan -ForceReinstall bila memang ingin menurunkan versi (cadangan tetap dibuat)."
                    } elseif ($PSCmdlet.ShouldProcess($paths.ExePath,
                            "Upgrade ke YukiSurf $($script:EmbeddedVersion) tertanam")) {
                        Install-EmbeddedExe -Paths $paths `
                            -Reason "upgrade ke versi tertanam $($script:EmbeddedVersion)"
                    }
                } elseif (-not $status.Exists) {
                    if ($PSCmdlet.ShouldProcess($paths.ExePath,
                            "Pasang YukiSurf $($script:EmbeddedVersion) tertanam")) {
                        Install-EmbeddedExe -Paths $paths -Reason 'mengeluarkan exe tertanam'
                    }
                } elseif (-not $status.ValidPe) {
                    Write-YukiMessage 'Exe terpasang rusak (bukan exe Windows yang valid); memperbaikinya dari payload tertanam. Bila sebelumnya versi hasil updater lebih baru, sesudah YukiSurf jalan perbarui lagi dari dalam YukiSurf.' -Level Warn
                    if ($PSCmdlet.ShouldProcess($paths.ExePath, 'Perbaiki exe terpasang yang rusak')) {
                        Install-EmbeddedExe -Paths $paths -Reason 'memperbaiki exe terpasang yang rusak'
                    }
                } else {
                    if ($status.MatchesEmbedded -and
                        $status.MarkerVersion -ne $script:EmbeddedVersion -and
                        -not $WhatIfPreference) {
                        # Exe persis versi tertanam; samakan penanda/status.
                        try {
                            Write-InstallState -Paths $paths `
                                -MarkerVersion $script:EmbeddedVersion `
                                -ExeSha256 $status.Sha256 -Note 'MarkerSync'
                        } catch { Write-Verbose $_.Exception.Message }
                    }
                    $comparison = $null
                    if ($status.MarkerVersion) {
                        $comparison = Compare-YukiVersion $status.MarkerVersion $script:EmbeddedVersion
                    }
                    if (-not $status.MatchesEmbedded -and
                        $null -ne $comparison -and $comparison -lt 0) {
                        Write-YukiMessage ("YukiSurf sudah terpasang (penanda $($status.MarkerVersion)); " +
                            "script ini membawa $($script:EmbeddedVersion) tetapi tidak menimpanya otomatis " +
                            'agar versi hasil updater tidak turun. Jalankan dengan -Upgrade untuk mengganti (dengan cadangan).')
                    } elseif ($InstallOnly) {
                        Write-YukiMessage 'YukiSurf sudah terpasang (tidak ditimpa).'
                    } else {
                        Write-YukiMessage 'YukiSurf sudah terpasang, menjalankan yang ada (tidak ditimpa).'
                    }
                }
            }

            if ($CreateShortcut) {
                if ($PSCmdlet.ShouldProcess('shortcut YukiSurf', 'Buat')) {
                    if (-not (Test-Path -LiteralPath $paths.ExePath)) {
                        throw 'YukiSurf belum terpasang; shortcut tidak dibuat.'
                    }
                    New-YukiShortcut -Paths $paths
                }
            }
        } finally {
            try { $mutex.ReleaseMutex() } catch { Write-Verbose $_.Exception.Message }
            $mutex.Dispose()
        }

        if ($InstallOnly -or $WhatIfPreference) {
            if ($WhatIfPreference) {
                Write-YukiMessage 'Mode -WhatIf: tidak ada yang diubah atau dijalankan.'
            }
            return [pscustomobject]@{ ExitCode = 0; Output = $null }
        }
        if (-not (Test-Path -LiteralPath $paths.ExePath)) {
            throw "YukiSurf.exe tidak ditemukan di $($paths.ExePath)."
        }

        # ProcessStartInfo dipakai (bukan Start-Process) agar baris argumen
        # yang sudah dikutip diteruskan persis, tanpa pengutipan ulang.
        $startInfo = New-Object System.Diagnostics.ProcessStartInfo
        $startInfo.FileName = $paths.ExePath
        $startInfo.WorkingDirectory = $paths.InstallDir
        $startInfo.UseShellExecute = $true
        if ($YukiArgs -and $YukiArgs.Count -gt 0) {
            $startInfo.Arguments = ($YukiArgs |
                ForEach-Object { ConvertTo-WindowsArgument $_ }) -join ' '
            Write-Verbose "Argumen YukiSurf: $($startInfo.Arguments)"
        }
        $process = [System.Diagnostics.Process]::Start($startInfo)
        if ($Wait -and $null -ne $process) {
            $process.WaitForExit()
            try { $script:ExitCode = $process.ExitCode } catch { Write-Verbose $_.Exception.Message }
        }
        if ($PassThru) { $output = $process }
        return [pscustomobject]@{ ExitCode = $script:ExitCode; Output = $output }
    } catch {
        if ($script:ExitCode -eq 0) { $script:ExitCode = 1 }
        Write-YukiMessage '' -Level Error
        Write-YukiMessage "Gagal menjalankan YukiSurf: $($_.Exception.Message)" -Level Error
        Write-Verbose ($_ | Out-String)
        $interactive = $false
        try {
            $interactive = [Environment]::UserInteractive -and
                -not [Console]::IsInputRedirected -and
                $Host.Name -eq 'ConsoleHost'
        } catch { $interactive = $false }
        if ($interactive -and -not $NoPause -and -not $Quiet) {
            Write-Host 'Tekan Enter untuk menutup.'
            [void](Read-Host)
        }
        return [pscustomobject]@{ ExitCode = $script:ExitCode; Output = $null }
    }
}

$script:LastZipSize = 0
$result = Invoke-YukiSurfMain
if ($null -ne $result.Output) {
    Write-Output $result.Output
}
if ($MyInvocation.InvocationName -ne '.') {
    exit $result.ExitCode
}
