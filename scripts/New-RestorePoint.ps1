#Requires -Version 5.1
# Run manually in elevated Windows PowerShell before changing Windows.
$ErrorActionPreference = 'Stop'
$label = "chesnov-desktop-$([guid]::NewGuid())"
$previous = @(Get-ComputerRestorePoint | Select-Object -ExpandProperty SequenceNumber)
Checkpoint-Computer -Description $label -RestorePointType MODIFY_SETTINGS
$created = @(Get-ComputerRestorePoint | Where-Object {
    $_.Description -eq $label -and $_.SequenceNumber -notin $previous
})
if ($created.Count -ne 1) {
    throw 'No new restore point verified. Stop before changing Windows. Check System Protection and the restore point interval.'
}
$created | Select-Object SequenceNumber, CreationTime, Description
