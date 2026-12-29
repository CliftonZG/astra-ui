<#
.SYNOPSIS
  Packages an Astra binary into a Windows portable `.zip` (and optional NSIS installer) with SHA-256 manifests.
  Defaults to the `release-hardened` Cargo profile.
.EXAMPLE
  ./scripts/bundle_windows.ps1 -Example hello_astra -DisplayName "Hello Astra" -IconPath icon.ico
#>
param(
  [string]$Example = "hello_astra",
  [string]$DisplayName = "Astra App",
  [string]$Version = "0.1.0",
  [string]$Profile = "release-hardened",
  [string]$IconPath = "",
  [string]$OutDir = "target\bundle"
)

$ErrorActionPreference = "Stop"

Write-Host "Building '$Example' (--profile $Profile)..."
$env:CARGO_INCREMENTAL = "0"
cargo build --profile $Profile -p astra-app --example $Example
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$ExePath = "target\$Profile\examples\$Example.exe"
if (-not (Test-Path $ExePath)) {
  throw "Expected binary not found at $ExePath"
}

$StageDir = Join-Path $OutDir "$DisplayName-win-$Version"
if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

$StagedExe = Join-Path $StageDir "$Example.exe"
Copy-Item $ExePath $StagedExe
if ($IconPath -and (Test-Path $IconPath)) {
  Copy-Item $IconPath (Join-Path $StageDir "app.ico")
} elseif ($IconPath) {
  Write-Warning "Icon file not found at '$IconPath'; continuing without icon."
}
if (Test-Path "LICENSE") { Copy-Item "LICENSE" $StageDir }
if (Test-Path "README.md") { Copy-Item "README.md" $StageDir }

$ZipPath = Join-Path $OutDir "$DisplayName-win-$Version.zip"
if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
Compress-Archive -Path "$StageDir\*" -DestinationPath $ZipPath
$ZipHash = (Get-FileHash -Algorithm SHA256 $ZipPath).Hash.ToLower()
"$ZipHash  $(Split-Path -Leaf $ZipPath)" | Set-Content -Encoding ASCII "$ZipPath.sha256"
Write-Host "Created portable zip: $ZipPath"
Write-Host "SHA-256 manifest:     $ZipPath.sha256"

if (Get-Command makensis -ErrorAction SilentlyContinue) {
  $NsiPath = Join-Path $OutDir "$Example.nsi"
  $InstallerPath = Join-Path $OutDir "$DisplayName-setup-$Version.exe"
  $IconDirective = ""
  if ($IconPath -and (Test-Path $IconPath)) {
    $IconDirective = "Icon `"$StageDir\app.ico`""
  }
  @"
OutFile "$InstallerPath"
InstallDir "`$LOCALAPPDATA\$DisplayName"
$IconDirective
Section
  SetOutPath "`$INSTDIR"
  File "$StagedExe"
  CreateShortcut "`$DESKTOP\$DisplayName.lnk" "`$INSTDIR\$Example.exe"
SectionEnd
"@ | Set-Content -Encoding UTF8 $NsiPath
  makensis $NsiPath
  $InstHash = (Get-FileHash -Algorithm SHA256 $InstallerPath).Hash.ToLower()
  "$InstHash  $(Split-Path -Leaf $InstallerPath)" | Set-Content -Encoding ASCII "$InstallerPath.sha256"
  Write-Host "Created NSIS installer: $InstallerPath"
  Write-Host "SHA-256 manifest:       $InstallerPath.sha256"
} else {
  Write-Host "Tip: install NSIS (makensis) to also generate a setup .exe."
}
