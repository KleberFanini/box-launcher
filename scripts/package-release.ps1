param(
    [string]$DownloadUrl = ""
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$RootDir = (Resolve-Path "$PSScriptRoot\..").Path
$DistDir = "$RootDir\dist"
$ReleaseIniciadorDir = "$RootDir\iniciador\target\release"

Write-Host "=========================================" -ForegroundColor Cyan
Write-Host "  Empacotador PokeAFK Multi-Launcher     " -ForegroundColor Cyan
Write-Host "=========================================" -ForegroundColor Cyan

# 1. Garante diretório de distribuição
if (-not (Test-Path $DistDir)) {
    New-Item -ItemType Directory -Path $DistDir -Force | Out-Null
}

# 2. Verifica executável do Iniciador
$IniciadorCandidates = @(
    "$ReleaseIniciadorDir\pokeafk-iniciador.exe",
    "$RootDir\iniciador\target\x86_64-pc-windows-msvc\release\pokeafk-iniciador.exe",
    "$DistDir\PokeAFK_Iniciador.exe"
)
$IniciadorSource = ""
foreach ($cand in $IniciadorCandidates) {
    if (Test-Path $cand) {
        $IniciadorSource = $cand
        break
    }
}

if (-not $IniciadorSource) {
    $found = Get-ChildItem -Path "$RootDir\iniciador\target" -Recurse -Filter "pokeafk-iniciador.exe" -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -notmatch "incremental" } | Select-Object -First 1
    if ($found) {
        $IniciadorSource = $found.FullName
    }
}

if (-not $IniciadorSource) {
    Write-Host "Compilando iniciador em modo release..." -ForegroundColor Yellow
    & "$env:USERPROFILE\.cargo\bin\cargo.exe" build --release --manifest-path "$RootDir\iniciador\Cargo.toml"
    $IniciadorSource = "$ReleaseIniciadorDir\pokeafk-iniciador.exe"
}

# 3. Localiza os binários do Launcher
$LauncherCandidates = @(
    "$RootDir\src-tauri\target\x86_64-pc-windows-msvc\release\pokeafk-multi-launcher.exe",
    "$RootDir\src-tauri\target\release\pokeafk-multi-launcher.exe",
    "$DistDir\pokeafk-multi-launcher.exe"
)
$LauncherExe = ""
foreach ($cand in $LauncherCandidates) {
    if (Test-Path $cand) {
        $LauncherExe = $cand
        break
    }
}

if (-not $LauncherExe) {
    $found = Get-ChildItem -Path "$RootDir\src-tauri\target" -Recurse -Filter "pokeafk-multi-launcher.exe" -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -notmatch "incremental" } | Select-Object -First 1
    if ($found) {
        $LauncherExe = $found.FullName
    }
}

if (-not $LauncherExe) {
    Write-Error "pokeafk-multi-launcher.exe não encontrado em src-tauri\target!"
}

# Localiza WebView2Loader.dll
$LoaderCandidates = @(
    (Join-Path (Split-Path $LauncherExe -Parent) "WebView2Loader.dll"),
    "$RootDir\src-tauri\target\x86_64-pc-windows-msvc\release\WebView2Loader.dll",
    "$RootDir\src-tauri\target\release\WebView2Loader.dll",
    "$DistDir\WebView2Loader.dll"
)
$LoaderDll = ""
foreach ($cand in $LoaderCandidates) {
    if (Test-Path $cand) {
        $LoaderDll = $cand
        break
    }
}

if (-not $LoaderDll) {
    $found = Get-ChildItem -Path "$RootDir\src-tauri\target" -Recurse -Filter "WebView2Loader.dll" -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $found) {
        $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
        $found = Get-ChildItem -Path "$cargoHome" -Recurse -Filter "WebView2Loader.dll" -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match "x64" } | Select-Object -First 1
    }
    if ($found) {
        $LoaderDll = $found.FullName
    }
}

if (-not $LoaderDll) {
    Write-Error "WebView2Loader.dll não encontrada!"
}

