# Own-process native verification. Does not validate pixels or real Windows DPI.
param([string]$TargetDir = 'target')
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
$appExe = Join-Path (Join-Path $repoRoot $TargetDir) 'debug/career-tracker.exe'
if (!(Test-Path -LiteralPath $appExe)) { throw 'Build the workspace first.' }
$probeRoot = Join-Path $repoRoot ('target/shell-probe ' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $probeRoot | Out-Null
foreach ($scenario in @('normal','error')) {
    $dataPath = Join-Path $probeRoot $scenario
    $arguments = '--verify-shell --data-dir "' + $dataPath + '"'
    if ($scenario -eq 'error') {
        Set-Content -LiteralPath $dataPath -Value 'Synthetic file prevents directory initialization.'
        $arguments += ' --expect-load-error'
    }
    $stdout = Join-Path $probeRoot ($scenario + '.stdout.log')
    $stderr = Join-Path $probeRoot ($scenario + '.stderr.log')
    $process = Start-Process -FilePath $appExe -ArgumentList $arguments -WindowStyle Normal -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    if (!$process.WaitForExit(35000)) { Stop-Process -Id $process.Id; throw 'Own verification process timed out.' }
    $output = Get-Content -LiteralPath $stdout -Raw
    $errorOutput = Get-Content -LiteralPath $stderr -Raw
    if ($process.ExitCode -ne 0 -or $errorOutput -or $output -notmatch 'PASS: native shell') { throw "Shell $scenario failed (exit $($process.ExitCode)); evidence: $probeRoot; $output $errorOutput" }
    Write-Output $output
}
Write-Output "PASS: both native shell scenarios. Evidence: $probeRoot"
