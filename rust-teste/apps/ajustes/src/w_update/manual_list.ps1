$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

function Get-ManualUpdateCandidate ($update, $blocked) {
    $kind = Get-ManualUpdateKind $update $blocked
    if (!$kind) {
        return
    }
    $id = [guid]::Empty
    $revision = 0
    if (![guid]::TryParseExact($update.Identity.UpdateID, 'D', [ref]$id) -or $id -eq [guid]::Empty -or
        ![int]::TryParse([string]$update.Identity.RevisionNumber, [ref]$revision) -or $revision -le 0 -or
        [string]::IsNullOrWhiteSpace($update.Title)) {
        return
    }
    $accepted = $update.EulaAccepted -eq $true
    $license = if ($accepted) { '' } else { [string]$update.EulaText }
    $candidate = [ordered]@{
        id = $id.ToString('D')
        revision = $revision
        title = [string]$update.Title
        kind = $kind
        downloaded = $update.IsDownloaded -eq $true
        licenseAccepted = $accepted
        license = $license
        licenseDigest = if ($accepted) { '' } else { Get-LicenseDigest $license }
        driverClass = ''
        driverProvider = ''
        driverModel = ''
        driverDate = ''
    }
    if ($kind -eq 'driver') {
        $candidate.driverClass = [string]$update.DriverClass
        try { $candidate.driverProvider = [string]$update.DriverProvider } catch {}
        try { $candidate.driverModel = [string]$update.DriverModel } catch {}
        try {
            $date = $update.DriverVerDate
            if ($date -is [DateTime] -and $date.Year -gt 1900) {
                $candidate.driverDate = $date.ToString('yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture)
            }
        } catch {}
    }
    return $candidate
}

try {
    $searchOnline = $online -is [bool] -and $online
    if ($searchOnline -and (Test-UpdatePaused)) {
        exit 19
    }
    $blocked = Get-BlockedUpdateKinds
    $criteria = @(
        foreach ($kind in 'software', 'optional', 'driver') {
            if (!$blocked[$kind]) {
                "(IsInstalled=0 and IsHidden=0 and $(Get-ManualUpdateFilter $kind))"
            }
        }
    ) -join ' or '
    $session = New-Object -ComObject Microsoft.Update.Session
    $session.ClientApplicationID = 'WacOS.SystemSettings'
    $searcher = $session.CreateUpdateSearcher()
    $searcher.CanAutomaticallyUpgradeService = $false
    $searcher.Online = $searchOnline
    $search = $searcher.Search($criteria)
    if ($search.ResultCode -ne 2) {
        exit 15
    }
    $updates = @(
        foreach ($update in $search.Updates) {
            try {
                Get-ManualUpdateCandidate $update $blocked
            } catch {}
        }
    )
    ConvertTo-Json -InputObject $updates -Depth 3 -Compress
} catch {
    exit 15
}
