# Fails when a binary of $Folder named in $Names is missing or imports the VC++ runtime, which a clean Windows lacks (#1132).
# `windows.yml` runs it on the release build and `release.yml` on what it packs. dumpbin comes with the runner's Visual Studio.
param([Parameter(Mandatory)][string]$Folder, [Parameter(Mandatory)][string[]]$Names)
$ErrorActionPreference = 'Stop'
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -property installationPath
$dumpbin = Get-ChildItem "$vs\VC\Tools\MSVC\*\bin\Host*\*\dumpbin.exe" | Select-Object -First 1
if (-not $dumpbin) { throw "dumpbin.exe not found under $vs" }
$failed = @()
foreach ($name in $Names) {
  $deps = & $dumpbin.FullName /nologo /dependents (Join-Path $Folder "$name.exe")
  if ($LASTEXITCODE -ne 0) { throw "dumpbin failed on $name.exe" }
  $deps
  $runtime = $deps | Select-String -Pattern '^\s*(VCRUNTIME|MSVCP)\S*\.dll\s*$'
  if ($runtime) { $failed += "$name.exe imports $(($runtime.Line.Trim()) -join ', ')" }
}
if ($failed) { $failed | ForEach-Object { Write-Output "::error::$_" }; exit 1 }
