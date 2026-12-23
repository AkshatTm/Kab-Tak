$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

Push-Location $root
try {
    cargo tauri build --config src-tauri/tauri.bundle.conf.json
    if ($LASTEXITCODE -ne 0) { throw "cargo tauri build failed with exit code $LASTEXITCODE" }
    Get-ChildItem 'target\release\bundle\nsis\*-setup.exe' |
        ForEach-Object { "installer: $($_.FullName) ($([math]::Round($_.Length / 1MB, 2)) MiB)" }
}
finally {
    Pop-Location
}
