$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location (Join-Path $root 'backend')
try {
    uv run pyinstaller kabtak.spec --noconfirm --clean --distpath ../src-tauri/binaries --workpath build
    if ($LASTEXITCODE -ne 0) { throw "pyinstaller failed with exit code $LASTEXITCODE" }
}
finally {
    Pop-Location
}
