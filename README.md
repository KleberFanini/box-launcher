# 🎮 PokeAFK Multi-Launcher (Ultra-Leve para Windows)

Multi-launcher desktop ultra-leve para o jogo web **[PokeAFK](https://pokeafk.io)**, desenvolvido com **Tauri v2** e o **Microsoft Edge WebView2 nativo do Windows**. Permite jogar com **4 contas simultâneas** em uma única tela, com isolamento total de logins e baixo consumo de memória (~14 MB de RAM).

---

## 📥 Como Baixar o Jogo (Downloads)

Você pode baixar a versão mais recente diretamente na aba **[Releases](../../releases/latest)**:

| Opção | Arquivo | Tamanho | Descrição |
| :--- | :--- | :--- | :--- |
| ⭐ **Recomendado** | **[`PokeAFK_Iniciador.exe`](../../releases/latest/download/PokeAFK_Iniciador.exe)** | **~584 KB** | Iniciador leve com download automático do jogo e criação de atalho na Área de Trabalho. |
| 📦 **Portátil (Offline)** | **[`PokeAFK_Portatil.zip`](../../releases/latest/download/PokeAFK_Portatil.zip)** | **~2.9 MB** | Pacote completo para descompactar e jogar sem precisar de internet para instalar. |

> [!TIP]
> Basta dar duplo clique no **`PokeAFK_Iniciador.exe`**. Ele baixa os componentes necessários em menos de 3 segundos e abre o jogo automaticamente!

---

## ⚡ Recursos Principais

- **4 Contas Simultâneas:** Jogue com 4 contas ao mesmo tempo na mesma janela.
- **Isolamento Total de Sessão:** Cada conta possui cookies, `localStorage` e login 100% independentes. Você nunca precisará deslogar para trocar de conta.
- **Farm Idle Anti-Throttling:** O jogo não é pausado nem sofre redução de FPS quando em segundo plano ou ocluso por outras janelas.
- **Modo Grid 2x2 (Ctrl+G):** Visualize as 4 contas divididas na tela ao mesmo tempo.
- **Ultra-Leve:** Não utiliza Chromium embutido nem Electron. O launcher consome apenas ~14 MB de memória.
- **Mute Global:** Botão de volume na barra lateral para mutar/desmutar todas as instâncias com 1 clique.

---

## ⌨️ Atalhos de Teclado

| Atalho | Ação |
| :--- | :--- |
| `Ctrl + 1` | Alterna para a **Conta 1** |
| `Ctrl + 2` | Alterna para a **Conta 2** |
| `Ctrl + 3` | Alterna para a **Conta 3** |
| `Ctrl + 4` | Alterna para a **Conta 4** |
| `Ctrl + G` | Alterna entre o **Modo Individual** e o **Modo Grid 2x2** |
| `Ctrl + R` | Recarrega a conta ativa |

---

## 🛠️ Como Compilar a Partir do Código Fonte

### Pré-requisitos:
- [Node.js](https://nodejs.org) (v18+)
- [Rust Toolchain](https://rustup.rs) (MSVC)
- Windows 10 ou 11 com WebView2 Runtime

### Passos:
```powershell
# 1. Instalar dependências da CLI
npm install

# 2. Gerar os pacotes finais (Iniciador + Launcher)
powershell -ExecutionPolicy Bypass -File "scripts/package-release.ps1"
```

Os arquivos prontos serão gerados na pasta `dist/`.
