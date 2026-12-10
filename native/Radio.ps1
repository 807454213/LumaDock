# Run with 64-bit Windows PowerShell 5.1. Each command produces one JSON line.
$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
[Console]::InputEncoding = $utf8
[Console]::OutputEncoding = $utf8

function Wait-RadioOperation($operation, $converter) {
    $task = $converter.Invoke($null, @($operation))
    return $task.GetAwaiter().GetResult()
}

function Get-RadioState($devices, $kind) {
    $state = $null
    foreach ($device in $devices) {
        if ($device.Kind -ne $kind) { continue }
        if ($device.State -eq 'On') { return $true }
        if ($device.State -in 'Off', 'Disabled') { $state = $false }
    }
    return $state
}

try {
    Add-Type -AssemblyName System.Runtime.WindowsRuntime
    $radio = [Windows.Devices.Radios.Radio,Windows.Devices,ContentType=WindowsRuntime]
    $radioState = [Windows.Devices.Radios.RadioState,Windows.Devices,ContentType=WindowsRuntime]
    $asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
        $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Count -eq 1 -and
        $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
    } | Select-Object -First 1
    $listTask = $asTask.MakeGenericMethod($radio.GetMethod('GetRadiosAsync').ReturnType.GetGenericArguments())
    $statusTask = $asTask.MakeGenericMethod($radio.GetMethod('RequestAccessAsync').ReturnType.GetGenericArguments())
    $available = $true
} catch {
    $available = $false
}

while ($null -ne ($line = [Console]::ReadLine())) {
    $result = [ordered]@{ wifi = $null; bluetooth = $null; error = $null }
    try {
        if (!$available) {
            $result.error = 'unavailable'
        } else {
            $devices = @(Wait-RadioOperation ($radio::GetRadiosAsync()) $listTask)
            $result.wifi = Get-RadioState $devices 'WiFi'
            $result.bluetooth = Get-RadioState $devices 'Bluetooth'

            if ($line -match '^(wifi|bluetooth) ([01])$') {
                $kind = $Matches[1]
                $wanted = if ($Matches[2] -eq '1') { $radioState::On } else { $radioState::Off }
                $targets = @($devices | Where-Object { $_.Kind -eq $kind })
                if (!$targets.Count) {
                    $result.error = 'no-device'
                } elseif ($targets.Where({ $_.State -ne $wanted }).Count) {
                    # Only an explicit change may display the Windows permission prompt.
                    $access = Wait-RadioOperation ($radio::RequestAccessAsync()) $statusTask
                    if ($access -ne 'Allowed') {
                        $result.error = 'access-denied'
                    } else {
                        foreach ($device in $targets) {
                            if ($device.State -eq $wanted) { continue }
                            $status = Wait-RadioOperation ($device.SetStateAsync($wanted)) $statusTask
                            if ($status -ne 'Allowed') { $result.error = 'change-denied' }
                        }
                        $result.wifi = Get-RadioState $devices 'WiFi'
                        $result.bluetooth = Get-RadioState $devices 'Bluetooth'
                    }
                }
            } elseif ($line -ne 'get') {
                $result.error = 'invalid-command'
            }
        }
    } catch {
        $result.error = 'operation-failed'
    }
    [Console]::WriteLine(($result | ConvertTo-Json -Compress))
}
