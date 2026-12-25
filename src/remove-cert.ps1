$ErrorActionPreference = 'Stop'
foreach ($store in 'Cert:\LocalMachine\My', 'Cert:\LocalMachine\Root', 'Cert:\LocalMachine\TrustedPublisher') {
    Get-ChildItem $store | Where-Object { $_.Subject -eq 'CN=CursorBall Local UIAccess' } | ForEach-Object {
        Remove-Item -LiteralPath $_.PSPath -Force
    }
}
