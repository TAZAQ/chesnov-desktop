# Run a focused edit/test cycle with the existing incremental Bevy cache.
[CmdletBinding()]
param(
    [Parameter(Position=0)][ValidatePattern('^[A-Za-z0-9_:]+$')]
    [string]$Filter = 'library::reader::',
    [switch]$Gpu,
    [string]$Book,
    [switch]$Play
)

$ErrorActionPreference = 'Stop'
$previous = $env:CHESNOV_TEST_PDF
if ($Book) {
    $file = Get-Item -LiteralPath $Book
    if ($file.Extension -ne '.pdf' -or $file.PSIsContainer) { throw 'Expected a local PDF' }
    if ($Filter -ne 'library::reader::') { throw 'Use -Book with the reader tests' }
    $Gpu = $true
}

Push-Location (Join-Path $PSScriptRoot '..')
try {
    if ($Book) { $env:CHESNOV_TEST_PDF = $file.FullName }
    $arguments = @('quick', $Filter, '--nocapture')
    if ($Gpu) { $arguments += '--include-ignored' }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $passed = 0
    cargo @arguments | ForEach-Object {
        if ($_ -match '^test result: ok\. (\d+) passed') { $passed += [int]$Matches[1] }
        Write-Host $_
    }
    if ($LASTEXITCODE) { throw "cargo quick failed with $LASTEXITCODE" }
    if (-not $passed) { throw "No tests ran for '$Filter'" }
    $tests = $timer.Elapsed.TotalSeconds
    if ($Play) {
        cargo quick-build
        if ($LASTEXITCODE) { throw "cargo quick-build failed with $LASTEXITCODE" }
    }
    $result = [ordered]@{
        utc = [DateTime]::UtcNow.ToString('o')
        filter = $Filter
        gpu = [bool]$Gpu
        passed = $passed
        testsSeconds = [Math]::Round($tests, 2)
        buildSeconds = if ($Play) { [Math]::Round(($timer.Elapsed.TotalSeconds - $tests), 2) } else { 0 }
    }
    New-Item -ItemType Directory -Force target | Out-Null
    $result | ConvertTo-Json -Compress | Add-Content -Encoding utf8 -LiteralPath target/iteration.jsonl
    [PSCustomObject]$result
} finally {
    $env:CHESNOV_TEST_PDF = $previous
    Pop-Location
}
