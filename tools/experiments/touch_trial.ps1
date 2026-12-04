# SPDX-License-Identifier: GPL-2.0-only
# Experiment: for a short window, expose the Magic Mouse's report 0x12 through a shared vendor collection,
# enable multitouch, record what arrives, then put the previous record back. Must run elevated.
# While the trial record is active Windows does not see a mouse, so the pointer freezes.
param(
    [Parameter(Mandatory)] [string] $Address,
    [Parameter(Mandatory)] [string] $TrialRecord,
    [Parameter(Mandatory)] [string] $RestoreRecord,
    [Parameter(Mandatory)] [string] $HidProbe,
    [int] $Seconds = 30,
    [string] $Log = "$env:TEMP\touch_trial.log"
)
$ErrorActionPreference = 'Continue'
$apply = Join-Path $PSScriptRoot 'apply_sdp.ps1'
try {
    & $apply -Address $Address -Record $TrialRecord -Log "$Log.apply1"
    Start-Sleep -Seconds 5
    & {
        '=== list ==='
        & $HidProbe list
        '=== enable multitouch (retry until the mouse has reconnected) ==='
        [console]::Beep(660, 150)
        foreach ($try in 1..25) {
            $r = & $HidProbe setfeature 1 F1 02 01
            if ($r -match 'accepted') { "accepted on try $try"; break }
            "try ${try}: $($r | Select-Object -Last 1)"
            Start-Sleep -Milliseconds 800
        }
        [console]::Beep(880, 300)
        "=== watch touch collection ${Seconds}s ==="
        & $HidProbe watch 0 $Seconds
        [console]::Beep(440, 300)
    } *> $Log
}
finally {
    & $apply -Address $Address -Record $RestoreRecord -Log "$Log.apply2"
}
