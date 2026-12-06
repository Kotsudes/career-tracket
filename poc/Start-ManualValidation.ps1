# Starts exactly one isolated, installed POC for an actual human observation.
param(
    [ValidateSet('Window', 'Sleep', 'Suppressed')]
    [string]$Scenario = 'Window'
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
$pocExe = Join-Path $env:LOCALAPPDATA 'CareerTrackerPhase0\career-tracker.exe'
if (!(Test-Path -LiteralPath $pocExe)) { throw 'Installed POC is absent.' }
if (@(Get-Process career-tracker -ErrorAction SilentlyContinue).Count -ne 0) {
    throw 'Quit the existing POC through its tray menu before starting this scenario.'
}
$probeRoot = Join-Path $repoRoot ('target/manual-' + $Scenario.ToLowerInvariant() + ' ' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $probeRoot | Out-Null
$arguments = '--data-dir "' + $probeRoot + '"'
$delaySeconds = $null
if ($Scenario -eq 'Sleep') {
    $delaySeconds = 120
    $arguments += ' --background --reminder --reminder-delay-seconds 120'
} elseif ($Scenario -eq 'Suppressed') {
    $delaySeconds = 30
    $arguments += ' --reminder --reminder-delay-seconds 30'
}
$startedAt = [DateTimeOffset]::UtcNow
$process = Start-Process -FilePath $pocExe -ArgumentList $arguments -WindowStyle Normal -PassThru -RedirectStandardOutput (Join-Path $probeRoot 'stdout.log') -RedirectStandardError (Join-Path $probeRoot 'stderr.log')
Start-Sleep -Seconds 1
$process.Refresh()
if ($process.HasExited) { throw "POC exited before manual observation (exit $($process.ExitCode)); see $probeRoot" }
[pscustomobject]@{
    Scenario = $Scenario
    ProcessId = $process.Id
    Executable = $pocExe
    DataDirectory = $probeRoot
    StartedAtUtc = $startedAt.ToString('o')
    ReminderDelaySeconds = $delaySeconds
    Status = 'Awaiting human observation; no manual validation inferred'
} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $probeRoot 'session.json') -Encoding UTF8
Write-Output "Manual scenario $Scenario started; PID $($process.Id). Evidence: $probeRoot"
if ($Scenario -eq 'Sleep') {
    Write-Output 'Put Windows to sleep now, keep it asleep for at least three minutes, then resume and inspect the POC toast and tray.'
} elseif ($Scenario -eq 'Suppressed') {
    Write-Output 'Inspect the reminder after thirty seconds with Do not disturb enabled manually. Restore the original Windows setting afterward.'
} else {
    Write-Output 'Inspect keyboard/focus, themes, resize/DPI and actual tray commands. Quit through the tray when finished.'
}
Write-Output 'Autostart and Windows settings were not changed. This process stays active until Quit is chosen.'
