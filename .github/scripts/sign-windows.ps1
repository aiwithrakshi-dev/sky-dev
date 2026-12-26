# Signs one file for Windows, and checks it. Tauri runs this for the program, the
# uninstaller and the installers, because of signCommand in updates.mjs.
#
# Certificates from most shops are on a USB stick or in their cloud since 2023, and
# cannot be exported. For one of those, only this file has to change: call their
# program here instead of signtool.
param([Parameter(Mandatory)] [string] $File)
$ErrorActionPreference = 'Stop'

$thumbprint = $env:WINDOWS_CERTIFICATE_THUMBPRINT
if (-not $thumbprint) { throw 'Run windows-certificate.ps1 first' }
$tools = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe"
$signtool = $tools | Sort-Object { [version] $_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $signtool) { throw 'signtool.exe is not on this machine' }

# The time server proves that the certificate was valid at that moment, so that the
# signature stays good after it has ended. It does not always answer.
foreach ($try in 1..4) {
  & $signtool sign /sha1 $thumbprint /fd sha256 /tr http://timestamp.digicert.com /td sha256 /d Sky-Dev $File
  if ($LASTEXITCODE -eq 0) { break }
  if ($try -eq 4) { throw "Could not sign $File" }
  Start-Sleep (5 * $try)
}
& $signtool verify /pa /tw $File
if ($LASTEXITCODE -ne 0) { throw "The signature of $File is not good" }
