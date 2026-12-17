param(
  [switch]$SkipTests
)

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$pkg = Get-Content (Join-Path $root 'package.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$version = $pkg.version
$packagesDir = Join-Path $root 'packages'

Write-Host "==> Packaging Audio Switcher v$version" -ForegroundColor Cyan

# Avoid file-lock failures if a previous release instance is running locally.
Get-Process -Name 'audio-switcher' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

if (-not $SkipTests) {
  Write-Host "==> Running frontend build & Rust tests..." -ForegroundColor Cyan
  cmd.exe /c "npm run build"
  if ($LASTEXITCODE -ne 0) { throw "Frontend build failed with exit code $LASTEXITCODE" }

  Push-Location (Join-Path $root 'src-tauri')
  try {
    cmd.exe /c "cargo test --lib"
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed with exit code $LASTEXITCODE" }
  } finally {
    Pop-Location
  }
}

Write-Host "==> Building Tauri release & NSIS installer..." -ForegroundColor Cyan
cmd.exe /c "npx tauri build --bundles nsis"
if ($LASTEXITCODE -ne 0) { throw "tauri build failed with exit code $LASTEXITCODE" }

if (Test-Path $packagesDir) {
  Remove-Item -Path $packagesDir -Recurse -Force
}
New-Item -ItemType Directory -Path $packagesDir -Force | Out-Null

$releaseDir = Join-Path $root 'src-tauri\target\release'
$portableExeSrc = Join-Path $releaseDir 'audio-switcher.exe'
if (-not (Test-Path $portableExeSrc)) {
  throw "Expected binary not found: $portableExeSrc"
}

$portableExeDst = Join-Path $packagesDir "audio-switcher-$version-windows-x64-portable.exe"
$portableZipDst = Join-Path $packagesDir "audio-switcher-$version-windows-x64-portable.zip"
Copy-Item -Path $portableExeSrc -Destination $portableExeDst -Force
Compress-Archive -Path $portableExeDst -DestinationPath $portableZipDst -Force

$nsisDir = Join-Path $releaseDir 'bundle\nsis'
$setupExe = Get-ChildItem -Path $nsisDir -Filter '*-setup.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
if ($setupExe) {
  $setupDst = Join-Path $packagesDir "audio-switcher-$version-windows-x64-setup.exe"
  Copy-Item -Path $setupExe.FullName -Destination $setupDst -Force
} else {
  Write-Warning "NSIS setup executable was not found in $nsisDir"
}

$hashLines = Get-ChildItem -Path $packagesDir -File | Sort-Object Name | ForEach-Object {
  $h = (Get-FileHash -Path $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
  "$h  $($_.Name)"
}
[System.IO.File]::WriteAllLines((Join-Path $packagesDir 'SHA256SUMS.txt'), $hashLines)

Write-Host "==> Packaged artifacts in ${packagesDir}:" -ForegroundColor Green
Get-ChildItem -Path $packagesDir -File | Select-Object Name, @{n='Size_MB';e={[math]::Round($_.Length/1MB, 2)}} | Format-Table -AutoSize
