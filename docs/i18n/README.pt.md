<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeQuit/refs/heads/main/assets/icon.png" alt="Logo do NativeQuit" width="100">
</p>

<h1 align="center">NativeQuit</h1>

<p align="center">
  Plugin independente para <a href="https://github.com/letilav0/VISE">VISE</a> que adiciona um botão <strong>Sair do jogo</strong> ao menu de pausa com Salvar e sair, 20 fundos de saída com prévia ao vivo, ícones de controle adaptativos e 13 idiomas. Todas as opções são atualizadas em tempo real direto do menu de pausa.
</p>

---

<div align="center">

[![GitHub Downloads (all assets, all releases)](https://img.shields.io/github/downloads/0xAuro/NativeQuit/total?label=Total%20Downloads&style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases)
[![GitHub Downloads (specific asset, latest release)](https://img.shields.io/github/downloads/0xAuro/NativeQuit/latest/NativeQuit-v0.8.0.zip?displayAssetName=false&style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases/tag/v0.8.0)
[![GitHub Release Date](https://img.shields.io/github/release-date/0xAuro/NativeQuit?style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases/latest)
[![GitHub Release Version](https://img.shields.io/github/v/release/0xAuro/NativeQuit?style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases/latest)

[![Mod size](https://img.shields.io/badge/Mod_Size-378.6_KiB-0891b2?style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases/tag/v0.8.0)
![GitHub repo size](https://img.shields.io/github/repo-size/0xAuro/NativeQuit?style=for-the-badge)
[![GitHub Issues](https://img.shields.io/github/issues/0xAuro/NativeQuit?style=for-the-badge)](https://github.com/0xAuro/NativeQuit/issues)

[![GitHub License](https://img.shields.io/github/license/0xAuro/NativeQuit?label=License&style=for-the-badge&logo=gnu&logoColor=white)](https://github.com/0xAuro/NativeQuit/blob/main/LICENSE)
[![Rust 1.100.1](https://img.shields.io/badge/Rust-1.100.1-orange?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/0xAuro/NativeQuit/blob/main/rust-toolchain.toml)
[![VISE plugin](https://img.shields.io/static/v1?label=VISE&message=plugin&labelColor=555555&color=8B5CF6&style=for-the-badge)](https://github.com/letilav0/VISE)

</div>

<p align="center">
  <a href="../../README.md">English</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.it.md">Italiano</a> | <a href="README.es.md">Español</a> | <strong>Português</strong> | <a href="README.pl.md">Polski</a><br>
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## Instalação

Requer Windows 10 ou 11 x64 e [VISE](https://github.com/letilav0/VISE) `v1.2.2+` recomendado, ou `v1.1.0+` mínimo com ABI 1.10 ou mais recente.

1. Baixe `NativeQuit-vX.Y.Z.zip` em [Releases](https://github.com/0xAuro/NativeQuit/releases).
2. Extraia `NativeQuit.asi` e `NativeQuit.ini` na sua pasta `plugins/`.
3. Inicie o jogo e selecione **Sair do jogo** no menu de pausa, ou abra Menu de pausa, VISE Plugins, Native Quit para personalizar fundos e opções em tempo real.

## Recursos

### Salvar e sair

Selecionar **Sair do jogo** abre o aviso de saída em tela cheia do jogo com **Salvar e sair**, **Sair sem salvar** e **Cancelar**.

- **Salvamento automático verificado.** **Salvar e sair** aciona um salvamento automático e aguarda o VISE confirmar que a gravação terminou antes de fechar. Se o salvamento estiver bloqueado durante uma missão, o jogo permanece aberto e avisa você.
- **Confirmação sem salvar.** **Sair sem salvar** escurece a tela de saída atrás de uma confirmação rápida de **SIM** ou **NÃO**. Você também pode desativar **Salvar antes de sair** para voltar ao aviso clássico, ou ativar **Pular confirmação** para fechar imediatamente.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/pause-menu-entry.png" alt="Opção Sair do jogo no menu de pausa do jogo" width="100%"><br>
      <sub><b>Opção no menu de pausa.</b> Adiciona Sair do jogo diretamente ao menu de pausa, ou dentro de VISE Plugins em versões antigas do VISE.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/confirm-modal.jpg" alt="Tela cheia de Sair do jogo com os botões Salvar e sair, Sair sem salvar e Cancelar" width="100%"><br>
      <sub><b>Salvar e sair em tela cheia.</b> Salva antes de fechar, sai sem salvar ou cancela direto na tela de alerta do jogo.</sub>
    </td>
  </tr>
</table>
</div>

<p align="center">
  <img src="../../assets/quit-without-saving-confirm.jpg" alt="Alerta de saída escurecido com barra inferior de confirmação Sair sem salvar" width="100%"><br>
  <sub><b>Confirmação de saída sem salvar.</b> Escolher Sair sem salvar escurece o alerta atrás de uma segunda checagem com ícones ao vivo de controle ou teclado.</sub>
</p>

> [!IMPORTANT]
> Salvar e sair aguarda o VISE confirmar a gravação do salvamento automático antes de fechar o jogo. Em versões não compatíveis do VISE sem rastreamento de gravação de salvamento, Salvar e sair recusa fechar em vez de arriscar progresso não salvo.

---

### Fundos de saída e prévia ao vivo

O NativeQuit alterna entre 20 fundos do jogo sem repetir nenhum até completar a seleção ativa, ou fixa um único fundo estático. Passar o cursor sobre qualquer fundo nas configurações exibe uma prévia ao vivo decodificada dos seus arquivos locais do jogo; este repositório não distribui texturas do jogo.

1. Cerca de arame (Rosa)
2. Palmeiras (Rosa)
3. Saltos e dinheiro (Rosa)
4. Piscina e boia flamingo (Azul)
5. Saltos e martini (Azul)
6. Flamingos (Azul)
7. Iate de luxo
8. Supercarro
9. Horizonte da cidade
10. Guarda-sóis na praia
11. Praia vista de cima
12. Hidroavião
13. Hotel Art Déco
14. Martini e óculos
15. Pistola e balas
16. Capim do pântano
17. Palmeiras (Roxo)
18. Palmeiral (Roxo)
19. Folhas de palmeira
20. Escada de piscina (Azul)

---

### Controles, idiomas e encerramento

- **Qualquer controle.** Funciona ao mesmo tempo com Xbox, PlayStation, Nintendo Switch, teclado e mouse, com ícones de botões correspondentes.
- **Encerramento limpo.** Fecha o jogo como Alt+F4 sem deixar processo travado em segundo plano, funciona com overlays de Frame Generation e usa um painel desenhado caso os alertas em tela cheia estejam desligados ou indisponíveis.
- **13 idiomas.** Segue automaticamente o idioma do jogo ou permite escolher manualmente: inglês, francês, alemão, italiano, espanhol, português, polonês, russo, coreano, japonês, chinês simplificado, chinês tradicional e turco.
- **Avisos de atualização.** Notificações opcionais na inicialização quando sai uma versão mais recente do NativeQuit ou do VISE.

## Configurações no jogo

Todas as opções ficam em 3 abas do menu de pausa em Menu de pausa, VISE Plugins, Native Quit no VISE `v1.2.2+`. As alterações entram em vigor imediatamente e são salvas em `NativeQuit.ini`.

| Aba | Opções |
| :--- | :--- |
| Saída e alerta | Salvar antes de sair, Pular confirmação, Alerta nativo em tela cheia, Fundo do alerta aleatório, Fundo do alerta |
| Fundos | Ativa ou remove cada um dos 20 fundos nomeados da rotação aleatória com cartão de prévia ao vivo ao passar o cursor |
| Opções | Idioma, Verificar atualizações, Avisar sobre VISE desatualizado |

> [!NOTE]
> Edições manuais em `NativeQuit.ini` também são recarregadas a quente enquanto o jogo está rodando. Todas as chaves estão listadas em [NativeQuit.ini.example](../../NativeQuit.ini.example). Os registros são gravados em `NativeQuit.log` ao lado do plugin.

## Lançamentos

Consulte [CHANGELOG.md](../../CHANGELOG.md) para o histórico completo de versões.

## Compilar a partir do código-fonte ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

Requer [Rust](https://www.rust-lang.org/) via [`rust-toolchain.toml`](../../rust-toolchain.toml).

```powershell
git clone https://github.com/0xAuro/NativeQuit.git
cd NativeQuit
cargo build --release --locked
```

Renomeie `target\release\NativeQuit.dll` para `NativeQuit.asi`, copie `NativeQuit.ini.example` para `NativeQuit.ini` e coloque ambos em `plugins/`.

## Créditos

O NativeQuit se apoia nestes projetos de código aberto:

- Desenvolvimento do NativeQuit, interface do menu de pausa e localização por [@0xAuro](https://github.com/0xAuro).
- [VISE](https://github.com/letilav0/VISE) (MIT) pelo carregador de plugins host e API de páginas GameUI (veja [THIRD-PARTY.txt](../../THIRD-PARTY.txt)).
- [bcpack-rs](https://github.com/Ahmet-Dedeler/bcpack-rs) por Ahmet Dedeler (MIT OR Apache-2.0) para detiling Gfx10 em tempo de execução e decodificação de prévias de texturas BC7/BC1 (veja [THIRD-PARTY.txt](../../THIRD-PARTY.txt)).
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Public Domain), adaptado via [@thyaguster](https://github.com/thyaguster) (MIT), para ícones de controle e teclado.

## Licença

GPL-3.0-or-later. Sem afiliação com o detentor dos direitos do jogo. Este repositório não distribui arquivos do jogo, assets, saves ou binários de SDK proprietários. Veja [LICENSE](../../LICENSE).
