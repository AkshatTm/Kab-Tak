$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

& (Join-Path $PSScriptRoot 'build-sidecar.ps1')

Push-Location (Join-Path $root 'backend')
try {
    $env:KABTAK_SIDECAR_EXE = Join-Path $root 'src-tauri\binaries\kabtak-backend\kabtak-backend.exe'
    uv run pytest tests/test_sidecar.py -q
    if ($LASTEXITCODE -ne 0) { throw "the bundled backend failed its smoke test ($LASTEXITCODE)" }
}
finally {
    Remove-Item Env:KABTAK_SIDECAR_EXE -ErrorAction SilentlyContinue
    Pop-Location
}

Push-Location $root
try {
    cargo tauri build --config src-tauri/tauri.bundle.conf.json
    if ($LASTEXITCODE -ne 0) { throw "cargo tauri build failed with exit code $LASTEXITCODE" }
    Get-ChildItem 'src-tauri\target\release\bundle\nsis\*-setup.exe' |
        ForEach-Object { "installer: $($_.FullName) ($([math]::Round($_.Length / 1MB, 2)) MiB)" }
}
finally {
    Pop-Location
}
