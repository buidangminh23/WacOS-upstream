param([switch]$Verificar, [string]$Saida = '', [string]$Bin = '')
$ErrorActionPreference = 'Stop'
$ramo = 'minhspark/main'
if (-not $Bin) { $Bin = Join-Path $env:LOCALAPPDATA 'Programs\WacOS\bin' }
$instalacao = Split-Path $Bin -Parent
$construcao = Join-Path $env:LOCALAPPDATA 'WacOS-build\src'
$registro = Join-Path $env:LOCALAPPDATA 'WacOS-build\atualizar-pessoal.log'
$out = New-Object System.Collections.Generic.List[string]

function Grava { if ($Saida) { Set-Content -Encoding utf8 $Saida $out } }
function Anota($linha) {
    New-Item -ItemType Directory -Force (Split-Path $registro) | Out-Null
    Add-Content -Encoding utf8 $registro ('{0:yyyy-MM-dd HH:mm:ss} {1}' -f (Get-Date), $linha)
    if (-not $Verificar) { Write-Host $linha }
}
function Fim($msg, $espera = 4) { if ($Verificar) { Grava; exit 0 }; Anota $msg; Start-Sleep $espera; exit 0 }
function Erro($msg) { $out.Add("erro=$msg"); if ($Verificar) { Grava; exit 1 }; Anota "ERRO: $msg"; Start-Sleep 15; exit 1 }
function GitOk { $a = $args; $r = & { $ErrorActionPreference = 'Continue'; git @a 2>&1 }; if ($LASTEXITCODE -ne 0) { throw "git $($a -join ' '): $($r -join ' ')" }; $r | ForEach-Object { "$_" } }

function Repositorio {
    $cfg = Join-Path $env:APPDATA 'Shell\repo-pessoal.txt'
    $repo = if (Test-Path $cfg) { (Get-Content $cfg -TotalCount 1).Trim().TrimStart([char]0xFEFF) } else { '' }
    if (-not $repo -or -not (Test-Path (Join-Path $repo '.git'))) { Erro "personal build without a repository: write its folder in $cfg" }
    $repo
}

$atual = ''; $sha = ''
$vf = Join-Path $Bin 'versao.txt'
if (Test-Path $vf) { $v = @(Get-Content $vf); if ($v.Count -ge 1) { $atual = $v[0].Trim().TrimStart([char]0xFEFF) }; if ($v.Count -ge 2) { $sha = $v[1].Trim() } }
$out.Add("atual=$atual")
if (-not $Verificar) { try { $host.UI.RawUI.WindowTitle = 'WacOS - Update (personal build)' } catch { }; Write-Host "Installed WacOS: $atual (personal build from $ramo)" }

$repo = Repositorio
try {
    GitOk -C $repo fetch --quiet upstream | Out-Null
    GitOk -C $repo fetch --quiet origin | Out-Null
} catch { Erro "could not reach GitHub ($($_.Exception.Message))" }

$daUpstream = @(GitOk -C $repo log --format=%s "origin/$ramo..upstream/main")
$doRamo = @()
if ($sha) { try { $doRamo = @(GitOk -C $repo log --format=%s "$sha..origin/$ramo"); if ($doRamo.Count -and -not @(GitOk -C $repo diff --name-only $sha "origin/$ramo").Count) { $doRamo = @() } } catch { $doRamo = @('(installed commit not found on the branch)') } }
$tag = ''
try { $tag = (GitOk -C $repo describe --tags --abbrev=0 upstream/main | Select-Object -First 1).Trim() } catch { }
if (-not $daUpstream.Count -and -not $doRamo.Count) { $out.Add("novo=$atual"); Fim 'WacOS is up to date (personal build).' }

$up = (GitOk -C $repo rev-parse --short upstream/main | Select-Object -First 1).Trim()
$orig = (GitOk -C $repo rev-parse --short "origin/$ramo" | Select-Object -First 1).Trim()
$novo = if ($daUpstream.Count) { "$(if ($tag) { $tag } else { 'upstream' }) $up + personal" } else { "$ramo $orig" }
$out.Add("novo=$novo")
foreach ($m in (@($daUpstream) + @($doRamo) | Select-Object -First 40)) { $out.Add("commit=$m") }
if ($Verificar) { Fim '' }

$trava = New-Object Threading.Mutex($false, 'Local\WacOSAtualizarPessoal')
if (-not $trava.WaitOne(0)) { Fim 'Another WacOS update is already running.' }
Anota "updating $atual -> $novo ($($daUpstream.Count) new upstream commits, $($doRamo.Count) on $ramo)"
try {
    if (-not (Test-Path (Join-Path $construcao '.git'))) {
        New-Item -ItemType Directory -Force (Split-Path $construcao) | Out-Null
        GitOk -C $repo worktree add --detach $construcao "origin/$ramo" | Out-Null
    } else {
        GitOk -C $construcao merge --abort 2>$null | Out-Null
    }
} catch { }
try {
    GitOk -C $construcao reset --hard --quiet "origin/$ramo" | Out-Null
    GitOk -C $construcao clean -fdq -e rust-teste/target-unica -e rust-teste/target | Out-Null
} catch { Erro "could not prepare $construcao ($($_.Exception.Message))" }

