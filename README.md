# 🎮 PokeBox 4 (PokeAFK Multi-Launcher) - Windows & macOS

Multi-launcher desktop ultra-leve para o jogo web **[PokeAFK](https://pokeafk.io)**, desenvolvido com **Tauri v2** e os motores nativos de cada sistema operacional (**WebView2 no Windows** e **WKWebView no macOS**). Permite jogar com **4 contas simultâneas** em uma única tela, com isolamento total de logins e baixíssimo consumo de memória RAM.

---

## 📥 Como Baixar o Jogo (Downloads)

Você pode baixar a versão mais recente diretamente na aba **[Releases](../../releases/latest)**:

### 🪟 Para Windows:
| Opção | Arquivo | Tamanho | Descrição |
| :--- | :--- | :--- | :--- |
| ⭐ **Recomendado** | **[`PokeAFK_Iniciador.exe`](../../releases/latest/download/PokeAFK_Iniciador.exe)** | **~590 KB** | Iniciador leve com download automático do jogo e criação de atalho na Área de Trabalho. |
| 📦 **Portátil (Offline)** | **[`PokeAFK_Portatil.zip`](../../releases/latest/download/PokeAFK_Portatil.zip)** | **~3.0 MB** | Pacote completo para descompactar e jogar sem precisar de internet para instalar. |

### 🍎 Para macOS:
| Opção | Arquivo | Arquitetura | Descrição |
| :--- | :--- | :--- | :--- |
| 🍏 **DMG Universal** | **[`PokeBox_4_universal.dmg`](../../releases/latest)** | **Apple Silicon (M1/M2/M3/M4) + Intel** | Instalador no formato padrão `.dmg` com suporte nativo universal para Mac. |

> [!TIP]
> No Windows, basta dar duplo clique no **`PokeAFK_Iniciador.exe`**. Ele baixa os componentes necessários em menos de 3 segundos e abre o jogo automaticamente!
> No macOS, abra o arquivo **`.dmg`** e arraste o PokeBox 4 para a sua pasta **Aplicativos**.

---

## ⚡ Recursos Principais

- **Multiplataforma Nativo:** Desenvolvido em Tauri v2 utilizando **WebView2 (Windows)** e **WKWebView (macOS)** para consumo mínimo de memória.
- **4 Contas + Multi-Instâncias Isoladas:** Jogue com 4 contas na janela principal (`C1`–`C4`) ou abra qualquer conta (ou contas extras `5+`) em janelas independentes com barra de título customizada (`Always on Top`, mute e reload próprios).
- **Gestão Inteligente de Memória:** Descarregue contas individuais da RAM com 1 clique e monitore o consumo de **CPU (%) e RAM (MB/GB)** exclusivo do aplicativo em tempo real no rodapé da barra lateral.
- **Barra Lateral Retrátil:** Recolha/expanda a barra lateral (`Ctrl+B` / `Cmd+B`) para ganhar mais área útil de jogo.
- **Multi-Twitch com Auto-Baú e Aba Mutada:** Abra lives da Twitch diretamente do jogo ou pela aba Multi-Twitch (`Ctrl+T` / `Cmd+T`), com até 16 streams simultâneas, qualidade **Eco 160p**, chat individual (`💬 Chat`), coleta automática de baús (**Auto-Baú**), login Twitch integrado e **Aba Mutada** nativa (silencia o som no navegador mantendo o player desmutado para contar pontos).
- **Voto TopIdle Isolado por Conta:** Links de votação do TopIdle abrem em janela própria com perfil isolado para cada conta (`topidle_profiles/conta_X`), permitindo login Google/Discord independente por conta e sincronização de status de voto na barra.
- **Farm Idle Anti-Throttling:** Contas em segundo plano permanecem ativas sem congelamento de timers JS.
- **Mute Global e Individual:** Controle o áudio de todas as contas ou de cada instância separadamente via `ICoreWebView2_8::SetIsMuted` nativo no Windows.

---

## ⌨️ Atalhos de Teclado

> Os atalhos ficam ativos **somente enquanto a janela principal do PokeBox 4 está em foco**, evitando interferir em outros jogos ou programas.

| Atalho (Windows) | Atalho (macOS) | Ação |
| :--- | :--- | :--- |
| `Ctrl + 1` .. `4` | `Cmd + 1` .. `4` | Alterna para a **Conta 1..4** |
| `Ctrl + G` | `Cmd + G` | Alterna entre o **Modo Individual** e o **Modo Grid 2x2** |
| `Ctrl + R` | `Cmd + R` | Recarrega a conta/aba ativa |
| `Ctrl + B` | `Cmd + B` | Recolhe ou expande a barra lateral |
| `Ctrl + T` | `Cmd + T` | Abre ou fecha a aba **Multi-Twitch** |

---

## 🗂️ Estrutura do Projeto

- `src-tauri/` — Backend Rust (Tauri v2): gerenciamento de WebViews multi-conta, janelas isoladas, Multi-Twitch, TopIdle, atalhos por foco e monitor de recursos.
- `iniciador/` — Executável Win32 leve (`PokeAFK_Iniciador.exe`): download seguro via HTTPS, extração protegida do pacote e criação de atalho.
- `ui/` — Frontend da interface (`index.html`, `app.js`, `style.css`, `instance.html`, `twitch.html`).
- `scripts/` — Scripts de build (`build.ps1`) e empacotamento (`package-release.ps1`).
- `.github/workflows/` — Pipeline de testes e release multiplataforma (`release.yml`).

---

## 🧪 Testes e Build a partir do Código Fonte

### Pré-requisitos:
- [Node.js](https://nodejs.org) (v18+)
- [Rust Toolchain](https://rustup.rs)
- **Windows:** Windows 10/11 com Microsoft Edge WebView2 Runtime instalado.
- **macOS:** macOS 11+ com Xcode Command Line Tools (`xcode-select --install`).

### Executar Testes Automatizados:

```bash
cargo test --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path iniciador/Cargo.toml
```

### Passos de Build:

```bash
# 1. Instalar dependências da CLI do Tauri
npm install

# 2. Executar em modo desenvolvimento
npm run tauri dev

# 3. Compilar e empacotar no Windows (executa testes + release + dist/)
powershell -ExecutionPolicy Bypass -File scripts/build.ps1

# 4. Compilar no macOS (Binário Universal M1/M2/M3/M4 + Intel):
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm run tauri build -- --target universal-apple-darwin
```
