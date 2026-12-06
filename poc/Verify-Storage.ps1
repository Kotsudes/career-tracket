param([string]$TargetDir = 'target')
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
$binaryRoot = Join-Path (Join-Path $repoRoot $TargetDir) 'debug'
$appExe = Join-Path $binaryRoot 'career-tracker.exe'
$pocExe = Join-Path $binaryRoot 'career-tracker-poc.exe'
$probeRoot = Join-Path $repoRoot ('target/storage-probe ' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $probeRoot | Out-Null
function Invoke-Check([string]$Executable,[string]$Arguments,[string]$Label,[int]$ExpectedExit) {
    $stdout = Join-Path $probeRoot ($Label + '.stdout.log')
    $stderr = Join-Path $probeRoot ($Label + '.stderr.log')
    $process = Start-Process -FilePath $Executable -ArgumentList $Arguments -WindowStyle Hidden -Wait -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    if ($process.ExitCode -ne $ExpectedExit) { throw "$Label exit $($process.ExitCode), expected $ExpectedExit; see $probeRoot" }
    if ($ExpectedExit -eq 0 -and (Get-Content -LiteralPath $stderr -Raw)) { throw "$Label emitted stderr; see $probeRoot" }
    Get-Content -LiteralPath $stdout -Raw
}
$productRoot = Join-Path $probeRoot 'product'
$pocRoot = Join-Path $probeRoot 'poc'
foreach ($attempt in @(1,2)) {
    $output = Invoke-Check $appExe ('--check-storage --data-dir "' + $productRoot + '"') ('product-' + $attempt) 0
    if ($output -notmatch 'Product storage ready; theme=system; applications=0') { throw 'Unexpected product state' }
    $output = Invoke-Check $pocExe ('--self-check --data-dir "' + $pocRoot + '"') ('poc-' + $attempt) 0
    if ($output -notmatch 'POC synthetic persistent row') { throw 'POC persistence was not confirmed' }
}
$productDb = Join-Path $productRoot 'data/career-tracker.sqlite'
$pocDb = Join-Path $pocRoot 'phase0.sqlite'
$productHash = (Get-FileHash -LiteralPath $productDb -Algorithm SHA256).Hash
$pocHash = (Get-FileHash -LiteralPath $pocDb -Algorithm SHA256).Hash
Invoke-Check $pocExe ('--self-check --data-dir "' + $productRoot + '"') 'poc-refuses-product' 1 | Out-Null
Invoke-Check $appExe ('--check-storage --data-dir "' + $pocRoot + '"') 'product-refuses-poc' 1 | Out-Null
if ((Get-FileHash -LiteralPath $productDb -Algorithm SHA256).Hash -ne $productHash -or (Get-FileHash -LiteralPath $pocDb -Algorithm SHA256).Hash -ne $pocHash) { throw 'Cross-namespace refusal changed a database' }
Write-Output "PASS: separate executable storage, persistence and mutual refusal without mutation. Evidence: $probeRoot"
