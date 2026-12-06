# Native GPUI event verification; opens/recreates only this POC's window.
param([string]$TargetDir = 'target', [ValidateSet('debug','release')][string]$Configuration = 'release')
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
$pocExe = Join-Path (Join-Path $repoRoot $TargetDir) ($Configuration + '/career-tracker-poc.exe')
if (!(Test-Path -LiteralPath $pocExe)) { throw 'Run cargo build --workspace --release --locked first.' }
if (@(Get-Process -Name career-tracker,career-tracker-poc -ErrorAction SilentlyContinue).Count -ne 0) {
    throw 'Quit the existing POC first; this verification must own its process.'
}
$probeRoot = Join-Path $repoRoot ('target/ui-probe ' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $probeRoot | Out-Null
$stdoutPath = Join-Path $probeRoot 'stdout.log'
$stderrPath = Join-Path $probeRoot 'stderr.log'
$process = Start-Process -FilePath $pocExe -ArgumentList ('--verify-ui --data-dir "' + $probeRoot + '"') -WindowStyle Normal -PassThru -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath
if (!$process.WaitForExit(30000)) {
    Stop-Process -Id $process.Id
    throw 'Native UI verification exceeded thirty seconds; its own PID was stopped.'
}
$stdoutText = Get-Content -LiteralPath $stdoutPath -Raw
$stderrText = Get-Content -LiteralPath $stderrPath -Raw
Write-Output $stdoutText
if ($stderrText) { Write-Output $stderrText }
if ($process.ExitCode -ne 0) { throw "Native UI verification exit $($process.ExitCode). Evidence: $probeRoot" }
if ($stderrText -or $stdoutText -notmatch 'PASS: native UI verification complete') {
    throw "Native UI verification did not complete cleanly. Evidence: $probeRoot"
}
Write-Output "PASS: native UI process exited cleanly. Evidence: $probeRoot"
