# SPDX-License-Identifier: GPL-2.0-only
# Experiment: which report lengths does the Windows HID class driver pass through?
# Three phases, each with report 0x12 exposed in a shared vendor collection. Must run elevated.
#   A  declared 7 bytes, multitouch off   -> plain 8-byte movement reports (positive control)
#   B  declared 7 bytes, multitouch on    -> touch reports are LONGER than declared
#   C  declared 133 bytes, multitouch on  -> all reports are SHORTER than declared
# The pointer is frozen throughout; the previous record is restored at the end.
param(
    [Parameter(Mandatory)] [string] $Address,
    [Parameter(Mandatory)] [string] $Record7,
    [Parameter(Mandatory)] [string] $Record133,
    [Parameter(Mandatory)] [string] $RestoreRecord,
    [Parameter(Mandatory)] [string] $HidProbe,
    [int] $Seconds = 15,
    [string] $Log = "$env:TEMP\multi_trial.log"
)
$ErrorActionPreference = 'Continue'
$apply = Join-Path $PSScriptRoot 'apply_sdp.ps1'

function Send-Mode([string] $value) {
    foreach ($try in 1..25) {
        $r = & $HidProbe setfeature 1 F1 02 $value
        if ($r -match 'accepted') { return "mode $value accepted on try $try" }
        Start-Sleep -Milliseconds 800
    }
    "mode $value NOT accepted: $($r | Select-Object -Last 1)"
}

try {
    & {
        & $apply -Address $Address -Record $Record7 -Log "$Log.apply"
        Start-Sleep -Seconds 4
        '=== PHASE A: declared 7, multitouch off ==='
        Send-Mode '00'
        [console]::Beep(880, 250)
        & $HidProbe watch 0 $Seconds
        '=== PHASE B: declared 7, multitouch on ==='
        Send-Mode '01'
        [console]::Beep(880, 250)
        & $HidProbe watch 0 $Seconds
        & $apply -Address $Address -Record $Record133 -Log "$Log.apply"
        Start-Sleep -Seconds 4
        '=== PHASE C: declared 133, multitouch on ==='
        Send-Mode '01'
        [console]::Beep(880, 250)
        & $HidProbe watch 0 $Seconds
    } *> $Log
}
finally {
    & $apply -Address $Address -Record $RestoreRecord -Log "$Log.restore"
    [console]::Beep(440, 500)
}
