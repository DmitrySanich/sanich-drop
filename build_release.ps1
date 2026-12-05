param()
$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$version = "1.0.0"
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
    New-Item -ItemType Directory -Path (Join-Path $stage "ui") -Force | Out-Null

    Copy-Item (Join-Path $root "rustapp\target\release\sanichdrop.exe") `
        (Join-Path $stage "SanichDrop.exe") -Force
    Copy-Item (Join-Path $root "rustapp\target\release\WebView2Loader.dll") `
        (Join-Path $stage "WebView2Loader.dll") -Force
    if (-not (Test-Path (Join-Path $stage "WebView2Loader.dll"))) {
        throw "WebView2Loader.dll missing from stage"
    }
    Copy-Item (Join-Path $root "ui\*") (Join-Path $stage "ui") -Recurse -Force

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
