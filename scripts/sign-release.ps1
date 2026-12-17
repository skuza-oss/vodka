<#
.SYNOPSIS
Signs or verifies the release checksum manifest. The signing key stays in the certificate provider.
.PARAMETER Certificate
A certificate with a 2048-bit RSA key and public exponent 65537.
.PARAMETER PublicKeyOnly
Prints the public modulus to use as VODKA_UPDATE_PUBLIC_KEY when building the launcher.
.PARAMETER Verify
Verifies an existing signature using the supplied trusted public modulus.
#>
[CmdletBinding(DefaultParameterSetName = 'Sign')]
param(
    [Parameter(Mandatory, ParameterSetName = 'Sign')]
    [Security.Cryptography.X509Certificates.X509Certificate2]$Certificate,
    [Parameter(Mandatory, ParameterSetName = 'Verify')][switch]$Verify,
    [Parameter(ParameterSetName = 'Verify')][string]$PublicKey = $env:VODKA_UPDATE_PUBLIC_KEY,
    [Parameter(ParameterSetName = 'Sign')][switch]$PublicKeyOnly,
    [string]$Tag,
    [string]$Dist = (Join-Path (Split-Path -Parent $PSScriptRoot) 'dist')
)
$ErrorActionPreference = 'Stop'
$exponent = [byte[]](1, 0, 1)

if (-not $Verify) {
    $public = [Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPublicKey($Certificate)
    if (-not $public) { throw 'The release certificate does not contain an RSA public key.' }
    try {
        $parts = $public.ExportParameters($false)
        if ($public.KeySize -ne 2048 -or ($parts.Exponent -join ',') -ne '1,0,1') {
            throw 'The release certificate must use a 2048-bit RSA key with public exponent 65537.'
        }
        $PublicKey = [BitConverter]::ToString($parts.Modulus).Replace('-', '').ToLowerInvariant()
    } finally { $public.Dispose() }
    if ($PublicKeyOnly) { return $PublicKey }
}

if ($Tag -cnotmatch '^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$') {
    throw 'Specify a stable release tag, such as v1.2.3.'
}
if ($PublicKey -cnotmatch '^[89a-fA-F][0-9a-fA-F]{511}$') {
    throw 'Supply the trusted 2048-bit RSA public modulus as hex (VODKA_UPDATE_PUBLIC_KEY).'
}
$Dist = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Dist)
$manifestPath = Join-Path $Dist 'SHA256SUMS.txt'
$signaturePath = Join-Path $Dist 'SHA256SUMS.txt.sig'
if ((Get-Item -LiteralPath $manifestPath).Length -gt 64KB) { throw 'The release manifest exceeds 64 KiB.' }
$manifest = [IO.File]::ReadAllBytes($manifestPath)
$lines = [Text.Encoding]::ASCII.GetString($manifest) -split '\r?\n'
if ($lines[0] -cne "# VODKA update manifest v1: $Tag") {
    throw "The signed release manifest must identify $Tag."
}

$algorithm = [Security.Cryptography.HashAlgorithmName]::SHA256
$padding = [Security.Cryptography.RSASignaturePadding]::Pkcs1
if ($Verify) {
    if (-not (Test-Path -LiteralPath $signaturePath -PathType Leaf)) { throw "Missing $signaturePath." }
    if ((Get-Item -LiteralPath $signaturePath).Length -ne 256) { throw 'Invalid release signature size.' }
    $signature = [IO.File]::ReadAllBytes($signaturePath)
    $parts = New-Object Security.Cryptography.RSAParameters
    $parts.Exponent = $exponent
    $parts.Modulus = [byte[]]::new(256)
    for ($i = 0; $i -lt $parts.Modulus.Length; $i++) {
        $parts.Modulus[$i] = [Convert]::ToByte($PublicKey.Substring($i * 2, 2), 16)
    }
    $public = [Security.Cryptography.RSA]::Create()
    try {
        $public.ImportParameters($parts)
        if (-not $public.VerifyData($manifest, $signature, $algorithm, $padding)) {
            throw 'Invalid release signature.'
        }
    } finally { $public.Dispose() }
    return
}

$zip = Join-Path $Dist 'vodka-win64.zip'
$entries = @($lines -cmatch '^([0-9a-fA-F]{64})[ \t]+\*?vodka-win64\.zip$')
if ($entries.Count -ne 1 -or $entries[0].Substring(0, 64) -ne (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash) {
    throw 'The release manifest must contain the SHA-256 of vodka-win64.zip.'
}
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [IO.Compression.ZipFile]::OpenRead($zip)
try {
    $launchers = @($archive.Entries | Where-Object FullName -CEQ 'vodka-launcher.exe')
    if ($launchers.Count -ne 1 -or $launchers[0].Length -gt 128MB) {
        throw 'Expected one bounded Windows launcher in the release ZIP.'
    }
    $stream = [IO.StreamReader]::new($launchers[0].Open(), [Text.Encoding]::GetEncoding(28591), $false)
    try {
        if (-not $stream.ReadToEnd().Contains("VODKA-UPDATE-KEY:$PublicKey;")) {
            throw 'The packaged launcher was not built with this update public key.'
        }
    } finally { $stream.Dispose() }
} finally { $archive.Dispose() }

$private = [Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPrivateKey($Certificate)
if (-not $private) { throw 'The release certificate does not have an accessible private key.' }
try {
    $signature = $private.SignData($manifest, $algorithm, $padding)
    [IO.File]::WriteAllBytes($signaturePath, $signature)
} finally { $private.Dispose() }
Write-Host "Signed ${Tag}: $signaturePath"
