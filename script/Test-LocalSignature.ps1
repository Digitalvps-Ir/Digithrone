# SPDX-License-Identifier: Apache-2.0 OR GPL-3.0-only
#requires -Version 7.3
param([Parameter(Mandatory)][string]$Source)
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'Run this test in PowerShell 7 on Windows.' }
$inputFile = Get-Item -LiteralPath $Source
if ($inputFile.Extension -ne '.exe') { throw 'Supply a Windows EXE.' }
if ((Get-AuthenticodeSignature -LiteralPath $inputFile.FullName).Status -ne 'NotSigned') {
    throw 'Only unsigned test inputs are accepted.'
}
$dir = [System.IO.Directory]::CreateTempSubdirectory('DigiThrone-Test-')
$copy = Join-Path $dir.FullName 'test-only.exe'
$key = [System.Security.Cryptography.RSA]::Create(3072)
try {
    Copy-Item -LiteralPath $inputFile.FullName -Destination $copy
    $req = [System.Security.Cryptography.X509Certificates.CertificateRequest]::new(
        'CN=DigiThrone Local Test Only', $key, 'SHA256', [System.Security.Cryptography.RSASignaturePadding]::Pkcs1)
    $oids = [System.Security.Cryptography.OidCollection]::new()
    [void]$oids.Add([System.Security.Cryptography.Oid]::new('1.3.6.1.5.5.7.3.3'))
    $req.CertificateExtensions.Add([System.Security.Cryptography.X509Certificates.X509EnhancedKeyUsageExtension]::new($oids,$true))
    $now = [DateTimeOffset]::UtcNow
    $cert = $req.CreateSelfSigned($now.AddMinutes(-1),$now.AddMinutes(30))
    $null = Set-AuthenticodeSignature -LiteralPath $copy -Certificate $cert -HashAlgorithm SHA256
    $sig = Get-AuthenticodeSignature -LiteralPath $copy
    if ($sig.SignerCertificate.Thumbprint -ne $cert.Thumbprint -or $sig.Status -notin 'NotTrusted','UnknownError') {
        throw "Unexpected self-signature result: $($sig.Status)"
    }
    "Test certificate detected. Windows trust status: $($sig.Status) $($sig.StatusMessage)"
    # Modify a byte in the DOS stub of the copy, outside the excluded PE checksum.
    $stream = [IO.File]::Open($copy,'Open','ReadWrite')
    try {
        $stream.Position = 64
        $value = $stream.ReadByte()
        $stream.Position = 64
        $stream.WriteByte($value -bxor 1)
    } finally { $stream.Dispose() }
    $status = (Get-AuthenticodeSignature -LiteralPath $copy).Status
    if ($status -ne 'HashMismatch') { throw "Expected HashMismatch, received $status" }
    'Tampered copy rejected (HashMismatch)'
} finally {
    if ($cert) { $cert.Dispose() }
    $key.Dispose()
    if ([IO.File]::Exists($copy)) { [IO.File]::Delete($copy) }
    $dir.Delete()
}
