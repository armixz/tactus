# SPDX-License-Identifier: GPL-2.0-only
# Experiment helper: write a (patched or original) SDP record into the Bluetooth cache and restart the
# device's HID stack so Windows re-reads it. Must run elevated.
#
#   apply_sdp.ps1 -Address 3ca6f6d2e9c7 -Record patched.bin -Log out.log
param(
    [Parameter(Mandatory)] [string] $Address,
    [Parameter(Mandatory)] [string] $Record,
    [string] $Log = "$env:TEMP\apply_sdp.log"
)
$ErrorActionPreference = 'Continue'
& {
    $key = "HKLM:\SYSTEM\CurrentControlSet\Services\BTHPORT\Parameters\Devices\$Address\CachedServices"
    $bytes = [IO.File]::ReadAllBytes($Record)
    Set-ItemProperty -Path $key -Name '00010000' -Value $bytes -Type Binary
    "wrote $($bytes.Length) bytes to $key"
    $dev = Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -like "BTHENUM\{00001124-*" -and $_.InstanceId -like "*$Address*" }
    foreach ($d in $dev) {
        "restarting $($d.InstanceId)"
        pnputil /restart-device "$($d.InstanceId)"
    }
} *> $Log
