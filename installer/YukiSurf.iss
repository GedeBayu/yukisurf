; YukiSurf — installer Inno Setup per-pengguna (milestone 6).
;
; Instal tanpa hak administrator ke
; %LOCALAPPDATA%\Programs\YukiSurf supaya updater dua klik dalam
; aplikasi tetap bisa menukar exe sendiri. Data pengguna
; (pengaturan, sesi tab, profil situs, daftar filter, bookmark,
; riwayat) ada di %LOCALAPPDATA%\YukiSurf dan tidak disentuh
; installer; uninstaller menanyakan dulu sebelum menghapusnya
; (default: simpan).
;
; Installer juga mendaftarkan YukiSurf sebagai pilihan browser
; default di HKCU (StartMenuInternet + Capabilities + ProgId
; YukiSurfHTML + RegisteredApplications), kunci yang sama
; persis dengan src\default_browser.rs. Windows 11 tetap
; mewajibkan pengguna memilih sendiri di Pengaturan >
; Aplikasi default; installer tidak (dan tidak bisa)
; menjadikannya default diam-diam.
;
; Kompilasi lokal (exe rilis ada di ..\dist\YukiSurf.exe):
;   ISCC.exe installer\YukiSurf.iss
; CI GitHub mengompilasi dari target\release dan menimpa versi:
;   ISCC.exe /DMyAppVersion=0.1.0-milestone.6 ^
;            /DMyAppExe=<path absolut yukisurf.exe> installer\YukiSurf.iss
;
; Binary belum ditandatangani kode, jadi Windows SmartScreen
; mungkin memberi peringatan (More info > Run anyway).
;
; Bahasa: Inno Setup bawaan tidak menyediakan bahasa Indonesia,
; jadi wizard memakai bahasa Inggris dengan pesan kustom Bahasa
; Indonesia untuk tugas, entri jalan, dan pertanyaan hapus data.

#ifndef MyAppVersion
  #define MyAppVersion "0.1.0-milestone.6"
#endif
#ifndef MyAppExe
  #define MyAppExe "..\dist\YukiSurf.exe"
#endif
#define MyAppName "YukiSurf"
#define MyAppPublisher "Gede Bayu Mahardika"
#define MyAppURL "https://github.com/GedeBayu/yukisurf"
; Harus sama persis dengan MUTEX_NAME di src\instance.rs.
#define MyAppMutex "YukiSurf.SingleInstance.7c1d9a42-3b6e-4f58-9d21-5a8e0c4b6f17"

[Setup]
; AppId tetap selamanya supaya upgrade/uninstall dikenali Windows.
AppId={{9E4B2C71-5D38-4A6F-B1E9-2C7D8F0A5B34}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}/releases
VersionInfoVersion=0.1.0.0
VersionInfoProductName={#MyAppName}
VersionInfoProductVersion=0.1.0.0
VersionInfoCompany={#MyAppPublisher}
; Per-pengguna, tanpa administrator.
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
DisableWelcomePage=no
AllowNoIcons=yes
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=YukiSurf-Setup-v{#MyAppVersion}
SetupIconFile=..\assets\yukisurf.ico
UninstallDisplayIcon={app}\YukiSurf.exe
UninstallDisplayName={#MyAppName}
Compression=lzma2/ultra
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
; YukiSurf yang sedang berjalan (termasuk salinan lama di
; Downloads, mutex-nya sama) diminta tutup dulu sebelum berkas
; diganti. Entri [Run] di bawah yang membuka ulang, bukan
; Restart Manager.
AppMutex={#MyAppMutex}
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
DesktopIconTask=Buat shortcut di Desktop
LaunchAfterInstall=Jalankan YukiSurf setelah instalasi

[Tasks]
Name: "desktopicon"; Description: "{cm:DesktopIconTask}"; Flags: unchecked

[Files]
Source: "{#MyAppExe}"; DestDir: "{app}"; DestName: "YukiSurf.exe"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\YukiSurf.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\YukiSurf.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Registry]
; Registrasi browser default (HKCU). Sama persis dengan
; registry_entries() di src\default_browser.rs — ubah keduanya
; bersamaan. Uninstaller menghapus kunci/nilai ini; pilihan
; default Windows (UserChoice) tidak disentuh, Windows sendiri
; yang menanganinya bila browser default di-uninstall.
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\YukiSurf"; ValueType: string; ValueData: "YukiSurf"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\YukiSurf\DefaultIcon"; ValueType: string; ValueData: """{app}\YukiSurf.exe"",0"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\YukiSurf\shell\open\command"; ValueType: string; ValueData: """{app}\YukiSurf.exe"""
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\YukiSurf\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "YukiSurf"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\YukiSurf\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Browser ringan dengan adblock kuat dan Mode Beku."
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\YukiSurf\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: """{app}\YukiSurf.exe"",0"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\YukiSurf\Capabilities\URLAssociations"; ValueType: string; ValueName: "http"; ValueData: "YukiSurfHTML"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\YukiSurf\Capabilities\URLAssociations"; ValueType: string; ValueName: "https"; ValueData: "YukiSurfHTML"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\YukiSurf\Capabilities\FileAssociations"; ValueType: string; ValueName: ".htm"; ValueData: "YukiSurfHTML"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\YukiSurf\Capabilities\FileAssociations"; ValueType: string; ValueName: ".html"; ValueData: "YukiSurfHTML"
Root: HKCU; Subkey: "Software\Classes\YukiSurfHTML"; ValueType: string; ValueData: "YukiSurf HTML Document"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\YukiSurfHTML\DefaultIcon"; ValueType: string; ValueData: """{app}\YukiSurf.exe"",0"
Root: HKCU; Subkey: "Software\Classes\YukiSurfHTML\shell\open\command"; ValueType: string; ValueData: """{app}\YukiSurf.exe"" ""%1"""
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "YukiSurf"; ValueData: "Software\Clients\StartMenuInternet\YukiSurf\Capabilities"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.htm\OpenWithProgids"; ValueType: string; ValueName: "YukiSurfHTML"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.html\OpenWithProgids"; ValueType: string; ValueName: "YukiSurfHTML"; ValueData: ""; Flags: uninsdeletevalue

[Run]
Filename: "{app}\YukiSurf.exe"; Description: "{cm:LaunchAfterInstall}"; Flags: nowait postinstall skipifsilent

[Code]
{ Uninstall: tanyakan dulu sebelum menghapus data pengguna.
  Default No = simpan. Uninstall diam (silent) juga menyimpan,
  karena SuppressibleMsgBox mengembalikan jawaban default-nya. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DataDir: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    DataDir := ExpandConstant('{localappdata}\YukiSurf');
    if DirExists(DataDir) then
    begin
      if SuppressibleMsgBox(
           'Hapus juga data YukiSurf di ' + DataDir + '?' + #13#10 + #13#10 +
           'Data itu berisi pengaturan, sesi tab, profil situs (cookie), ' +
           'daftar filter, bookmark, dan riwayat. Pilih No untuk ' +
           'menyimpannya (disarankan bila akan memasang lagi).',
           mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
        DelTree(DataDir, True, True, True);
    end;
  end;
end;
