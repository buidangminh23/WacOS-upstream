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

$backup = Join-Path $instalacao ("bin.bak-{0:yyyyMMdd-HHmm}" -f (Get-Date))
robocopy (Join-Path $instalacao 'bin') $backup /E /NFL /NDL /NJH /NJS /NP | Out-Null
Get-ChildItem $instalacao -Directory -Filter 'bin.bak-*' | Sort-Object Name -Descending | Select-Object -Skip 2 | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue

Anota 'installing (WacOS closes and opens again)...'
$etapa = Join-Path (Split-Path $registro) 'instalar-etapa.ps1'
$instalador = Join-Path $dist 'instalar.ps1'
$shellExe = Join-Path $instalacao 'bin\WacOSShell.exe'
@"
`$ErrorActionPreference = 'Continue'
Get-Process WacOSShell, WacOSSetup -ErrorAction SilentlyContinue | Stop-Process -Force
for (`$i = 0; `$i -lt 20 -and (Get-Process WacOSShell -ErrorAction SilentlyContinue); `$i++) { Start-Sleep -Milliseconds 500 }
try { & '$instalador' -Atualizar -Silencioso } catch { Add-Content -Encoding utf8 '$registro' "installer: `$(`$_.Exception.Message)" }
if (-not (Get-Process WacOSShell -ErrorAction SilentlyContinue)) { try { Start-ScheduledTask -TaskName WacOS } catch { Start-Process '$shellExe' } }
"@ | Set-Content -Encoding utf8 $etapa
$proc = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = "powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$etapa`"" }
if ($proc.ReturnValue -ne 0) { Erro "could not start the install step (Win32_Process.Create $($proc.ReturnValue))" }
for ($i = 0; $i -lt 600 -and (Get-Process -Id $proc.ProcessId -ErrorAction SilentlyContinue); $i++) { Start-Sleep 1 }
$v = @(Get-Content $vf)
Fim "Done: WacOS $($v[0]) installed with your changes."
