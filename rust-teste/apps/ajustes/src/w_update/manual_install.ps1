$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$env:PSModulePath = Join-Path $PSHOME 'Modules'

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

function Get-ExceptionCodes ($failure) {
    for ($problem = $failure.Exception; $problem; $problem = $problem.InnerException) {
        '{0:X8}' -f [int]$problem.HResult
    }
}

function New-OrchestratorManager {
    try {
        $managerType = [Windows.Management.Update.WindowsUpdateManager, Windows.Management.Update, ContentType=WindowsRuntime]
        return $managerType::new('WacOS.SystemSettings')
    } catch {
        if ($_.FullyQualifiedErrorId -eq 'TypeNotFound' -or
            (Get-ExceptionCodes $_) -contains '80040154' -or (Get-ExceptionCodes $_) -contains '80040111') {
            return $null
        }
        throw
    }
}

function Test-UpdatePaused {
    $accessPolicy = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate'
    if (Test-Path -LiteralPath $accessPolicy) {
        $access = Get-ItemProperty -LiteralPath $accessPolicy
        if ($access.DisableWindowsUpdateAccess -eq 1 -or $access.SetDisableUXWUAccess -eq 1) {
            return $true
        }
    }
    $policy = 'HKLM:\SOFTWARE\Microsoft\WindowsUpdate\UpdatePolicy\Settings'
    if ((Test-Path -LiteralPath $policy) -and (Get-ItemProperty -LiteralPath $policy).PausedQualityStatus -eq 1) {
        return $true
    }
    $ux = 'HKLM:\SOFTWARE\Microsoft\WindowsUpdate\UX\Settings'
    if (Test-Path -LiteralPath $ux) {
        $expires = [DateTimeOffset]::MinValue
        $value = (Get-ItemProperty -LiteralPath $ux).PauseUpdatesExpiryTime
        if ([DateTimeOffset]::TryParse([string]$value, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AssumeUniversal, [ref]$expires)) {
            return $expires -gt [DateTimeOffset]::UtcNow
        }
    }
    return $false
}

function Get-PreflightCode ($installer, $systemInfo, $manager) {
    if (Test-UpdatePaused) {
        return 19
    }
    $pending = $systemInfo.RebootRequired
    $pendingBeforeInstallation = $installer.RebootRequiredBeforeInstallation
    $busy = $installer.IsBusy
    if ($pending -isnot [bool] -or $pendingBeforeInstallation -isnot [bool] -or $busy -isnot [bool]) {
        return 15
    }
    if ($pending -or $pendingBeforeInstallation) {
        return 12
    }
    if ($busy) {
        return 11
    }
    if ($null -ne $manager) {
        $working = $manager.IsWorking
        $scanning = $manager.IsScanning
        if ($working -isnot [bool] -or $scanning -isnot [bool]) {
            return 15
        }
        if ($working -or $scanning) {
            return 11
        }
    }
    return 0
}

function Find-SelectedUpdate ($searcher, [guid]$id, [int]$version, $systemInfo) {
    $found = $searcher.Search("UpdateID='$($id.ToString('D'))' and RevisionNumber=$version and IsInstalled=0 and IsHidden=0 and Type='Software' and BrowseOnly=0")
    if ($found.ResultCode -ne 2) {
        $codes = @($found.Warnings | ForEach-Object { Convert-ResultCode $_.HResult })
        $code = Get-OperationCode $codes $systemInfo
        if ($code) {
            exit $code
        }
        exit 15
    }
    if ($found.Updates.Count -eq 0) {
        exit 10
    }
    if ($found.Updates.Count -ne 1) {
        exit 15
    }
    $update = $found.Updates.Item(0)
    if ($update.Identity.UpdateID -ne $id.ToString('D') -or $update.Identity.RevisionNumber -ne $version) {
        exit 10
    }
    if (!(Test-RegularUpdate $update)) {
        exit 13
    }
    return $update
}

function Convert-ResultCode ($hresult) {
    return '{0:X8}' -f (([long]$hresult) -band 4294967295L)
}

function Get-OperationCode ($codes, $systemInfo) {
    if ($codes -contains '8024A004' -or $codes -contains '80240025' -or
        $codes -contains '8024002E' -or $codes -contains '8024002F') {
        return 19
    }
    if ($codes -contains '80240016' -and $null -ne $systemInfo) {
        try {
            if ($systemInfo.RebootRequired -eq $true) {
                return 12
            }
        } catch {}
    }
    if ($codes -contains '80240009' -or $codes -contains '80240016') {
        return 11
    }
    if ($codes -contains '80240017' -or $codes -contains '00240006') {
        return 10
    }
    if ($codes -contains '8024200A') {
        return 13
    }
    if ($codes -contains '80240023' -or $codes -contains '80240033') {
        return 14
    }
    return 0
}

