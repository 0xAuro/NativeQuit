<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeQuit/refs/heads/main/assets/icon.png" alt="NativeQuit-Logo" width="100">
</p>

<h1 align="center">NativeQuit</h1>

<p align="center">
  Eigenständiges <a href="https://github.com/letilav0/VISE">VISE</a>-Plugin, das dem Pausenmenü die Schaltfläche <strong>Spiel beenden</strong> hinzufügt – mit Speichern und Beenden, 20 Beenden-Hintergründen samt Live-Vorschau, adaptiven Controller-Symbolen und 13 Sprachen. Alle Optionen werden direkt im Pausenmenü ohne Neustart übernommen.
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
  <a href="../../README.md">English</a> | <a href="README.fr.md">Français</a> | <strong>Deutsch</strong> | <a href="README.it.md">Italiano</a> | <a href="README.es.md">Español</a> | <a href="README.pt.md">Português</a> | <a href="README.pl.md">Polski</a><br>
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## Installation

Erfordert Windows 10 oder 11 x64 sowie [VISE](https://github.com/letilav0/VISE) `v1.2.2+` (empfohlen) oder mindestens `v1.1.0+` mit ABI 1.10 oder neuer.

1. Lade `NativeQuit-vX.Y.Z.zip` unter [Releases](https://github.com/0xAuro/NativeQuit/releases) herunter.
2. Entpacke `NativeQuit.asi` und `NativeQuit.ini` in deinen Ordner `plugins/`.
3. Starte das Spiel und wähle **Spiel beenden** im Pausenmenü, oder öffne Pausenmenü, VISE Plugins, Native Quit, um Hintergründe und Optionen live anzupassen.

## Funktionen

### Speichern und Beenden

Bei Auswahl von **Spiel beenden** öffnet sich der Vollbild-Beenden-Hinweis des Spiels mit **Speichern und Beenden**, **Ohne Speichern beenden** und **Abbrechen**.

- **Geprüfte automatische Speicherung.** **Speichern und Beenden** startet eine automatische Speicherung und wartet vor dem Schließen, bis VISE den Abschluss des Schreibvorgangs bestätigt. Ist das Speichern während einer Mission gesperrt, bleibt das Spiel offen und informiert dich.
- **Bestätigung bei ungespeichertem Beenden.** **Ohne Speichern beenden** dunkelt den Hinweisbildschirm hinter einer kurzen **JA**- oder **NEIN**-Abfrage ab. Du kannst außerdem **Vor dem Beenden speichern** für die klassische Abfrage ausschalten oder **Bestätigung überspringen** aktivieren, um sofort zu schließen.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/pause-menu-entry.png" alt="Eintrag Spiel beenden im Pausenmenü des Spiels" width="100%"><br>
      <sub><b>Pausenmenü-Eintrag.</b> Fügt Spiel beenden direkt ins Pausenmenü ein, oder unter VISE Plugins bei älteren VISE-Versionen.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/confirm-modal.jpg" alt="Vollbild-Beenden-Hinweis mit Speichern und Beenden, Ohne Speichern beenden und Abbrechen" width="100%"><br>
      <sub><b>Speichern und Beenden im Vollbild.</b> Speichert vor dem Schließen, beendet ohne Speichern oder bricht direkt im Hinweisbildschirm des Spiels ab.</sub>
    </td>
  </tr>
</table>
</div>

<p align="center">
  <img src="../../assets/quit-without-saving-confirm.jpg" alt="Abgedunkelter Beenden-Hinweis mit Bestätigungsleiste für Ohne Speichern beenden am unteren Rand" width="100%"><br>
  <sub><b>Bestätigung ohne Speichern.</b> Die Wahl von Ohne Speichern beenden dunkelt den Hinweis hinter einer zweiten Abfrage mit passenden Controller- oder Tastaturhinweisen ab.</sub>
</p>

> [!IMPORTANT]
> Speichern und Beenden wartet auf die Bestätigung von VISE, dass die automatische Speicherung geschrieben wurde, bevor das Spiel geschlossen wird. Auf nicht unterstützten VISE-Versionen ohne Überwachung des Speichervorgangs bricht Speichern und Beenden ab, statt ungespeicherten Fortschritt zu riskieren.

---

### Beenden-Hintergründe und Live-Vorschau

NativeQuit rotiert durch 20 Spielhintergründe ohne Wiederholung, bis die aktive Auswahl durchgelaufen ist, oder fixiert ein festes Bild. Beim Überfahren eines Hintergrunds in den Einstellungen erscheint eine Live-Vorschau, die direkt aus deinen lokalen Spieldateien dekodiert wird; dieses Repository enthält keine Spieltexturen.

1. Stacheldrahtzaun (Pink)
2. Palmen (Pink)
3. High Heels & Geld (Pink)
4. Pool & Flamingo-Ring (Blau)
5. High Heels & Martini (Blau)
6. Flamingos (Blau)
7. Luxusjacht
8. Supersportwagen
9. Stadt-Skyline
10. Sonnenschirme am Strand
11. Strand von oben
12. Wasserflugzeug
13. Art-déco-Hotel
14. Martini & Sonnenbrille
15. Pistole & Patronen
16. Schilfgras
17. Palmen (Lila)
18. Palmenhain (Lila)
19. Palmwedel
20. Poolleiter (Blau)

---

### Eingabe, Sprachen und Beenden

- **Jede Eingabemethode.** Funktioniert gleichzeitig mit Xbox-, PlayStation- und Nintendo-Switch-Controllern sowie Tastatur und Maus – jeweils mit den passenden Tastensymbolen.
- **Sauberes Beenden.** Schließt das Spiel wie Alt+F4 ohne hängenbleibenden Hintergrundprozess, funktioniert mit Frame-Generation-Overlays und weicht auf ein gezeichnetes Panel aus, wenn Vollbild-Hinweise deaktiviert oder nicht verfügbar sind.
- **13 Sprachen.** Passt sich automatisch an die Spielsprache an oder lässt sich manuell wählen: Englisch, Französisch, Deutsch, Italienisch, Spanisch, Portugiesisch, Polnisch, Russisch, Koreanisch, Japanisch, Chinesisch (vereinfacht), Chinesisch (traditionell) und Türkisch.
- **Update-Hinweise.** Optionale Startmeldungen, wenn eine neuere Version von NativeQuit oder VISE verfügbar ist.

## Einstellungen im Spiel

Alle Optionen befinden sich unter VISE `v1.2.2+` in 3 Tabs im Pausenmenü unter Pausenmenü, VISE Plugins, Native Quit. Änderungen wirken sofort und werden in `NativeQuit.ini` gespeichert.

| Tab | Optionen |
| :--- | :--- |
| Beenden & Hinweis | Vor dem Beenden speichern, Bestätigung überspringen, Nativer Vollbild-Hinweis, Zufälliger Hinweishintergrund, Hinweishintergrund |
| Hintergründe | Schaltet jeden der 20 benannten Hintergründe mit Live-Vorschaukarte beim Überfahren für die Zufallsrotation ein oder aus |
| Optionen | Sprache, Nach Updates suchen, Bei veraltetem VISE warnen |

> [!NOTE]
> Manuelle Änderungen an `NativeQuit.ini` werden ebenfalls im laufenden Spiel neu geladen. Alle Schlüssel sind in [NativeQuit.ini.example](../../NativeQuit.ini.example) aufgeführt. Protokolle landen in `NativeQuit.log` neben dem Plugin.

## Veröffentlichungen

Den vollständigen Änderungsverlauf findest du in [CHANGELOG.md](../../CHANGELOG.md).

## Aus dem Quellcode bauen ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

Erfordert [Rust](https://www.rust-lang.org/) gemäß [`rust-toolchain.toml`](../../rust-toolchain.toml).

```powershell
git clone https://github.com/0xAuro/NativeQuit.git
cd NativeQuit
cargo build --release --locked
```

Benenne `target\release\NativeQuit.dll` in `NativeQuit.asi` um, kopiere `NativeQuit.ini.example` nach `NativeQuit.ini` und lege beide Dateien in `plugins/` ab.

## Danksagungen

NativeQuit baut auf folgenden Open-Source-Projekten auf:

- Entwicklung von NativeQuit, Pausenmenü-Oberfläche und Übersetzungen von [@0xAuro](https://github.com/0xAuro).
- [VISE](https://github.com/letilav0/VISE) (MIT) für den Host-Plugin-Loader und die GameUI-Seiten-API (siehe [THIRD-PARTY.txt](../../THIRD-PARTY.txt)).
- [bcpack-rs](https://github.com/Ahmet-Dedeler/bcpack-rs) von Ahmet Dedeler (MIT OR Apache-2.0) für Gfx10-Detiling zur Laufzeit und BC7/BC1-Texturvorschau-Dekodierung (siehe [THIRD-PARTY.txt](../../THIRD-PARTY.txt)).
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Public Domain), angepasst über [@thyaguster](https://github.com/thyaguster) (MIT), für Controller- und Tastatursymbole.

## Lizenz

GPL-3.0-or-later. Nicht mit dem Rechteinhaber des Spiels verbunden. Dieses Repository enthält keine Spieldateien, Assets, Spielstände oder proprietären SDK-Binärdateien. Siehe [LICENSE](../../LICENSE).