# 4. Copia os binários para a pasta dist
$IniciadorDest = "$DistDir\PokeAFK_Iniciador.exe"
if ((Resolve-Path $IniciadorSource).Path -ne (Resolve-Path $IniciadorDest -ErrorAction SilentlyContinue).Path) {
    cmd /c copy /y "$IniciadorSource" "$IniciadorDest" | Out-Null
}
if ((Resolve-Path $LauncherExe).Path -ne (Resolve-Path "$DistDir\pokeafk-multi-launcher.exe" -ErrorAction SilentlyContinue).Path) {
    cmd /c copy /y "$LauncherExe" "$DistDir\pokeafk-multi-launcher.exe" | Out-Null
}
if ((Resolve-Path $LoaderDll).Path -ne (Resolve-Path "$DistDir\WebView2Loader.dll" -ErrorAction SilentlyContinue).Path) {
    cmd /c copy /y "$LoaderDll" "$DistDir\WebView2Loader.dll" | Out-Null
}
Write-Host "[OK] Iniciador gerado: $IniciadorDest ($([math]::Round((Get-Item -LiteralPath $IniciadorDest).Length / 1KB, 1)) KB)" -ForegroundColor Green

# 5. Gera o launcher-files.zip (para hospedar no GitHub Releases / Servidor)
$ZipBundle = "$DistDir\launcher-files.zip"
Write-Host "Criando pacote remoto para download: $ZipBundle..." -ForegroundColor Yellow
Compress-Archive -Path $LauncherExe, $LoaderDll -DestinationPath $ZipBundle -Force
Write-Host "[OK] Pacote remoto gerado: $ZipBundle ($([math]::Round((Get-Item $ZipBundle).Length / 1MB, 2)) MB)" -ForegroundColor Green

# 6. Gera o iniciador_config.json de exemplo
$ConfigUrl = if ($DownloadUrl) { $DownloadUrl } else { "https://github.com/KleberFanini/pokeafk-multi-launcher/releases/latest/download/launcher-files.zip" }
$ConfigContent = @{
    download_url = $ConfigUrl
} | ConvertTo-Json -Depth 2
Set-Content -Path "$DistDir\iniciador_config.json" -Value $ConfigContent -Encoding UTF8
Write-Host "[OK] Configuração de exemplo gerada: $DistDir\iniciador_config.json" -ForegroundColor Green

# 7. Gera o pacote portátil completo (caso queira distribuir sem precisar de internet)
$PortatilDir = "$DistDir\PokeAFK_Portatil"
New-Item -ItemType Directory -Path $PortatilDir -Force | Out-Null
cmd /c copy /y "$IniciadorDest" "$PortatilDir\PokeAFK_Iniciador.exe" | Out-Null
cmd /c copy /y "$LauncherExe" "$PortatilDir\pokeafk-multi-launcher.exe" | Out-Null
cmd /c copy /y "$LoaderDll" "$PortatilDir\WebView2Loader.dll" | Out-Null

$ReadmeText = @"
PokeAFK Multi-Launcher - Guia Rápido
====================================

Como rodar:
- Basta dar duplo clique no arquivo 'PokeAFK_Iniciador.exe' ou 'pokeafk-multi-launcher.exe'.
- Não requer instalação adicional.

Recursos:
- 4 Contas Simultâneas e Isoladas (cada conta salva seu próprio login).
- Atalhos de teclado:
  Ctrl+1 a Ctrl+4 : Alterna para Conta 1 a 4
  Ctrl+G          : Alterna Modo Grid 2x2 (todas as 4 contas na mesma tela)
  Ctrl+R          : Recarrega a conta ativa
- Farm Idle Anti-Throttling contínuo ativo.
- URL do Jogo: https://pokeafk.io
"@
Set-Content -Path "$PortatilDir\LEIA-ME.txt" -Value $ReadmeText -Encoding UTF8

$PortatilZip = "$DistDir\PokeAFK_Portatil.zip"
Write-Host "Criando pacote portátil offline: $PortatilZip..." -ForegroundColor Yellow
Compress-Archive -Path "$PortatilDir\*" -DestinationPath $PortatilZip -Force
Remove-Item -Recurse -Force $PortatilDir
Write-Host "[OK] Pacote portátil gerado: $PortatilZip ($([math]::Round((Get-Item $PortatilZip).Length / 1MB, 2)) MB)" -ForegroundColor Green

Write-Host "=========================================" -ForegroundColor Cyan
Write-Host "  Empacotamento concluído com sucesso!   " -ForegroundColor Green
Write-Host "=========================================" -ForegroundColor Cyan
Write-Host "Arquivos gerados em: $DistDir" -ForegroundColor White
Write-Host "1. PokeAFK_Iniciador.exe  -> Envie para os jogadores (apenas 616 KB!)" -ForegroundColor White
Write-Host "2. launcher-files.zip     -> Suba no GitHub Releases ou servidor web (2.78 MB)" -ForegroundColor White
Write-Host "3. PokeAFK_Portatil.zip   -> Pacote completo offline caso não use servidor (2.78 MB)" -ForegroundColor White
