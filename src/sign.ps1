$ErrorActionPreference = 'Stop'
$subject = 'CN=CursorBall Local UIAccess'
$cert = Get-ChildItem Cert:\LocalMachine\My | Where-Object { $_.Subject -eq $subject -and $_.HasPrivateKey -and $_.NotAfter -gt (Get-Date) } | Select-Object -First 1
if (-not $cert) {
    $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $subject -CertStoreLocation 'Cert:\LocalMachine\My' -KeyAlgorithm RSA -KeyLength 2048 -HashAlgorithm SHA256 -NotAfter (Get-Date).AddYears(5)
}
$public = [System.Security.Cryptography.X509Certificates.X509Certificate2]::new($cert.RawData)
foreach ($name in 'Root', 'TrustedPublisher') {
    $store = [System.Security.Cryptography.X509Certificates.X509Store]::new($name, 'LocalMachine')
    $store.Open('ReadWrite')
    try { $store.Add($public) } finally { $store.Close() }
}
$signature = Set-AuthenticodeSignature -FilePath $env:CursorBall_SIGN_TARGET -Certificate $cert -HashAlgorithm SHA256
if ($signature.Status -ne 'Valid') { throw $signature.Status }
