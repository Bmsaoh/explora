<div align="center">

<img src="assets/explora.svg" width="128" alt="Ícone do Explora">

# Explora

**Explorador de arquivos gráfico, leve e rápido, escrito em Rust.**

Sem GTK, sem Qt, sem Electron. Um binário só, que roda em qualquer
distro Linux e qualquer ambiente desktop — KDE Plasma, GNOME, Xfce,
Cinnamon, MATE, LXQt, COSMIC e outros — em **Wayland** e **X11**,
em **x86_64** e **ARM64**.

[![CI](https://github.com/Bmsaoh/explora/actions/workflows/ci.yml/badge.svg)](https://github.com/Bmsaoh/explora/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Bmsaoh/explora)](https://github.com/Bmsaoh/explora/releases)
[![Licença: MIT](https://img.shields.io/badge/licença-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2021-orange.svg)](https://www.rust-lang.org)

**[Página do projeto](https://bmsaoh.github.io/explora/?v=170)** ·
**[Baixar](https://github.com/Bmsaoh/explora/releases/latest)**

</div>

---

## Por que o Explora?

| | Explora | Dolphin (KDE) |
|---|---|---|
| Memória (medido no KDE) | **75 MiB** | 93 MiB |
| Tamanho do AppImage | **~4 MB** | — |
| Dependências de interface | nenhuma (OpenGL direto) | KDE Frameworks + Qt |
| Pasta com 20.000 arquivos | abre sem travar (lista virtualizada) | abre sem travar |
| Arquiteturas | x86_64 e **ARM64** | x86_64 e ARM64 |

O Explora nasceu para ser o explorador que não pesa: interface imediata
em Rust com [egui/eframe](https://github.com/emilk/egui), listagem
assíncrona que nunca congela a janela, renderização virtualizada (só
desenha o que está na tela) e zero telemetria, zero indexador rodando
em segundo plano.

## Baixar e instalar

Na página de **[Releases](https://github.com/Bmsaoh/explora/releases/latest)**
os pacotes já vêm separados por distro e arquitetura:

| Sua distro | Arquivo |
|---|---|
| Qualquer uma (portátil, sem instalar) | `Explora-x86_64.AppImage` ou `Explora-aarch64.AppImage` |
| Debian, Ubuntu, Mint, Pop!_OS | `explora_*_amd64.deb` ou `explora_*_arm64.deb` |
| Fedora, openSUSE, RHEL | `explora-*.x86_64.rpm` ou `explora-*.aarch64.rpm` |
| Arch, Manjaro, EndeavourOS | `explora-*-x86_64.pkg.tar.zst` ou `explora-*-aarch64.pkg.tar.zst` |
| Manual / outras distros | `explora-*-x86_64.tar.gz` ou `explora-*-aarch64.tar.gz` |

> **x86_64** é o PC/notebook comum (Intel/AMD). **aarch64 / ARM64** é
> Raspberry Pi 4/5, notebook ARM e placas ARM em geral.

### AppImage

```bash
chmod +x Explora-x86_64.AppImage
./Explora-x86_64.AppImage
```

### Debian / Ubuntu

```bash
sudo apt install ./explora_1.4.0_amd64.deb
```

### Fedora / openSUSE

```bash
sudo dnf install ./explora-1.4.0-1.x86_64.rpm
# openSUSE: sudo zypper install ./explora-1.4.0-1.x86_64.rpm
```

### Arch / Manjaro

```bash
sudo pacman -U explora-1.4.0-1-x86_64.pkg.tar.zst
```

### Compilar do código-fonte (qualquer distro)

```bash
git clone https://github.com/Bmsaoh/explora.git
cd explora
bash install.sh   # detecta pacman/apt/dnf/zypper, compila e instala em ~/.local
explora
```

## Funcionalidades

- **Navegação completa**: voltar/avançar/subir/atualizar, breadcrumb
  clicável, `Ctrl+L` para digitar o caminho, histórico
- **Barra lateral**: pastas do usuário pelo padrão freedesktop
  (xdg-user-dirs — funciona em qualquer idioma), dispositivos
  removíveis e favoritos persistentes
- **Lista e grade virtualizadas**: pasta com dezenas de milhares de
  arquivos rola lisa, sem desenhar o que não está na tela
- **Busca na pasta**, ordenação por nome/tamanho/data/tipo com
  ordenação natural (`arquivo-2` antes de `arquivo-10`), arquivos ocultos
- **Menu de contexto rico**: Abrir, **Abrir com...** (lista os programas
  instalados que abrem aquele tipo de arquivo), Outro programa...,
  copiar, recortar, colar, duplicar, renomear, copiar caminho,
  favoritar, terminal aqui
- **Painel duplo** (`F3`): duas pastas lado a lado, arraste arquivos entre os painéis
- **Busca em subpastas** e seção **Recentes** na barra lateral
- **Compactar/descompactar** `.zip` e `.tar.gz` pelo menu de contexto
- **Desfazer geral** (`Ctrl+Z`): lixeira, renomear e mover
- **Propriedades editáveis**: permissões clicáveis e programa padrão por tipo no painel de detalhes
- **Tema claro/escuro** persistente
- **Abas**: várias pastas abertas ao mesmo tempo (`Ctrl+T` nova, `Ctrl+W` fecha, `Ctrl+Tab` alterna); arraste arquivos para outra aba para mover
- **Miniaturas de imagens** (PNG, JPEG, GIF, WebP, BMP) na grade, na lista e no painel de detalhes, com cache em disco e teto de memória
- **Seleção múltipla**: `Ctrl+clique`, `Shift+clique`, caixa de seleção
  arrastando no fundo, `Ctrl+A` — copiar, mover, duplicar e lixeira em lote
- **Arrastar e soltar**: arraste itens para pastas e locais da barra
  lateral (segure `Ctrl` para copiar); solte arquivos de outros
  aplicativos na janela para copiar para a pasta atual
- **Operações em segundo plano** com barra de progresso e cancelamento
- **Lixeira freedesktop** com desfazer (`Ctrl+Z`)
- **Painel de detalhes**: tipo, tamanho, data, permissões Unix,
  destino de symlink e prévia de arquivo de texto
- **Atualização automática** da pasta aberta (inotify), sem polling
- **Terminal aqui** detectando o terminal do seu ambiente
  (Konsole, GNOME Terminal, Ptyxis, Xfce Terminal, kitty, alacritty...)
- **Ícone próprio** que se instala sozinho no tema do sistema,
  inclusive rodando via AppImage
- Configurações e favoritos salvos em `~/.config/explora/`

## Atalhos de teclado

| Atalho | Ação |
|---|---|
| `Ctrl+L` | Digitar caminho |
| `Ctrl+F` | Buscar na pasta |
| `Ctrl+H` | Mostrar/ocultar arquivos ocultos |
| `Ctrl+A` | Selecionar tudo |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | Copiar / recortar / colar |
| `Shift+setas` | Estender a seleção |
| `Ctrl+D` | Duplicar |
| `Ctrl+Z` | Desfazer (restaurar da lixeira) |
| `Ctrl+T` | Nova aba |
| `Ctrl+W` | Fechar aba |
| `Ctrl+Tab` | Próxima aba |
| `Ctrl+Alt+T` | Terminal aqui |
| `F3` | Painel duplo |
| `F2` | Renomear |
| `Delete` | Mover para a lixeira |
| `F5` | Atualizar |
| `Alt+←` / `Alt+→` / `Alt+↑` | Voltar / avançar / pasta acima |
| `Enter` | Abrir |
| Setas, `PageUp/Down`, `Home/End` | Mover a seleção |

## Compatibilidade

| | |
|---|---|
| **Distros** | Arch, Manjaro, EndeavourOS, Debian, Ubuntu, Mint, Pop!_OS, Fedora, openSUSE, e qualquer outra via AppImage ou código-fonte |
| **Ambientes desktop** | KDE Plasma, GNOME, Xfce, Cinnamon, MATE, LXQt, LXDE, Budgie, Pantheon, Deepin, COSMIC, tiling WMs (Hyprland, Sway, i3...) |
| **Servidor gráfico** | Wayland e X11 |
| **Arquiteturas** | x86_64 (amd64) e ARM64 (aarch64) |
| **Requisitos** | OpenGL, libxkbcommon, libX11 e/ou Wayland — o AppImage já traz quase tudo |

## Desempenho

Medido no desenvolvimento (VM Ubuntu, renderização por software):

- Listar pasta com **20.000 arquivos**: ~40 ms
- Memória numa pasta normal: **75 MiB** no KDE (monitor do sistema),
  contra 93 MiB do Dolphin na mesma máquina
- Pasta com 20.000 arquivos soma só ~9 MiB sobre a base

Você pode medir na sua máquina:

```bash
explora --bench ~/Downloads
```

## Desenvolvimento

```bash
cargo test          # bateria completa: interação simulada de mouse/teclado
cargo build --release
./scripts/package.sh  # gera AppImage + .deb + .rpm + Arch + tar.gz em dist/
```

A bateria de testes simula cliques e teclas de verdade na interface
(selecionar, abrir, copiar, renomear, lixeira, busca, ordenação,
favoritos, terminal, Abrir com...) — nenhuma versão é entregue sem
passar por ela.

As releases são geradas pelo GitHub Actions em runners x86_64 e ARM64
nativos: basta criar uma tag `v*`.

## Licença

[MIT](LICENSE) © Bmsao
