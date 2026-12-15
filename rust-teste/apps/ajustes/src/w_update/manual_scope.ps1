$regularClassifications = @(
    'e6cf1350-c01b-414d-a61f-263d14d133b4'
    'e0789628-ce08-4437-be74-2495b842f43b'
    '0fa1201d-4330-4fa8-8ae9-b877473b6441'
    '28bc880e-0592-4cbf-8f95-c79b17911d5f'
    'cd5ffd1e-e932-4e3a-bf74-18bf0b1bbd83'
)

$optionalClassifications = $regularClassifications + @(
    '5c9376ab-8ce6-464a-b136-22113dd69801'
    'b54e7d24-7add-428f-8b75-90a396fa584f'
    'b4832bd8-e735-4761-8daf-37f882276dab'
)

$updatePolicyPath = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate'
$managedPolicyPath = 'HKLM:\SOFTWARE\Microsoft\PolicyManager\current\device\Update'

function Get-PolicySettings ($path) {
    if (Test-Path -LiteralPath $path) {
        return Get-ItemProperty -LiteralPath $path
    }
}

function Get-BlockedUpdateKinds {
    $groupPolicy = Get-PolicySettings $updatePolicyPath
    $managedPolicy = Get-PolicySettings $managedPolicyPath
    return @{
        software = $false
        optional = $groupPolicy.SetAllowOptionalContent -eq 0 -or
            ($groupPolicy.SetAllowOptionalContent -eq 1 -and $groupPolicy.AllowOptionalContent -notin 1, 2, 3) -or
            ($null -ne $managedPolicy.AllowOptionalContent -and $managedPolicy.AllowOptionalContent -notin 1, 2, 3)
        driver = $groupPolicy.ExcludeWUDriversInQualityUpdate -eq 1 -or $managedPolicy.ExcludeWUDriversInQualityUpdate -eq 1
    }
}

function Test-UpdatePaused {
    $access = Get-PolicySettings $updatePolicyPath
    $managedPolicy = Get-PolicySettings $managedPolicyPath
    if ($access.DisableWindowsUpdateAccess -eq 1 -or $access.SetDisableUXWUAccess -eq 1 -or $managedPolicy.SetDisableUXWUAccess -eq 1) {
        return $true
    }
    $policy = Get-PolicySettings 'HKLM:\SOFTWARE\Microsoft\WindowsUpdate\UpdatePolicy\Settings'
    if ($policy.PausedQualityStatus -eq 1) {
        return $true
    }
    $ux = Get-PolicySettings 'HKLM:\SOFTWARE\Microsoft\WindowsUpdate\UX\Settings'
    $expires = [DateTimeOffset]::MinValue
    if ([DateTimeOffset]::TryParse([string]$ux.PauseUpdatesExpiryTime, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AssumeUniversal, [ref]$expires)) {
        return $expires -gt [DateTimeOffset]::UtcNow
    }
    return $false
}

function Get-UpdateClassifications ($update) {
    $update.Categories | Where-Object Type -eq 'UpdateClassification' | ForEach-Object CategoryID
}

function Test-DeviceDriver ($update) {
    $class = ([string]$update.DriverClass).Trim().Trim('{', '}')
    if (!$class -or $class -in 'Firmware', 'f2e7dd72-6468-4e36-b6f1-6488f42c1b52') {
        return $false
    }
    try {
        return [string]$update.DriverHardwareID -notlike 'UEFI\*'
    } catch {
        return $true
    }
}

function Test-UnattendedUpdate ($update, $blocked, [int]$depth = 0) {
    if ($depth -gt 32 -or $update.InstallationBehavior.CanRequestUserInput -ne $false) {
        return $false
    }
    foreach ($child in $update.BundledUpdates) {
        if ($child.EulaAccepted -ne $true -or
            (Get-UpdateClassifications $child) -contains '3689bdc8-b205-4af4-8d4a-a63924c5e9d5' -or
            ($child.Type -eq 2 -and ($blocked.driver -or !(Test-DeviceDriver $child))) -or
            ($child.Type -eq 1 -and $child.BrowseOnly -eq $true -and $blocked.optional) -or
            !(Test-UnattendedUpdate $child $blocked ($depth + 1))) {
            return $false
        }
    }
    return $true
}

function Get-ManualUpdateKind ($update, $blocked) {
    if (!(Test-UnattendedUpdate $update $blocked)) {
        return
    }
    if ($update.Type -eq 2 -and !$blocked.driver -and (Test-DeviceDriver $update)) {
        return 'driver'
    }
    if ($update.Type -ne 1 -or $update.BrowseOnly -isnot [bool]) {
        return
    }
    $classifications = @(Get-UpdateClassifications $update)
    if (!$classifications.Count) {
        return
    }
    if ($update.BrowseOnly) {
        if (!$blocked.optional -and !@($classifications | Where-Object { $_ -notin $optionalClassifications }).Count) {
            return 'optional'
        }
    } elseif (!@($classifications | Where-Object { $_ -notin $regularClassifications }).Count) {
        return 'software'
    }
}

function Get-ManualUpdateFilter ([string]$kind) {
    switch ($kind) {
        'software' { "Type='Software' and BrowseOnly=0" }
        'optional' { "Type='Software' and BrowseOnly=1" }
        'driver' { "Type='Driver'" }
    }
}

function Get-LicenseDigest ([string]$text) {
    $hash = [Security.Cryptography.SHA256]::Create()
    try {
        return ([BitConverter]::ToString($hash.ComputeHash([Text.Encoding]::UTF8.GetBytes($text)))).Replace('-', '').ToLowerInvariant()
    } finally {
        $hash.Dispose()
    }
}
