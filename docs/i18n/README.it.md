<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeQuit/refs/heads/main/assets/icon.png" alt="Logo NativeQuit" width="100">
</p>

<h1 align="center">NativeQuit</h1>

<p align="center">
  Plugin <a href="https://github.com/letilav0/VISE">VISE</a> autonomo che aggiunge un pulsante <strong>Esci dal gioco</strong> al menu di pausa con Salva ed esci, 20 sfondi di uscita con anteprima dal vivo, icone controller adattive e 13 lingue. Ogni opzione si aggiorna dal vivo direttamente dal menu di pausa.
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
  <a href="../../README.md">English</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <strong>Italiano</strong> | <a href="README.es.md">Español</a> | <a href="README.pt.md">Português</a> | <a href="README.pl.md">Polski</a><br>
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## Installazione

Richiede Windows 10 o 11 x64 e [VISE](https://github.com/letilav0/VISE) `v1.2.2+` consigliato, oppure `v1.1.0+` minimo con ABI 1.10 o successiva.

1. Scarica `NativeQuit-vX.Y.Z.zip` da [Releases](https://github.com/0xAuro/NativeQuit/releases).
2. Estrai `NativeQuit.asi` e `NativeQuit.ini` nella cartella `plugins/`.
3. Avvia il gioco e seleziona **Esci dal gioco** nel menu di pausa, oppure apri Menu di pausa, VISE Plugins, Native Quit per personalizzare sfondi e opzioni dal vivo.

## Funzionalità

### Salva ed esci

Selezionando **Esci dal gioco** si apre la schermata di uscita a schermo intero del gioco con **Salva ed esci**, **Esci senza salvare** e **Annulla**.

- **Salvataggio automatico verificato.** **Salva ed esci** avvia un salvataggio automatico e attende che VISE confermi il completamento della scrittura prima di chiudere. Se il salvataggio è bloccato durante una missione, il gioco resta aperto e ti avvisa.
- **Conferma senza salvataggio.** **Esci senza salvare** scurisce la schermata di uscita dietro una rapida conferma **SÌ** o **NO**. Puoi anche disattivare **Salva prima di uscire** per la richiesta classica, oppure attivare **Salta conferma** per chiudere subito.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/pause-menu-entry.png" alt="Voce Esci dal gioco nel menu di pausa" width="100%"><br>
      <sub><b>Voce nel menu di pausa.</b> Aggiunge Esci dal gioco direttamente al menu di pausa, o dentro VISE Plugins sulle build più vecchie di VISE.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/confirm-modal.jpg" alt="Schermata Esci dal gioco a schermo intero con Salva ed esci, Esci senza salvare e Annulla" width="100%"><br>
      <sub><b>Salva ed esci a schermo intero.</b> Salva prima di chiudere, esce senza salvare o annulla dalla schermata di avviso del gioco.</sub>
    </td>
  </tr>
</table>
</div>

<p align="center">
  <img src="../../assets/quit-without-saving-confirm.jpg" alt="Avviso di uscita scurito con barra di conferma Esci senza salvare in basso" width="100%"><br>
  <sub><b>Conferma di uscita senza salvataggio.</b> Scegliere Esci senza salvare scurisce l'avviso dietro un secondo controllo con icone dal vivo per controller o tastiera.</sub>
</p>

> [!IMPORTANT]
> Salva ed esci attende che VISE confermi la scrittura del salvataggio automatico prima di chiudere il gioco. Sulle build di VISE non supportate prive di monitoraggio della scrittura dei salvataggi, Salva ed esci rifiuta di uscire invece di rischiare progressi non salvati.

---

### Sfondi di uscita e anteprima dal vivo

NativeQuit ruota tra 20 sfondi del gioco senza ripeterli finché il gruppo attivo non è completato, oppure blocca un singolo sfondo fisso. Passando il cursore su uno sfondo nelle impostazioni compare un'anteprima dal vivo decodificata dai file locali del gioco; questo repository non distribuisce texture del gioco.

1. Recinzione spinata (Rosa)
2. Palme (Rosa)
3. Tacchi e banconote (Rosa)
4. Piscina e fenicottero (Blu)
5. Tacchi e martini (Blu)
6. Fenicotteri (Blu)
7. Yacht di lusso
8. Superauto
9. Profilo urbano
10. Ombrelloni da spiaggia
11. Spiaggia dall'alto
12. Idrovolante
13. Hotel Art Déco
14. Martini e occhiali
15. Pistola e proiettili
16. Erba di palude
17. Palme (Viola)
18. Palmeto (Viola)
19. Fronde di palma
20. Scaletta piscina (Blu)

---

### Input, lingue e chiusura

- **Qualsiasi periferica.** Funziona contemporaneamente con Xbox, PlayStation, Nintendo Switch, tastiera e mouse, mostrando le icone dei pulsanti corrispondenti.
- **Chiusura pulita.** Chiude il gioco come Alt+F4 senza lasciare processi bloccati in background, funziona con gli overlay di Frame Generation e ripiega su un pannello disegnato se gli avvisi a schermo intero sono disattivati o non disponibili.
- **13 lingue.** Segue automaticamente la lingua del gioco oppure si seleziona manualmente: inglese, francese, tedesco, italiano, spagnolo, portoghese, polacco, russo, coreano, giapponese, cinese semplificato, cinese tradizionale e turco.
- **Avvisi di aggiornamento.** Notifiche facoltative all'avvio quando è disponibile una versione più recente di NativeQuit o VISE.

## Impostazioni in gioco

Tutte le opzioni si trovano in 3 schede del menu di pausa in Menu di pausa, VISE Plugins, Native Quit su VISE `v1.2.2+`. Le modifiche hanno effetto immediato e vengono salvate in `NativeQuit.ini`.

| Scheda | Opzioni |
| :--- | :--- |
| Uscita e avviso | Salva prima di uscire, Salta conferma, Avviso nativo a schermo intero, Sfondo avviso casuale, Sfondo dell'avviso |
| Sfondi | Attiva o esclude ciascuno dei 20 sfondi con nome dalla rotazione casuale con scheda di anteprima dal vivo al passaggio |
| Opzioni | Lingua, Controlla aggiornamenti, Avvisa se VISE è obsoleto |

> [!NOTE]
> Anche le modifiche manuali a `NativeQuit.ini` si ricaricano a caldo mentre il gioco è in esecuzione. Ogni chiave è elencata in [NativeQuit.ini.example](../../NativeQuit.ini.example). I log vengono scritti in `NativeQuit.log` accanto al plugin.

## Versioni

Consulta [CHANGELOG.md](../../CHANGELOG.md) per la cronologia completa delle versioni.

## Compilazione da sorgente ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

Richiede [Rust](https://www.rust-lang.org/) tramite [`rust-toolchain.toml`](../../rust-toolchain.toml).

```powershell
git clone https://github.com/0xAuro/NativeQuit.git
cd NativeQuit
cargo build --release --locked
```

Rinomina `target\release\NativeQuit.dll` in `NativeQuit.asi`, copia `NativeQuit.ini.example` in `NativeQuit.ini` e inserisci entrambi in `plugins/`.

## Crediti

NativeQuit si basa su questi progetti open source:

- Sviluppo di NativeQuit, interfaccia del menu di pausa e localizzazione a cura di [@0xAuro](https://github.com/0xAuro).
- [VISE](https://github.com/letilav0/VISE) (MIT) per il caricatore di plugin host e l'API delle pagine GameUI (vedi [THIRD-PARTY.txt](../../THIRD-PARTY.txt)).
- [bcpack-rs](https://github.com/Ahmet-Dedeler/bcpack-rs) di Ahmet Dedeler (MIT OR Apache-2.0) per il detiling Gfx10 a runtime e la decodifica delle anteprime texture BC7/BC1 (vedi [THIRD-PARTY.txt](../../THIRD-PARTY.txt)).
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Public Domain), adattato tramite [@thyaguster](https://github.com/thyaguster) (MIT), per le icone di controller e tastiera.

## Licenza

GPL-3.0-or-later. Non affiliato al titolare dei diritti del gioco. Questo repository non distribuisce file di gioco, asset, salvataggi o binari SDK proprietari. Vedi [LICENSE](../../LICENSE).
