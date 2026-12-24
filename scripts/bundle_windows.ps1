<#
.SYNOPSIS
  Packages an Astra release binary into a Windows portable `.zip` (and optional NSIS installer).
  Inspired by `tauri-bundler`.
.EXAMPLE
  ./scripts/bundle_windows.ps1 -Example hello_astra -DisplayName "Hello Astra"
#>
param(
  [string]$Example = "hello_astra",
  [string]$DisplayName = "Astra App",
  [string]$Version = "0.1.0",
  [string]$OutDir = "target\bundle"
)

$ErrorActionPreference = "Stop"

Write-Host "Building '$Example' (--release)..."
$env:CARGO_INCREMENTAL = "0"
cargo build --release -p astra-app --example $Example
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$ExePath = "target\release\examples\$Example.exe"
if (-not (Test-Path $ExePath)) {
  throw "Expected binary not found at $ExePath"
}

$StageDir = Join-Path $OutDir "$DisplayName-win-$Version"
if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

Copy-Item $ExePath (Join-Path $StageDir "$Example.exe")
if (Test-Path "LICENSE") { Copy-Item "LICENSE" $StageDir }
if (Test-Path "README.md") { Copy-Item "README.md" $StageDir }

$ZipPath = Join-Path $OutDir "$DisplayName-win-$Version.zip"
if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
Compress-Archive -Path "$StageDir\*" -DestinationPath $ZipPath
Write-Host "Created portable zip: $ZipPath"

if (Get-Command makensis -ErrorAction SilentlyContinue) {
  $NsiPath = Join-Path $OutDir "$Example.nsi"
  $InstallerPath = Join-Path $OutDir "$DisplayName-setup-$Version.exe"
  @"
OutFile "$InstallerPath"
InstallDir "`$LOCALAPPDATA\$DisplayName"
Section
  SetOutPath "`$INSTDIR"
  File "$StageDir\$Example.exe"
  CreateShortcut "`$DESKTOP\$DisplayName.lnk" "`$INSTDIR\$Example.exe"
SectionEnd
"@ | Set-Content -Encoding UTF8 $NsiPath
  makensis $NsiPath
  Write-Host "Created NSIS installer: $InstallerPath"
} else {
  Write-Host "Tip: install NSIS (makensis) to also generate a setup .exe."
}
