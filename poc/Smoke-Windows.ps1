# Real-process smoke; opens a window via IPC. No toast or registry operations.
param([switch]$CrashFirst, [string]$TargetDir = 'target', [ValidateSet('debug','release')][string]$Configuration = 'release')

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$pocExe = Join-Path (Join-Path $repoRoot $TargetDir) ($Configuration + '/career-tracker-poc.exe')
if (!(Test-Path -LiteralPath $pocExe)) { throw 'Run cargo build --workspace --release --locked first.' }
if (@(Get-Process -Name career-tracker,career-tracker-poc -ErrorAction SilentlyContinue).Count -ne 0) {
    throw 'Quit the existing POC first; this smoke must own its primary process.'
}
$smokeRoot = Join-Path $repoRoot ('target/smoke ' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $smokeRoot | Out-Null
function Invoke-PocCommand([string]$Arguments, [string]$Label) {
    $stdoutFile = Join-Path $smokeRoot ($Label + '.stdout.log')
    $stderrFile = Join-Path $smokeRoot ($Label + '.stderr.log')
    $commandProcess = Start-Process -FilePath $pocExe -ArgumentList $Arguments -WindowStyle Hidden -Wait -PassThru -RedirectStandardOutput $stdoutFile -RedirectStandardError $stderrFile
    if ($commandProcess.ExitCode -ne 0 -or (Get-Content -LiteralPath $stderrFile -Raw)) {
        throw "POC command $Label failed (exit $($commandProcess.ExitCode)); see $smokeRoot"
    }
    Get-Content -LiteralPath $stdoutFile -Raw
}
if ($CrashFirst) {
    $initialProbe = (Invoke-PocCommand ('--self-check --data-dir "' + $smokeRoot + '"') 'initial-probe').Trim()
    $crashArguments = '--background --smoke-seconds 30 --data-dir "' + $smokeRoot + '"'
    $crashProcess = Start-Process -FilePath $pocExe -ArgumentList $crashArguments -WindowStyle Normal -PassThru -RedirectStandardOutput (Join-Path $smokeRoot 'crash.stdout.log') -RedirectStandardError (Join-Path $smokeRoot 'crash.stderr.log')
    try {
        Start-Sleep -Seconds 1
        $crashProcess.Refresh()
        if ($crashProcess.HasExited) { throw 'Primary exited before the crash test.' }
        Invoke-PocCommand ('--new-application --data-dir "' + $smokeRoot + '"') 'before-crash-ipc' | Out-Null
        $crashDeadline = [datetime]::UtcNow.AddSeconds(6)
        do {
            Start-Sleep -Milliseconds 250
            $crashProcess.Refresh()
        } while (!$crashProcess.HasExited -and $crashProcess.MainWindowHandle -eq 0 -and [datetime]::UtcNow -lt $crashDeadline)
        if ($crashProcess.MainWindowHandle -eq 0) { throw 'No primary window before the crash.' }
    } finally {
        # This PID was created above with only synthetic data. Never stop another process.
        if (!$crashProcess.HasExited) { Stop-Process -Id $crashProcess.Id }
        if (!$crashProcess.WaitForExit(5000)) { throw 'Synthetic crash process did not terminate.' }
    }
    $reopenedProbe = (Invoke-PocCommand ('--self-check --data-dir "' + $smokeRoot + '"') 'reopened-probe').Trim()
    if ($initialProbe -ne $reopenedProbe) { throw 'SQLite probe did not survive the forced process termination.' }
    Write-Output 'PASS: synthetic process forcibly terminated; SQLite row survived. Restarting with the same data directory.'
}
$stdoutPath = Join-Path $smokeRoot 'stdout.log'
$stderrPath = Join-Path $smokeRoot 'stderr.log'
$pocArguments = '--background --smoke-seconds 10 --data-dir "' + $smokeRoot + '"'
# This test intentionally opens an interactive window through IPC. SW_HIDE would
# hide the first window at process startup and invalidate the visibility check.
$primary = Start-Process -FilePath $pocExe -ArgumentList $pocArguments -WindowStyle Normal -PassThru -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath
try {
    Start-Sleep -Seconds 1
    $primary.Refresh()
    if ($primary.HasExited) { throw 'Primary exited before the IPC test.' }
    if ($primary.MainWindowHandle -ne 0) { throw 'Background startup exposed a main window.' }
    Invoke-PocCommand ('--new-application --data-dir "' + $smokeRoot + '"') 'secondary-ipc' | Out-Null
    $deadline = [datetime]::UtcNow.AddSeconds(6)
    do {
        Start-Sleep -Milliseconds 250
        $primary.Refresh()
    } while (!$primary.HasExited -and $primary.MainWindowHandle -eq 0 -and [datetime]::UtcNow -lt $deadline)
    if ($primary.MainWindowHandle -eq 0) { throw 'IPC did not expose a visible window within six seconds.' }
    Write-Output 'Background startup and IPC window creation confirmed.'
} finally {
    if (!$primary.WaitForExit(20000)) {
        # Only the synthetic process created by this invocation is terminated.
        Stop-Process -Id $primary.Id
        throw 'Primary failed to terminate automatically; its own PID was stopped.'
    }
}
if ($primary.ExitCode -ne 0) { throw "Primary smoke failed: $($primary.ExitCode). See $smokeRoot" }
$stdoutText = Get-Content -LiteralPath $stdoutPath -Raw
$stderrText = Get-Content -LiteralPath $stderrPath -Raw
if ($stdoutText -notmatch 'POC tray rectangle confirmed by Windows Shell') { throw 'Windows Shell did not confirm the tray.' }
if ($stderrText) { throw "Unexpected stderr: $stderrText" }
Write-Output "PASS: primary exit 0, tray confirmed, no stderr. Synthetic evidence: $smokeRoot"
