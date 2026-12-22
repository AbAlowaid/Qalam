param(
  [switch]$SkipBuild,
  [string]$Nsis = "$env:LOCALAPPDATA\tauri\NSIS-3.13",
  [string]$Wix = "$env:LOCALAPPDATA\tauri\WixTools-3.14.1"
)
$ErrorActionPreference = 'Stop'
function Invoke-BuildTool($Tool, [string[]]$Arguments) {
  & $Tool @Arguments
  if ($LASTEXITCODE -ne 0) { throw "$Tool failed with exit code $LASTEXITCODE" }
}
$previousNsisHome = $env:NSIS_HOME
Push-Location $PSScriptRoot
try {
  if (!$SkipBuild) { Invoke-BuildTool cargo @('build','--release','--locked','--offline') }
  $manifest = Get-Content Cargo.toml -Raw
  if ($manifest -notmatch '(?m)^version\s*=\s*"(\d+\.\d+\.\d+)"') { throw 'Missing version' }
  $version = $Matches[1]
  $env:NSIS_HOME = $Nsis
  Invoke-BuildTool node @('notices.mjs')
  Invoke-BuildTool node @('types.mjs')
  $release = Join-Path $PSScriptRoot 'target\release'
  $bundle = Join-Path $release 'bundle'
  $work = Join-Path $release ('pack-' + [guid]::NewGuid())
  New-Item -ItemType Directory -Force -Path $bundle,$work | Out-Null
  $name = Join-Path $bundle "WarraqNative-$version-x64"
  $exe = "$release\warraq-native.exe"
  $notices = "$release\THIRD-PARTY.txt"
  $bytes = [IO.File]::ReadAllBytes($exe)
  if ([BitConverter]::ToUInt16($bytes, [BitConverter]::ToInt32($bytes,60)+4) -ne 0x8664) { throw 'Expected x64 program' }
  Compress-Archive -LiteralPath $exe,$notices -DestinationPath "$name.zip" -Force
  Expand-Archive -LiteralPath "$name.zip" -DestinationPath "$work\zip"
  Invoke-BuildTool "$Nsis\Bin\makensis.exe" @('/V2','/INPUTCHARSET','UTF8',"/DVERSION=$version",'installer.nsi')
  Invoke-BuildTool node @('-e', @'
const fs = require('node:fs');
const [installer, ...files] = process.argv.slice(1);
const setup = fs.readFileSync(installer);
for (const file of files) {
  if (!setup.includes(fs.readFileSync(file))) throw Error('Missing NSIS payload ' + file);
}
'@, "$name-setup.exe", $exe, $notices)
  Invoke-BuildTool "$Wix\candle.exe" @('-nologo','-arch','x64',"-dVersion=$version",'-out',"$work\preview.wixobj",'installer.wxs')
  Invoke-BuildTool "$Wix\light.exe" @('-nologo','-spdb','-out',"$name.msi","$work\preview.wixobj")
  # Decompile and unpack the MSI without running any Windows Installer actions.
  Invoke-BuildTool "$Wix\dark.exe" @('-nologo','-x',"$work\msi","$name.msi",'-out',"$work\preview.wxs")
  foreach ($folder in 'msi','zip') {
    $hashes = Get-ChildItem "$work\$folder" -File -Recurse | Get-FileHash -Algorithm SHA256
    foreach ($file in $exe,$notices) {
      if ($hashes.Hash -notcontains (Get-FileHash -LiteralPath $file).Hash) {throw "Invalid $folder payload for $file"}
    }
  }
  if ((Resolve-Path -LiteralPath $work).Path -ne $work -or (Split-Path $work) -ne $release) {throw 'Unexpected temporary directory'}
  Remove-Item -LiteralPath $work -Recurse -Force
  $artifacts = Get-Item "$name.zip","$name-setup.exe","$name.msi"
  $artifacts | ForEach-Object { (Get-FileHash -LiteralPath $_.FullName).Hash.ToLowerInvariant() + '  ' + $_.Name } |
    Set-Content "$name.sha256" -Encoding Ascii
  $artifacts | Select-Object Name,Length
} finally {
  $env:NSIS_HOME = $previousNsisHome
  Pop-Location
}
