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
- **4 Contas Simultâneas:** Jogue com 4 contas ao mesmo tempo na mesma janela.
- **Isolamento Total de Sessão:** Cada conta possui cookies, `localStorage`, `IndexedDB` e login 100% independentes (diretórios separados no Windows e `WKWebsiteDataStore` dedicado no macOS). Você nunca precisará deslogar para trocar de conta.
- **Farm Idle Anti-Throttling:** O jogo não é pausado nem sofre redução de FPS ou congelamento de timers JS quando em segundo plano ou em abas inativas.
- **Abertura Inteligente de Links e Popups:** Votações (ex: TopIdle), links de terceiros e documentação abrem automaticamente no navegador padrão do sistema operacional, sem fechar nem recarregar o jogo.
- **Modo Grid 2x2:** Visualize as 4 contas divididas na tela ao mesmo tempo.
- **Mute Global:** Botão de volume na barra lateral para mutar/desmutar todas as instâncias com 1 clique.
- **Design Adaptado ao Sistema Operacional:** No macOS, os botões nativos da janela (fechar, minimizar e maximizar) integram-se perfeitamente à barra lateral sem sobreposição.

---

## ⌨️ Atalhos de Teclado

| Atalho (Windows) | Atalho (macOS) | Ação |
| :--- | :--- | :--- |
| `Ctrl + 1` | `Cmd + 1` (⌘1) | Alterna para a **Conta 1** |
| `Ctrl + 2` | `Cmd + 2` (⌘2) | Alterna para a **Conta 2** |
| `Ctrl + 3` | `Cmd + 3` (⌘3) | Alterna para a **Conta 3** |
| `Ctrl + 4` | `Cmd + 4` (⌘4) | Alterna para a **Conta 4** |
| `Ctrl + G` | `Cmd + G` (⌘G) | Alterna entre o **Modo Individual** e o **Modo Grid 2x2** |
| `Ctrl + R` | `Cmd + R` (⌘R) | Recarrega a conta ativa |

---

## 🛠️ Como Compilar a Partir do Código Fonte

### Pré-requisitos:
- [Node.js](https://nodejs.org) (v18+)
- [Rust Toolchain](https://rustup.rs)
- **Windows:** Windows 10/11 com Microsoft Edge WebView2 Runtime instalado.
- **macOS:** macOS 11+ com Xcode Command Line Tools (`xcode-select --install`).

### Passos de Build:

```bash
# 1. Instalar dependências da CLI do Tauri
npm install

# 2. Executar em modo desenvolvimento
npm run tauri dev

# 3. Compilar pacote de produção:
# No Windows:
npm run tauri build

# No macOS (Binário Universal M1/M2/M3/M4 + Intel):
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm run tauri build -- --target universal-apple-darwin
```
