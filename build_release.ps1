param()
$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$cargoToml = Get-Content -LiteralPath (Join-Path $root "rustapp\Cargo.toml") -Raw
$version = ([regex]::Match($cargoToml, '(?m)^version\s*=\s*"([^"]+)"')).Groups[1].Value
if (-not $version) { throw "version not found in rustapp/Cargo.toml" }
$release = Join-Path $root "release"
$stage = Join-Path $release "stage\SanichDrop"

$env:PATH = "$env:USERPROFILE\.toolchain\bin;$env:USERPROFILE\.cargo\bin;$env:PATH"
$cargo = (Get-Command cargo -ErrorAction Stop).Source
$iscc = Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe"
if (-not (Test-Path $iscc)) {
    $iscc = "C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
}
if (-not (Test-Path $iscc)) {
    throw "ISCC.exe not found. Install Inno Setup 6 first."
}

Push-Location $root
try {
    & $cargo build --release --manifest-path (Join-Path $root "rustapp\Cargo.toml")
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

    if (Test-Path $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
    New-Item -ItemType Directory -Path $stage -Force | Out-Null

    Copy-Item (Join-Path $root "rustapp\target\release\sanichdrop.exe") `
        (Join-Path $stage "SanichDrop.exe") -Force
    Copy-Item (Join-Path $root "ui") (Join-Path $stage "ui") -Recurse -Force

    $buildDir = Join-Path $root "rustapp\target\release\build"
    $dll = Get-ChildItem -LiteralPath $buildDir -Filter "WebView2Loader.dll" -Recurse -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -First 1
    if (-not $dll) { throw "WebView2Loader.dll (x64) not found in release build" }
    Copy-Item $dll.FullName (Join-Path $stage "WebView2Loader.dll") -Force

    & $iscc (Join-Path $root "installer\SanichDrop.iss")
    if ($LASTEXITCODE -ne 0) { throw "Inno Setup compile failed" }

    $setup = Join-Path $release "SanichDrop-Setup-$version.exe"
    if (-not (Test-Path $setup)) { throw "installer not produced: $setup" }
    $hash = (Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash
    Set-Content -LiteralPath (Join-Path $release "SHA256SUMS.txt") `
        -Value "$hash  SanichDrop-Setup-$version.exe" -Encoding ascii

    Write-Host ""
    Write-Host "OK: $setup"
    Write-Host "OK: $stage"
    Write-Host "SHA256: $hash"
}
finally {
    Pop-Location
}
