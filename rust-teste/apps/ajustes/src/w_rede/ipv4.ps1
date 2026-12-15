function Read-Ipv4Configuration {
    param([string]$Store)

    $interface = Get-NetIPInterface -InterfaceIndex $index -AddressFamily IPv4 -PolicyStore $Store
    $addresses = @(Get-NetIPAddress -PolicyStore $Store | Where-Object {
        $_.InterfaceIndex -eq $index -and $_.AddressFamily -eq 'IPv4'
    })
    $defaults = @(Get-NetRoute -PolicyStore $Store | Where-Object {
        $_.InterfaceIndex -eq $index -and $_.DestinationPrefix -eq '0.0.0.0/0'
    })
    @{
        Automatic = $interface.Dhcp -eq 'Enabled'
        Connected = $interface.ConnectionState -eq 'Connected'
        Addresses = $addresses
        Defaults = $defaults
    }
}

function Set-Ipv4Configuration {
    param([hashtable]$Settings)

    Confirm-Adapter
    $netsh = Join-Path ([Environment]::SystemDirectory) 'netsh.exe'
    $arguments = @('interface', 'ipv4', 'set', 'address', "name=$index", 'store=persistent')
    if ($null -eq $Settings) {
        $arguments += 'source=dhcp'
    } else {
        $arguments += @('source=static', "address=$($Settings.Address)/$($Settings.Prefix)", "gateway=$($Settings.Gateway)")
        if ($Settings.Gateway -ne 'none') {
            $arguments += "gwmetric=$($Settings.Metric)"
        }
    }
    & $netsh @arguments | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw 'IPv4 update failed'
    }
}

function Test-Ipv4Configuration {
    param([hashtable]$Settings)

    $readback = Read-Ipv4Configuration 'PersistentStore'
    $activeMode = (Get-NetIPInterface -InterfaceIndex $index -AddressFamily IPv4 -PolicyStore ActiveStore).Dhcp
    if ($null -eq $Settings) {
        return $activeMode -eq 'Enabled' -and !$readback.Addresses.Count -and !$readback.Defaults.Count
    }
    $gateway = if ($readback.Defaults.Count -eq 1) { $readback.Defaults[0].NextHop } else { 'none' }
    return ($activeMode -eq 'Disabled' -and $readback.Addresses.Count -eq 1 -and $readback.Defaults.Count -le 1 -and
        $readback.Addresses[0].IPAddress -eq $Settings.Address -and
        $readback.Addresses[0].PrefixLength -eq $Settings.Prefix -and $gateway -eq $Settings.Gateway -and
        ($gateway -eq 'none' -or $readback.Defaults[0].RouteMetric -eq $Settings.Metric))
}

$saved = Read-Ipv4Configuration 'PersistentStore'
$live = Read-Ipv4Configuration 'ActiveStore'
$liveManual = @($live.Addresses | Where-Object { $_.PrefixOrigin -eq 'Manual' })
if ($saved.Addresses.Count -gt 1 -or $saved.Defaults.Count -gt 1 -or $live.Defaults.Count -gt 1 -or $liveManual.Count -gt 1) {
    exit 11
}
$before = $null
if ($live.Automatic) {
    if ($saved.Addresses.Count -or $saved.Defaults.Count -or $liveManual.Count -or
        ($live.Defaults.Count -and $live.Defaults[0].ValidLifetime.TotalDays -ge 49000)) {
        exit 11
    }
} else {
    if ($saved.Addresses.Count -ne 1) {
        exit 11
    }
    $savedAddress = $saved.Addresses[0]
    $savedGateway = $saved.Defaults | Select-Object -First 1
    if ($savedAddress.SkipAsSource -or $savedAddress.Type -ne 'Unicast' -or $savedAddress.ValidLifetime.TotalDays -lt 49000 -or
        $savedAddress.PreferredLifetime.TotalDays -lt 49000 -or $savedGateway.NextHop -eq '0.0.0.0') {
        exit 11
    }
    if (($live.Addresses.Count -and ($live.Addresses.Count -ne 1 -or $live.Addresses[0].IPAddress -ne $savedAddress.IPAddress -or
        $live.Addresses[0].PrefixLength -ne $savedAddress.PrefixLength -or $live.Addresses[0].SkipAsSource)) -or
        ($live.Defaults.Count -and ($live.Defaults[0].NextHop -ne $savedGateway.NextHop -or
        $live.Defaults[0].RouteMetric -ne $savedGateway.RouteMetric))) {
        exit 11
    }
    $before = @{
        Address = $savedAddress.IPAddress
        Prefix = $savedAddress.PrefixLength
        Gateway = if ($savedGateway) { $savedGateway.NextHop } else { 'none' }
        Metric = if ($savedGateway) { $savedGateway.RouteMetric } else { 1 }
    }
}

if ($wanted) {
    $wanted.Metric = if ($before) { $before.Metric } else { 1 }
}
if (Test-Ipv4Configuration $wanted) {
    exit 0
}
try {
    Set-Ipv4Configuration $wanted
    if (!(Test-Ipv4Configuration $wanted)) {
        throw 'IPv4 configuration did not match'
    }
    if ($wanted) {
        for ($attempt = 0; $attempt -lt 10; $attempt++) {
            $live = Read-Ipv4Configuration 'ActiveStore'
            $address = $live.Addresses | Where-Object IPAddress -eq $wanted.Address | Select-Object -First 1
            if ($address.AddressState -eq 'Duplicate') {
                throw 'IPv4 address is already in use'
            }
            if (!$live.Connected -or ($address -and $address.AddressState -ne 'Tentative')) {
                break
            }
            Start-Sleep -Milliseconds 200
        }
        if ($live.Connected -and (!$address -or $address.AddressState -eq 'Tentative')) {
            throw 'Active IPv4 address could not be confirmed'
        }
    }
} catch {
    try {
        if (!(Test-Ipv4Configuration $before)) {
            Set-Ipv4Configuration $before
        }
        if (Test-Ipv4Configuration $before) {
            exit 12
        }
    } catch {
        exit 13
    }
    exit 13
}
