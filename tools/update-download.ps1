param([Parameter(Mandatory)][string]$Stage, [Parameter(Mandatory)][string]$Version,
      [Parameter(Mandatory)][string]$ZipUrl, [Parameter(Mandatory)][string]$ChecksumUrl)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $archive = Join-Path $Stage 'update.zip'
    $checksum = Join-Path $Stage 'update.sha256'
    Invoke-WebRequest -UseBasicParsing -Uri $ChecksumUrl -OutFile $checksum -TimeoutSec 30
    $line = [IO.File]::ReadAllText($checksum).Trim()
    $filename = "FreeRGB-v$Version-windows-x64.zip"
    if ($line -notmatch ('^([a-fA-F0-9]{64})  ' + [regex]::Escape($filename) + '$')) { throw 'Checksum da release inválido.' }
    $expected = $Matches[1]
    Invoke-WebRequest -UseBasicParsing -Uri $ZipUrl -OutFile $archive -TimeoutSec 300
    $stream = [IO.File]::OpenRead($archive)
    $sha = [Security.Cryptography.SHA256]::Create()
    try { $actualHash = [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-', '') }
    finally { $stream.Dispose(); $sha.Dispose() }
    if ($actualHash -ne $expected) { throw 'O download falhou na verificação SHA-256.' }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($archive)
    try {
        $payload = Join-Path $Stage 'payload'
        [IO.Directory]::CreateDirectory($payload) | Out-Null
        # Extract only runtime files; never allow ZIP paths to choose destinations.
        foreach ($name in @('FreeRGB.exe', 'PawnIOLib.dll')) {
            $entries = @($zip.Entries | Where-Object { $_.FullName -ceq $name })
            if ($entries.Count -ne 1 -or $entries[0].Length -le 0 -or $entries[0].Length -gt 200MB) { throw "Arquivo obrigatório inválido: $name" }
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entries[0], (Join-Path $payload $name), $false)
        }
    } finally { $zip.Dispose() }
    $info = [Diagnostics.FileVersionInfo]::GetVersionInfo((Join-Path $payload 'FreeRGB.exe'))
    $actual = '{0}.{1}.{2}.{3}' -f $info.FileMajorPart, $info.FileMinorPart, $info.FileBuildPart, $info.FilePrivatePart
    if ([version]$actual -ne [version]"$Version.0") { throw 'A versão do executável não corresponde à release.' }
} catch {
    [Console]::Error.Write($_.Exception.Message)
    exit 1
}
