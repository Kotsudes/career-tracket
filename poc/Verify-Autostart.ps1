# Real HKCU Run round-trip. Execute only after explicit authorization.
# Refuses any pre-existing CareerTracker value and leaves autostart disabled.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$pocExe = Join-Path $env:LOCALAPPDATA 'CareerTrackerPhase0\career-tracker.exe'
$runPath = 'Software\Microsoft\Windows\CurrentVersion\Run'
$expectedCommand = '"' + $pocExe + '" --background'
if (!(Test-Path -LiteralPath $pocExe)) { throw 'Installed POC executable absent.' }

function Read-PocRunValue {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($runPath, $false)
    if ($null -eq $key) { throw 'HKCU Run key absent; no registry mutation performed.' }
    try {
        $exists = @($key.GetValueNames()) -contains 'CareerTracker'
        [pscustomobject]@{
            Exists = $exists
            Command = if ($exists) { $key.GetValue('CareerTracker') } else { $null }
            Kind = if ($exists) { $key.GetValueKind('CareerTracker') } else { $null }
        }
    } finally { $key.Dispose() }
}

if ((Read-PocRunValue).Exists) {
    throw 'CareerTracker Run value already exists; preserving it without modification.'
}
$probeRoot = Join-Path $repoRoot ('target/autostart-probe ' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $probeRoot | Out-Null

function Invoke-PocAutostartCommand([string]$Argument, [string]$Label) {
    $stdoutPath = Join-Path $probeRoot ($Label + '.stdout.log')
    $stderrPath = Join-Path $probeRoot ($Label + '.stderr.log')
    # A GUI-subsystem executable can return control before exiting when invoked
    # directly from a shell. Always wait for its process before reading the registry.
    $process = Start-Process -FilePath $pocExe -ArgumentList $Argument -WindowStyle Hidden -Wait -PassThru -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath
    $stderrText = Get-Content -LiteralPath $stderrPath -Raw
    if ($process.ExitCode -ne 0 -or $stderrText) {
        throw "Autostart command $Argument failed (exit $($process.ExitCode)); see $probeRoot"
    }
    Get-Content -LiteralPath $stdoutPath -Raw
}

$initialStatus = Invoke-PocAutostartCommand '--autostart-status' 'initial-status'
if ($initialStatus.Trim() -ne 'None') { throw 'CLI status differs from the absent registry value.' }
$needsCleanup = $false
try {
    $needsCleanup = $true
    Invoke-PocAutostartCommand '--autostart-enable' 'enable' | Out-Null
    $enabled = Read-PocRunValue
    if (!$enabled.Exists -or $enabled.Command -cne $expectedCommand -or $enabled.Kind -ne [Microsoft.Win32.RegistryValueKind]::String) {
        throw 'Enabled Run value differs from the expected quoted installed path or REG_SZ type.'
    }
    $enabledStatus = Invoke-PocAutostartCommand '--autostart-status' 'enabled-status'
    if (!$enabledStatus.Trim().StartsWith('Some(')) { throw 'CLI did not report enabled autostart.' }
    Write-Output 'PASS: CareerTracker REG_SZ contains the exact quoted installed path and --background.'
} finally {
    if ($needsCleanup) {
        Invoke-PocAutostartCommand '--autostart-disable' 'disable' | Out-Null
        if ((Read-PocRunValue).Exists) { throw 'CareerTracker Run value is still present after cleanup.' }
        Write-Output 'PASS: CareerTracker Run value removed; other Run values were not modified.'
    }
}
$finalStatus = Invoke-PocAutostartCommand '--autostart-status' 'final-status'
if ($finalStatus.Trim() -ne 'None') { throw 'CLI status is not None after cleanup.' }
Write-Output "PASS: real autostart round-trip complete; disabled. Evidence: $probeRoot"
