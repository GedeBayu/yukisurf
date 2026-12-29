#!/usr/bin/env python3
"""Generate YukiSurf.ps1 (offline, exe embedded as base64 zip).

Usage:
    python3 tools/make_offline_ps1.py <version> <zip_path> <exe_path> <out_ps1>

Launcher template: tools/yukisurf_ps1_template.ps1 (launcher 1.1.1,
adopted 2026-12-30 from another agent's 1.1.0 after audit; payload and
hashes are filled in here, never edit the generated .ps1 by hand).

The zip must contain exactly YukiSurf.exe. Default behaviour: install
from the embedded payload only when the exe is missing or clearly
corrupt, otherwise launch the installed exe untouched, so a newer
in-app two-click update is never downgraded by an older script and the
user only ever updates from inside YukiSurf. -Upgrade refuses when the
installed exe may be an updater build; -ForceReinstall/-Repair are the
explicit replace paths and keep a backup.
"""
import base64
import hashlib
import pathlib
import sys
import zipfile

TEMPLATE = pathlib.Path(__file__).with_name("yukisurf_ps1_template.ps1")


def main() -> int:
    if len(sys.argv) != 5:
        print(__doc__)
        return 2
    version, zip_path, exe_path, out_path = sys.argv[1:5]
    zip_bytes = pathlib.Path(zip_path).read_bytes()
    exe_bytes = pathlib.Path(exe_path).read_bytes()

    with zipfile.ZipFile(zip_path) as zf:
        names = zf.namelist()
        if names != ["YukiSurf.exe"]:
            raise SystemExit(f"zip must contain exactly YukiSurf.exe, got {names}")
        if zf.read("YukiSurf.exe") != exe_bytes:
            raise SystemExit("exe inside zip differs from exe_path")

    exe_sha = hashlib.sha256(exe_bytes).hexdigest()
    zip_sha = hashlib.sha256(zip_bytes).hexdigest()
    b64 = base64.b64encode(zip_bytes).decode("ascii")
    payload = "\n".join(b64[i : i + 120] for i in range(0, len(b64), 120))

    script = TEMPLATE.read_text(encoding="ascii")
    for placeholder, value in [
        ("__VERSION__", version),
        ("__EXE_SHA256__", exe_sha),
        ("__ZIP_SHA256__", zip_sha),
        ("__PAYLOAD_BASE64__", payload),
    ]:
        if placeholder not in script:
            raise SystemExit(f"template placeholder missing: {placeholder}")
        script = script.replace(placeholder, value)
    if "__" in script.split("$PayloadBase64")[0].split("Riwayat launcher")[0]:
        raise SystemExit("unfilled placeholder left in template head")

    # ASCII only (Windows PowerShell 5.1 without BOM) + CRLF line endings.
    script.encode("ascii")
    pathlib.Path(out_path).write_bytes(
        script.replace("\r\n", "\n").replace("\n", "\r\n").encode("ascii")
    )
    print(f"wrote {out_path}: {pathlib.Path(out_path).stat().st_size} bytes")
    print(f"exe sha256 {exe_sha}")
    print(f"zip sha256 {zip_sha}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