$selectedId = [guid]::Empty
$selectedRevision = 0
if (![guid]::TryParseExact([string]$updateId, 'D', [ref]$selectedId) -or $selectedId -eq [guid]::Empty -or
    ![int]::TryParse([string]$revision, [ref]$selectedRevision) -or $selectedRevision -le 0 -or
    $acceptLicense -isnot [bool]) {
    exit 13
}

$stage = 15
$locked = $false
$mutex = $null
$systemInfo = $null
try {
    $mutex = [Threading.Mutex]::new($false, 'Global\WacOS.WindowsUpdate.Manual')
    try {
        $locked = $mutex.WaitOne(0)
    } catch [Threading.AbandonedMutexException] {
        $locked = $true
    }
    if (!$locked) {
        exit 11
    }

    $session = New-Object -ComObject Microsoft.Update.Session
    $session.ClientApplicationID = 'WacOS.SystemSettings'
    $systemInfo = New-Object -ComObject Microsoft.Update.SystemInfo
    $installer = $session.CreateUpdateInstaller()
    $manager = New-OrchestratorManager
    $preflight = Get-PreflightCode $installer $systemInfo $manager
    if ($preflight) {
        exit $preflight
    }

    $searcher = $session.CreateUpdateSearcher()
    $searcher.CanAutomaticallyUpgradeService = $false
    $searcher.Online = $true
    $update = Find-SelectedUpdate $searcher $selectedId $selectedRevision $systemInfo
    $preflight = Get-PreflightCode $installer $systemInfo $manager
    if ($preflight) {
        exit $preflight
    }
    if ($update.EulaAccepted -ne $true) {
        $license = [string]$update.EulaText
        if (!$acceptLicense -or [string]::IsNullOrWhiteSpace($license) -or
            $licenseSha256 -notmatch '^[a-f0-9]{64}$' -or (Get-LicenseDigest $license) -ine $licenseSha256) {
            exit 14
        }
        [void]$update.AcceptEula()
        if ($update.EulaAccepted -ne $true) {
            exit 14
        }
    }

    if ($update.IsDownloaded -ne $true) {
        $stage = 16
        $collection = New-Object -ComObject Microsoft.Update.UpdateColl
        [void]$collection.Add($update)
        $downloader = $session.CreateUpdateDownloader()
        $downloader.Updates = $collection
        $download = $downloader.Download()
        $downloadedUpdate = $download.GetUpdateResult(0)
        $codes = @((Convert-ResultCode $download.HResult), (Convert-ResultCode $downloadedUpdate.HResult))
        $code = Get-OperationCode $codes $systemInfo
        if ($code) {
            exit $code
        }
        if ($download.ResultCode -ne 2 -or $downloadedUpdate.ResultCode -ne 2 -or
            @($codes -match '^[89A-F]').Count -or $update.IsDownloaded -ne $true) {
            exit 16
        }
    }

    $stage = 15
    $searcher.Online = $false
    $update = Find-SelectedUpdate $searcher $selectedId $selectedRevision $systemInfo
    if ($update.EulaAccepted -ne $true) {
        exit 14
    }
    if ($update.IsDownloaded -ne $true) {
        exit 16
    }
    $collection = New-Object -ComObject Microsoft.Update.UpdateColl
    [void]$collection.Add($update)
    $installer.Updates = $collection
    $installer.AllowSourcePrompts = $false
    $preflight = Get-PreflightCode $installer $systemInfo $manager
    if ($preflight) {
        exit $preflight
    }

    $stage = 17
    $installed = $installer.Install()
    $installedUpdate = $installed.GetUpdateResult(0)
    $codes = @((Convert-ResultCode $installed.HResult), (Convert-ResultCode $installedUpdate.HResult))
    $code = Get-OperationCode $codes $systemInfo
    if ($code) {
        exit $code
    }
    if ($installed.ResultCode -ne 2 -or $installedUpdate.ResultCode -ne 2 -or @($codes -match '^[89A-F]').Count) {
        exit 17
    }
    if ($installed.RebootRequired -or $installedUpdate.RebootRequired -or $systemInfo.RebootRequired -or $codes -contains '00240005') {
        exit 18
    }
    exit 0
} catch {
    $errors = @(Get-ExceptionCodes $_)
    $code = Get-OperationCode $errors $systemInfo
    if ($code) {
        exit $code
    }
    exit $stage
} finally {
    if ($null -ne $mutex) {
        try {
            if ($locked) {
                $mutex.ReleaseMutex()
            }
        } finally {
            $mutex.Dispose()
        }
    }
}
