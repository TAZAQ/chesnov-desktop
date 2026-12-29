# Always use local substitutes. This test must never touch System Restore.
$ErrorActionPreference = 'Stop'
$state = @{}
function Checkpoint-Computer($Description, $RestorePointType) {
    if ($RestorePointType -ne 'MODIFY_SETTINGS') { throw 'Unexpected type' }
    $state.label = $Description
}
function Get-ComputerRestorePoint {
    [pscustomobject]@{ SequenceNumber = 1; Description = 'old' }
    if ($state.label -and $state.number) {
        [pscustomobject]@{ SequenceNumber = $state.number; Description = $state.label }
    }
}

$state.label = $null
$state.number = 2
$point = & "$PSScriptRoot/../scripts/New-RestorePoint.ps1"
if ($point.SequenceNumber -ne 2) { throw 'New point missing' }

# 0 simulates a silent no-op, 1 an existing restore point number.
foreach ($number in 0, 1) {
    $state.label = $null
    $state.number = $number
    try {
        & "$PSScriptRoot/../scripts/New-RestorePoint.ps1"
        throw "Invalid restore point accepted ($number)"
    } catch {
        if ($_.Exception.Message -notlike 'No new restore point verified*') { throw }
    }
}
Write-Host 'Restore point verification passed with simulated Windows commands.'