if ($daUpstream.Count) {
    Anota 'merging the new public release into your branch...'
    $m = & { $ErrorActionPreference = 'Continue'; git -C $construcao -c user.name='WacOS updater' -c user.email='wacos-updater@localhost' merge --no-edit upstream/main 2>&1 }
    if ($LASTEXITCODE -ne 0) {
        $conflitos = @(& { $ErrorActionPreference = 'Continue'; git -C $construcao diff --name-only --diff-filter=U 2>&1 })
        & { $ErrorActionPreference = 'Continue'; git -C $construcao merge --abort 2>&1 } | Out-Null
        Erro "the new release conflicts with your changes in: $($conflitos -join ', '). Nothing was installed; merge upstream/main into $ramo by hand"
    }
}

Anota 'building (several minutes)...'
$blog = Join-Path (Split-Path $registro) 'build.log'
$codigo = & { $ErrorActionPreference = 'Continue'; & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $construcao 'rust-teste\build-rust.ps1') -Unica *> $blog; $LASTEXITCODE }
$dist = Join-Path $construcao 'rust-teste\dist\WacOS-Unica'
if ($codigo -ne 0 -or -not (Test-Path (Join-Path $dist 'bin\WacOSShell.exe'))) { Erro "the build failed; see $blog. Nothing was installed" }

New-Item -ItemType Directory -Force (Join-Path $dist 'tools') | Out-Null
Get-ChildItem (Join-Path $instalacao 'tools') -File | ForEach-Object {
    $f = Join-Path $construcao "tools\$($_.Name)"
    if (Test-Path $f) { Copy-Item $f (Join-Path $dist 'tools') -Force }
}
Copy-Item (Join-Path $construcao 'tools\atualizar-pessoal.ps1') (Join-Path $dist 'tools') -Force
Copy-Item (Join-Path $construcao 'instalador\instalar.ps1') $dist -Force

if ($daUpstream.Count) {
    try { GitOk -C $construcao push --quiet origin "HEAD:$ramo" | Out-Null; Anota "pushed the merged release to $ramo" }
    catch { Anota "could not push the merge to $ramo ($($_.Exception.Message)); installing anyway" }
}

Anota 'applying and verifying the local package...'
$setup = Join-Path $dist 'WacOSSetup.exe'
if (-not (Test-Path -LiteralPath $setup -PathType Leaf)) { Erro 'the local package is missing WacOSSetup.exe' }
$versionInfo = @(Get-Content -LiteralPath (Join-Path $dist 'bin\versao.txt'))
if ($versionInfo -notcontains 'local-setup-update=1') { Erro 'the local package does not support the native updater; nothing was installed' }
$expectedVersion = $versionInfo[0]
$result = Join-Path $env:TEMP ('wacos-update-result-' + [guid]::NewGuid().ToString('N'))
$installArgs = @($setup, $dist, $result, $registro) | ForEach-Object { "'" + $_.Replace("'", "''") + "'" }
$installStep = '$setup, $directory, $result, $log = ' + ($installArgs -join ', ') + "`n" + @'
$ErrorActionPreference = 'Stop'
$code = 1
try {
    $installer = Start-Process -FilePath $setup -ArgumentList '--apply-local-update' -WorkingDirectory $directory -WindowStyle Hidden -PassThru
    $installer.WaitForExit()
    $code = $installer.ExitCode
} catch {
    Add-Content -LiteralPath $log -Encoding utf8 ("installer: " + $_.Exception.Message)
} finally {
    [IO.File]::WriteAllText("$result.tmp", [string]$code)
    [IO.File]::Move("$result.tmp", $result)
}
exit $code
'@
$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($installStep))
$powershell = Join-Path $env:WINDIR 'System32\WindowsPowerShell\v1.0\powershell.exe'
$proc = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{
    CommandLine = ('"{0}" -NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand {1}' -f $powershell, $encoded)
    CurrentDirectory = $dist
}
if ($proc.ReturnValue -ne 0) { Erro "could not start the install step (Win32_Process.Create $($proc.ReturnValue))" }
$deadline = [DateTime]::UtcNow.AddMinutes(15)
while (!(Test-Path -LiteralPath $result) -and (Get-Process -Id $proc.ProcessId -ErrorAction SilentlyContinue) -and [DateTime]::UtcNow -lt $deadline) {
    Start-Sleep -Milliseconds 500
}
if (!(Test-Path -LiteralPath $result)) { Erro 'the installer did not report a result in time; see instalacao.log for progress' }
$exitCode = Get-Content -LiteralPath $result -Raw
Remove-Item -LiteralPath $result -Force -ErrorAction SilentlyContinue
if ($exitCode -ne '0') { Erro "the installer returned $exitCode; see instalacao.log for details" }
$installedVersion = Get-Content -LiteralPath $vf -TotalCount 1
if (!$expectedVersion -or $installedVersion -ne $expectedVersion) { Erro 'the installed version did not match the verified local package' }
Fim "Done: WacOS $installedVersion installed with your changes."
