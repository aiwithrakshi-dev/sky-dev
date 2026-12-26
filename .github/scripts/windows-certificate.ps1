# Puts the certificate for signing into this machine's store, and tells
# sign-windows.ps1 which one it is. It comes as Base64 in WINDOWS_CERTIFICATE, with
# its password in WINDOWS_CERTIFICATE_PASSWORD.
#
#   windows-certificate.ps1 -Pretend
#       Makes one for a test. Only this machine trusts it.
param([switch] $Pretend)
$ErrorActionPreference = 'Stop'

$file = Join-Path ([System.IO.Path]::GetTempPath()) 'sky-dev-certificate.pfx'
if ($Pretend) {
  $made = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=Only a test of Sky-Dev' -CertStoreLocation Cert:\CurrentUser\My
  $password = [guid]::NewGuid().ToString()
  $secure = ConvertTo-SecureString $password -AsPlainText -Force
  $null = Export-PfxCertificate $made -FilePath $file -Password $secure
  Remove-Item "Cert:\CurrentUser\My\$($made.Thumbprint)"
  $null = Import-PfxCertificate $file -CertStoreLocation Cert:\LocalMachine\Root -Password $secure
  $env:WINDOWS_CERTIFICATE = [Convert]::ToBase64String([System.IO.File]::ReadAllBytes($file))
  $env:WINDOWS_CERTIFICATE_PASSWORD = $password
}

try {
  [System.IO.File]::WriteAllBytes($file, [Convert]::FromBase64String($env:WINDOWS_CERTIFICATE))
  $secure = ConvertTo-SecureString $env:WINDOWS_CERTIFICATE_PASSWORD -AsPlainText -Force
  $certificate = Import-PfxCertificate $file -CertStoreLocation Cert:\CurrentUser\My -Password $secure
} finally {
  Remove-Item $file -ErrorAction SilentlyContinue
}
$own = @($certificate) | Where-Object HasPrivateKey | Select-Object -First 1
if (-not $own) { throw 'There is no private key in WINDOWS_CERTIFICATE' }
if ($own.NotAfter -lt (Get-Date)) { throw "The certificate ended on $($own.NotAfter)" }
"Signs as $($own.Subject) until $($own.NotAfter)"
"WINDOWS_CERTIFICATE_THUMBPRINT=$($own.Thumbprint)" | Add-Content $env:GITHUB_ENV
