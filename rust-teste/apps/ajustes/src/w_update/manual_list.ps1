$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$regularClassifications = @(
    'e6cf1350-c01b-414d-a61f-263d14d133b4'
    'e0789628-ce08-4437-be74-2495b842f43b'
    '0fa1201d-4330-4fa8-8ae9-b877473b6441'
    '28bc880e-0592-4cbf-8f95-c79b17911d5f'
    'cd5ffd1e-e932-4e3a-bf74-18bf0b1bbd83'
)

function Test-UnattendedUpdate ($update, [int]$depth = 0) {
    if ($depth -gt 32 -or $update.InstallationBehavior.CanRequestUserInput -ne $false) {
        return $false
    }
    foreach ($child in $update.BundledUpdates) {
        if ($child.EulaAccepted -ne $true -or !(Test-UnattendedUpdate $child ($depth + 1))) {
            return $false
        }
    }
    return $true
}

function Test-RegularUpdate ($update) {
    $classifications = @($update.Categories | Where-Object Type -eq 'UpdateClassification' | ForEach-Object CategoryID)
    if (!$classifications.Count -or @($classifications | Where-Object { $_ -notin $regularClassifications }).Count) {
        return $false
    }
    return (Test-UnattendedUpdate $update)
}

function Get-LicenseDigest ([string]$text) {
    $hash = [Security.Cryptography.SHA256]::Create()
    try {
        return ([BitConverter]::ToString($hash.ComputeHash([Text.Encoding]::UTF8.GetBytes($text)))).Replace('-', '').ToLowerInvariant()
    } finally {
        $hash.Dispose()
    }
}

try {
    $session = New-Object -ComObject Microsoft.Update.Session
    $session.ClientApplicationID = 'WacOS.SystemSettings'
    $searcher = $session.CreateUpdateSearcher()
    $searcher.Online = $false
    $searcher.CanAutomaticallyUpgradeService = $false
    $search = $searcher.Search("IsInstalled=0 and IsHidden=0 and Type='Software' and BrowseOnly=0")
    if ($search.ResultCode -ne 2) {
        exit 15
    }
    $updates = @(
        foreach ($update in $search.Updates) {
            if (!(Test-RegularUpdate $update)) {
                continue
            }
            $id = [guid]::Empty
            $revision = 0
            if (![guid]::TryParseExact($update.Identity.UpdateID, 'D', [ref]$id) -or $id -eq [guid]::Empty -or
                ![int]::TryParse([string]$update.Identity.RevisionNumber, [ref]$revision) -or $revision -le 0 -or
                [string]::IsNullOrWhiteSpace($update.Title)) {
                continue
            }
            $accepted = $update.EulaAccepted -eq $true
            $license = if ($accepted) { '' } else { [string]$update.EulaText }
            [ordered]@{
                id = $id.ToString('D')
                revision = $revision
                title = [string]$update.Title
                downloaded = $update.IsDownloaded -eq $true
                licenseAccepted = $accepted
                license = $license
                licenseDigest = if ($accepted) { '' } else { Get-LicenseDigest $license }
            }
        }
    )
    ConvertTo-Json -InputObject $updates -Depth 3 -Compress
} catch {
    exit 15
}
