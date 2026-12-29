param([Parameter(Mandatory)][string]$Stage, [Parameter(Mandatory)][string]$Executable,
      [Parameter(Mandatory)][int]$ParentId, [switch]$Tray, [switch]$StreamDeck,
      [switch]$NoRestart)
$ErrorActionPreference = 'Stop'
$destination = Split-Path -Parent $Executable
$Stage = [IO.Path]::GetFullPath($Stage)
$destination = [IO.Path]::GetFullPath($destination)
if ((Split-Path -Parent $Stage) -ne $destination -or (Split-Path -Leaf $Stage) -notmatch '^\.freergb-update-[0-9]+-[0-9]+$') {
    throw 'Diretório temporário de atualização inválido.'
}
$backup = Join-Path $Stage 'backup'
$changed = @()
$replaced = $false
$parentExited = $false
function Restart-FreeRGB {
    if ($NoRestart) { return }
    $arguments = @()
    if ($Tray) { $arguments += '--tray' }
    if ($StreamDeck) { $arguments += '--stream-deck' }
    $options = @{ FilePath = $Executable; WorkingDirectory = $destination; WindowStyle = 'Hidden' }
    if ($arguments.Count) { $options.ArgumentList = $arguments }
    $started = Start-Process @options -PassThru
    if ($started.WaitForExit(3000)) { throw 'A nova instância encerrou antes de concluir a inicialização.' }
}
try {
    if ($ParentId -gt 0) {
        $parentProcess = Get-Process -Id $ParentId
        # Acquire a process handle before acknowledging readiness (PID reuse safe).
        $null = $parentProcess.Handle
        [IO.File]::WriteAllText((Join-Path $Stage 'ready'), 'ready')
        if (-not $parentProcess.WaitForExit(120000)) { throw 'O aplicativo não encerrou a tempo. Nenhum arquivo foi alterado.' }
    }
    $parentExited = $true
    [IO.Directory]::CreateDirectory($backup) | Out-Null
    $files = @(@{Name='FreeRGB.exe'; Target=$Executable}, @{Name='PawnIOLib.dll'; Target=(Join-Path $destination 'PawnIOLib.dll')})
    # Back up everything before touching the installation.
    foreach ($file in $files) {
        if (-not (Test-Path -LiteralPath $file.Target -PathType Leaf)) { throw "Arquivo instalado ausente: $($file.Name)" }
        Copy-Item -LiteralPath $file.Target -Destination (Join-Path $backup $file.Name)
    }
    foreach ($file in $files) {
        # Renaming fails safely when another process still has a library open.
        $old = $file.Target + '.freergb-old'
        if (Test-Path -LiteralPath $old) { throw "Há uma atualização anterior pendente: $old" }
        Move-Item -LiteralPath $file.Target -Destination $old
        $changed += $file
        Copy-Item -LiteralPath (Join-Path $Stage "payload/$($file.Name)") -Destination $file.Target
    }
    Restart-FreeRGB
    $replaced = $true
    Remove-Item -LiteralPath (Join-Path $destination 'update-error.log') -ErrorAction SilentlyContinue
    foreach ($file in $changed) { Remove-Item -LiteralPath ($file.Target + '.freergb-old') -ErrorAction SilentlyContinue }
} catch {
    $failure = $_.Exception.Message
    $rollbackErrors = @()
    foreach ($file in $changed) {
        try {
            if (Test-Path -LiteralPath $file.Target) { Remove-Item -LiteralPath $file.Target }
            Move-Item -LiteralPath ($file.Target + '.freergb-old') -Destination $file.Target
        } catch { $rollbackErrors += $_.Exception.Message }
    }
    $message = "Falha na atualização: $failure"
    if ($rollbackErrors.Count) { $message += " Restauração incompleta. Backup em $backup. " + ($rollbackErrors -join '; ') }
    [IO.File]::WriteAllText((Join-Path $destination 'update-error.log'), $message)
    if (-not $NoRestart) {
        if ($parentExited -and -not $rollbackErrors.Count) { try { Restart-FreeRGB } catch {} }
        Add-Type -AssemblyName PresentationFramework
        [System.Windows.MessageBox]::Show($message, 'FreeRGB') | Out-Null
    }
    exit 1
}
# Keep failed stages and backups available for recovery; successful runs clean up.
if ($replaced) { Remove-Item -LiteralPath $Stage -Recurse -Force -ErrorAction SilentlyContinue }
