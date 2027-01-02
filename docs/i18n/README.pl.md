<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeQuit/refs/heads/main/assets/icon.png" alt="Logo NativeQuit" width="100">
</p>

<h1 align="center">NativeQuit</h1>

<p align="center">
  Samodzielna wtyczka <a href="https://github.com/letilav0/VISE">VISE</a> dodająca przycisk <strong>Wyjdź z gry</strong> do menu pauzy z funkcją Zapisz i wyjdź, 20 tłami ekranu wyjścia z podglądem na żywo, adaptacyjnymi ikonami kontrolerów oraz 13 językami. Każda opcja działa na żywo z poziomu menu pauzy.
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
  <a href="../../README.md">English</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.it.md">Italiano</a> | <a href="README.es.md">Español</a> | <a href="README.pt.md">Português</a> | <strong>Polski</strong><br>
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## Instalacja

Wymaga Windows 10 lub 11 x64 oraz [VISE](https://github.com/letilav0/VISE) `v1.2.2+` (zalecane) lub co najmniej `v1.1.0+` z ABI 1.10 albo nowszym.

1. Pobierz `NativeQuit-vX.Y.Z.zip` ze strony [Releases](https://github.com/0xAuro/NativeQuit/releases).
2. Rozpakuj `NativeQuit.asi` oraz `NativeQuit.ini` do folderu `plugins/`.
3. Uruchom grę i wybierz **Wyjdź z gry** w menu pauzy albo otwórz Menu pauzy, VISE Plugins, Native Quit, aby dostosować tła i opcje na żywo.

## Funkcje

### Zapisz i wyjdź

Wybranie **Wyjdź z gry** otwiera pełnoekranowy komunikat wyjścia gry z opcjami **Zapisz i wyjdź**, **Wyjdź bez zapisywania** oraz **Anuluj**.

- **Zweryfikowany autozapis.** **Zapisz i wyjdź** uruchamia automatyczny zapis i czeka przed zamknięciem, aż VISE potwierdzi zakończenie zapisu na dysku. Jeśli zapisywanie jest zablokowane podczas misji, gra pozostaje otwarta i informuje o tym.
- **Potwierdzenie bez zapisu.** **Wyjdź bez zapisywania** przyciemnia ekran wyjścia za szybkim potwierdzeniem **TAK** lub **NIE**. Możesz także wyłączyć **Zapisz przed wyjściem**, aby wrócić do klasycznego komunikatu, albo włączyć **Pomiń potwierdzenie**, by zamknąć grę od razu.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/pause-menu-entry.png" alt="Pozycja Wyjdź z gry w menu pauzy" width="100%"><br>
      <sub><b>Pozycja w menu pauzy.</b> Dodaje Wyjdź z gry bezpośrednio do menu pauzy lub do sekcji VISE Plugins na starszych wersjach VISE.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/confirm-modal.jpg" alt="Pełnoekranowy ekran Wyjdź z gry z przyciskami Zapisz i wyjdź, Wyjdź bez zapisywania i Anuluj" width="100%"><br>
      <sub><b>Pełnoekranowe Zapisz i wyjdź.</b> Zapisuje przed zamknięciem, wychodzi bez zapisywania albo anuluje na ekranie alertu gry.</sub>
    </td>
  </tr>
</table>
</div>

<p align="center">
  <img src="../../assets/quit-without-saving-confirm.jpg" alt="Przyciemniony alert wyjścia z dolnym paskiem potwierdzenia Wyjdź bez zapisywania" width="100%"><br>
  <sub><b>Potwierdzenie wyjścia bez zapisywania.</b> Wybranie Wyjdź bez zapisywania przyciemnia alert za drugim sprawdzeniem z podpowiedziami dla kontrolera lub klawiatury na żywo.</sub>
</p>

> [!IMPORTANT]
> Zapisz i wyjdź czeka na potwierdzenie zapisu autozapisu przez VISE przed zamknięciem gry. Na nieobsługiwanych wersjach VISE bez śledzenia zapisu Zapisz i wyjdź odmawia zamknięcia zamiast ryzykować utratę niezapisanych postępów.

---

### Tła ekranu wyjścia i podgląd na żywo

NativeQuit obraca się wśród 20 teł gry bez powtarzania, dopóki aktywna pula się nie wyczerpie, lub przypina jedno stałe tło. Najechanie na dowolne tło w ustawieniach wyświetla podgląd na żywo dekodowany z lokalnych plików gry; to repozytorium nie zawiera żadnych tekstur gry.

1. Ogrodzenie z drutu (Różowy)
2. Palmy (Różowy)
3. Szpilki i gotówka (Różowy)
4. Basen i dmuchany flaming (Niebieski)
5. Szpilki i martini (Niebieski)
6. Flamingi (Niebieski)
7. Luksusowy jacht
8. Supersamochód
9. Panorama miasta
10. Parasole plażowe
11. Plaża z góry
12. Wodnosamolot
13. Hotel Art Déco
14. Martini i okulary
15. Pistolet i naboje
16. Trawy bagienne
17. Palmy (Fioletowy)
18. Gaj palmowy (Fioletowy)
19. Liście palmowe
20. Drabinka basenowa (Niebieski)

---

### Sterowanie, języki i zamykanie

- **Dowolne sterowanie.** Działa jednocześnie z kontrolerami Xbox, PlayStation, Nintendo Switch, klawiaturą i myszą, wyświetlając pasujące ikony przycisków.
- **Czyste zamykanie.** Zamyka grę jak Alt+F4 bez pozostawiania zawieszonego procesu w tle, współpracuje z nakładkami Frame Generation i przełącza się na rysowany panel, gdy pełnoekranowe alerty są wyłączone lub niedostępne.
- **13 języków.** Automatycznie dopasowuje się do języka gry lub pozwala wybrać go ręcznie: angielski, francuski, niemiecki, włoski, hiszpański, portugalski, polski, rosyjski, koreański, japoński, chiński uproszczony, chiński tradycyjny i turecki.
- **Powiadomienia o aktualizacjach.** Opcjonalne komunikaty przy uruchomieniu, gdy pojawi się nowsza wersja NativeQuit lub VISE.

## Ustawienia w grze

Wszystkie opcje znajdują się w 3 zakładkach menu pauzy w Menu pauzy, VISE Plugins, Native Quit w VISE `v1.2.2+`. Zmiany działają natychmiast i zapisują się w `NativeQuit.ini`.

| Zakładka | Opcje |
| :--- | :--- |
| Wyjście i alert | Zapisz przed wyjściem, Pomiń potwierdzenie, Natywny alert pełnoekranowy, Losowe tło alertu, Tło alertu |
| Tła | Włącza lub wyklucza każde z 20 nazwanych teł z losowej rotacji wraz z kartą podglądu na żywo po najechaniu |
| Opcje | Język, Sprawdzaj aktualizacje, Ostrzegaj o starym VISE |

> [!NOTE]
> Ręczne zmiany w `NativeQuit.ini` również przeładowują się na żywo w trakcie działania gry. Wszystkie klucze są wymienione w [NativeQuit.ini.example](../../NativeQuit.ini.example). Logi zapisują się w pliku `NativeQuit.log` obok wtyczki.

## Wydania

Pełną historię wydań znajdziesz w [CHANGELOG.md](../../CHANGELOG.md).

## Kompilacja ze źródeł ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

Wymaga [Rust](https://www.rust-lang.org/) zgodnie z [`rust-toolchain.toml`](../../rust-toolchain.toml).

```powershell
git clone https://github.com/0xAuro/NativeQuit.git
cd NativeQuit
cargo build --release --locked
```

Zmień nazwę `target\release\NativeQuit.dll` na `NativeQuit.asi`, skopiuj `NativeQuit.ini.example` jako `NativeQuit.ini` i umieść oba pliki w `plugins/`.

## Podziękowania

NativeQuit korzysta z następujących projektów open source:

- Rozwój NativeQuit, interfejs menu pauzy i tłumaczenia: [@0xAuro](https://github.com/0xAuro).
- [VISE](https://github.com/letilav0/VISE) (MIT) za loader wtyczek hosta i API stron GameUI (zobacz [THIRD-PARTY.txt](../../THIRD-PARTY.txt)).
- [bcpack-rs](https://github.com/Ahmet-Dedeler/bcpack-rs) autorstwa Ahmeta Dedelera (MIT OR Apache-2.0) za detiling Gfx10 w czasie rzeczywistym i dekodowanie podglądów tekstur BC7/BC1 (zobacz [THIRD-PARTY.txt](../../THIRD-PARTY.txt)).
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Public Domain), zaadaptowane przez [@thyaguster](https://github.com/thyaguster) (MIT), za ikony kontrolerów i klawiatury.

## Licencja

GPL-3.0-or-later. Brak powiązania z właścicielem praw do gry. To repozytorium nie zawiera plików gry, zasobów, zapisów ani zastrzeżonych plików binarnych SDK. Zobacz [LICENSE](../../LICENSE).
