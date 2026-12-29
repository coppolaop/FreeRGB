param([switch]$ExperimentalSoftwareMode)
$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$destination = Join-Path $root 'target\streamdeck-prototype'
$captureExe = Join-Path $destination 'FreeRGB-StreamDeck-Keys.exe'
$log = Join-Path $destination 'freergb-startup.log'
if (!(Test-Path -LiteralPath $captureExe)) { throw "Ponte ausente: $captureExe. Execute build.ps1." }
# One supervisor per user; scheduled tasks also use IgnoreNew.
$mutex = New-Object System.Threading.Mutex($false, 'Local\FreeRGB.StreamDeck.Startup')
if (!$mutex.WaitOne(0)) { $mutex.Dispose(); exit }
try {
    while ($true) {
        try {
            # The FreeRGB task can start later than this one after logon.
            $free = Get-Process FreeRGB -ErrorAction SilentlyContinue
            $capture = Get-Process FreeRGB-StreamDeck-Keys -ErrorAction SilentlyContinue
            $hostProcess = Get-Process iCUE -ErrorAction SilentlyContinue
            if ($free -and !$capture -and !$hostProcess) {
                $launch = @{ FilePath=$captureExe; WorkingDirectory=$destination; WindowStyle='Hidden'; PassThru=$true }
                if ($ExperimentalSoftwareMode) { $launch.ArgumentList = '--experimental-software-mode' }
                $child = Start-Process @launch
                Add-Content -LiteralPath $log -Value "$(Get-Date -Format o) Ponte iniciada: PID $($child.Id)"
            }
        } catch {
            Add-Content -LiteralPath $log -Value "$(Get-Date -Format o) $($_.Exception.Message)"
        }
        Start-Sleep -Seconds 5
    }
} finally {
    $mutex.ReleaseMutex()
    $mutex.Dispose()
}
