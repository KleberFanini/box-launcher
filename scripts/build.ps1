$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$RootDir = (Resolve-Path "$PSScriptRoot\..").Path

# Fecha instâncias anteriores para evitar locks de arquivo no linker
Stop-Process -Name 'pokeafk-multi-launcher', 'PokeAFK_Iniciador' -Force -ErrorAction SilentlyContinue

# Limpa artefatos antigos do binário principal para evitar erro de permission denied no rust-lld
Remove-Item "$RootDir\src-tauri\target\release\build\pokeafk-multi-launcher*" -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item "$RootDir\src-tauri\target\release\pokeafk-multi-launcher.*" -Force -ErrorAction SilentlyContinue
(Get-Item "$RootDir\src-tauri\build.rs").LastWriteTime = Get-Date

Write-Host "Configurando ambiente de build..." -ForegroundColor Cyan
$env:RC = "D:\BuildTools\bin\rc.cmd"
$env:PATH = "D:\BuildTools\bin;$env:USERPROFILE\.cargo\bin;$env:PATH"
$env:LIB = "D:\BuildTools\xwin-cache\xwin\crt\lib\x86_64;D:\BuildTools\xwin-cache\xwin\sdk\lib\ucrt\x86_64;D:\BuildTools\xwin-cache\xwin\sdk\lib\um\x86_64;$env:LIB"
$env:RUSTFLAGS = "-C linker=rust-lld -L D:\BuildTools\xwin-cache\xwin\crt\lib\x86_64 -L D:\BuildTools\xwin-cache\xwin\sdk\lib\ucrt\x86_64 -L D:\BuildTools\xwin-cache\xwin\sdk\lib\um\x86_64"

Write-Host "Compilando PokeAFK Launcher (Release)..." -ForegroundColor Yellow
& "$env:USERPROFILE\.cargo\bin\cargo.exe" build --release --manifest-path "$RootDir\src-tauri\Cargo.toml"

Write-Host "Compilando PokeAFK Iniciador com Ícone (Release)..." -ForegroundColor Yellow
Remove-Item "$RootDir\iniciador\target\release\pokeafk-iniciador.*" -Force -ErrorAction SilentlyContinue
& "$env:USERPROFILE\.cargo\bin\cargo.exe" build --release --manifest-path "$RootDir\iniciador\Cargo.toml"

Write-Host "Executando package-release.ps1..." -ForegroundColor Cyan
& "$RootDir\scripts\package-release.ps1"

$DistDir = "$RootDir\dist"
$LauncherExe = "$RootDir\src-tauri\target\release\pokeafk-multi-launcher.exe"
$LoaderDll = if (Test-Path "$DistDir\WebView2Loader.dll") { "$DistDir\WebView2Loader.dll" } else { "$RootDir\src-tauri\target\release\build\WebView2Loader.dll" }

# Copia também diretamente os binários finais para o diretório local do usuário caso ele use o Iniciador localmente
try {
    $LocalBin = "$env:LOCALAPPDATA\PokeAFKLauncher\bin"
    if (Test-Path $LocalBin -ErrorAction SilentlyContinue) {
        Write-Host "Sincronizando binários locais em $LocalBin..." -ForegroundColor Cyan
        Copy-Item $LauncherExe "$LocalBin\pokeafk-multi-launcher.exe" -Force -ErrorAction SilentlyContinue
        if (Test-Path $LoaderDll) {
            Copy-Item $LoaderDll "$LocalBin\WebView2Loader.dll" -Force -ErrorAction SilentlyContinue
        }
    }
} catch {}

# Garante que dist contenha também o executável direto pokeafk-multi-launcher.exe e WebView2Loader.dll
Copy-Item $LauncherExe "$DistDir\pokeafk-multi-launcher.exe" -Force
if ((Test-Path $LoaderDll) -and ((Resolve-Path $LoaderDll).Path -ne (Resolve-Path "$DistDir\WebView2Loader.dll" -ErrorAction SilentlyContinue).Path)) {
    Copy-Item $LoaderDll "$DistDir\WebView2Loader.dll" -Force
}

Write-Host "Build e empacotamento concluídos com sucesso!" -ForegroundColor Green
