$ErrorActionPreference = 'Stop'
$source = Join-Path $PSScriptRoot '..\instalador\instalar.ps1'
$ast = [Management.Automation.Language.Parser]::ParseFile((Resolve-Path $source).Path, [ref]$null, [ref]$null)
$function = $ast.Find({ param($node) $node -is [Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq 'Copy-InstallTree' }, $true)
Invoke-Expression $function.Extent.Text
$work = Join-Path ([IO.Path]::GetTempPath()) ("wacos-install-test-" + [guid]::NewGuid().ToString('N'))
$failures = 0
function Assert($name, $condition) { if ($condition) { Write-Host "ok   $name" } else { Write-Host "FAIL $name"; $script:failures++ } }
$process = $null; $stream = $null
try {
    $from = Join-Path $work 'from'; $to = Join-Path $work 'to'; $aside = Join-Path $work 'aside'
    New-Item -ItemType Directory -Force "$from\sub", $to | Out-Null
    Copy-Item "$env:SystemRoot\System32\ping.exe" "$to\App.exe"
    Copy-Item "$env:SystemRoot\System32\where.exe" "$from\App.exe"
    Set-Content "$from\sub\data.txt" 'new'; Set-Content "$from\versao.txt" 'v2'; Set-Content "$to\versao.txt" 'v1'; Set-Content "$from\noise.log" 'x'
    $process = Start-Process "$to\App.exe" -ArgumentList '-n 60 127.0.0.1' -WindowStyle Hidden -PassThru
    Start-Sleep 1
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $result = @(Copy-InstallTree $from $to $aside | ForEach-Object { "bin\$_" })
    Assert 'a running program does not block the copy' ($clock.Elapsed.TotalSeconds -lt 10 -and $result.Count -eq 0)
    Assert 'the running program keeps running' (-not $process.HasExited)
    Assert 'the new program is in place' ((Get-FileHash "$to\App.exe").Hash -eq (Get-FileHash "$from\App.exe").Hash)
    Assert 'the old program was moved aside with its name' (@(Get-ChildItem $aside -Recurse -Filter App.exe).Count -eq 1)
    Assert 'nested files are copied and logs are skipped' ((Test-Path "$to\sub\data.txt") -and -not (Test-Path "$to\noise.log"))
    Assert 'the version is updated after a full copy' ((Get-Content "$to\versao.txt") -eq 'v2')
    Set-Content "$from\sub\data.txt" 'newer'; Set-Content "$from\versao.txt" 'v3'
    $stream = [IO.File]::Open("$to\sub\data.txt", 'Open', 'Read', 'Read')
    $result = @(Copy-InstallTree $from $to $aside | ForEach-Object { "bin\$_" })
    Assert 'a file that cannot be replaced is reported' ($result.Count -eq 1 -and $result[0] -eq 'bin\sub\data.txt')
    Assert 'the version stays old after a partial copy' ((Get-Content "$to\versao.txt") -eq 'v2')
} finally {
    if ($stream) { $stream.Dispose() }
    if ($process -and -not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
    [IO.Directory]::Delete($work, $true)
}
if ($failures) { exit 1 }
