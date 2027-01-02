<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeQuit/refs/heads/main/assets/icon.png" alt="Логотип NativeQuit" width="100">
</p>

<h1 align="center">NativeQuit</h1>

<p align="center">
  Автономный плагин <a href="https://github.com/letilav0/VISE">VISE</a>, добавляющий кнопку <strong>Выйти из игры</strong> в меню паузы с функцией «Сохранить и выйти», 20 фонами экрана выхода с предпросмотром в реальном времени, адаптивными значками геймпадов и 13 языками. Все настройки применяются сразу прямо из меню паузы.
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
  <a href="../../README.md">English</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.it.md">Italiano</a> | <a href="README.es.md">Español</a> | <a href="README.pt.md">Português</a> | <a href="README.pl.md">Polski</a><br>
  <strong>Русский</strong> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## Установка

Требуется Windows 10 или 11 x64 и [VISE](https://github.com/letilav0/VISE) `v1.2.2+` (рекомендуется) или минимум `v1.1.0+` с ABI 1.10 и новее.

1. Скачайте `NativeQuit-vX.Y.Z.zip` со страницы [Releases](https://github.com/0xAuro/NativeQuit/releases).
2. Распакуйте `NativeQuit.asi` и `NativeQuit.ini` в папку `plugins/`.
3. Запустите игру и выберите **Выйти из игры** в меню паузы либо откройте Меню паузы, VISE Plugins, Native Quit, чтобы настраивать фоны и параметры на лету.

## Возможности

### Сохранить и выйти

Выбор **Выйти из игры** открывает полноэкранный экран выхода игры с кнопками **Сохранить и выйти**, **Выйти без сохранения** и **Отмена**.

- **Проверенное автосохранение.** **Сохранить и выйти** запускает автосохранение и ждёт перед закрытием, пока VISE не подтвердит завершение записи. Если сохранение заблокировано во время задания, игра остаётся открытой и сообщает об этом.
- **Подтверждение выхода без сохранения.** **Выйти без сохранения** затемняет экран выхода за быстрым подтверждением **ДА** или **НЕТ**. Можно также отключить **Сохранять перед выходом** ради классического запроса или включить **Пропускать подтверждение**, чтобы закрывать игру сразу.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/pause-menu-entry.png" alt="Пункт Выйти из игры в меню паузы" width="100%"><br>
      <sub><b>Пункт в меню паузы.</b> Добавляет «Выйти из игры» прямо в меню паузы или в раздел VISE Plugins на старых сборках VISE.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/confirm-modal.jpg" alt="Полноэкранный экран выхода с кнопками Сохранить и выйти, Выйти без сохранения и Отмена" width="100%"><br>
      <sub><b>Полноэкранное «Сохранить и выйти».</b> Сохраняет перед выходом, выходит без сохранения или отменяет на штатном экране уведомления игры.</sub>
    </td>
  </tr>
</table>
</div>

<p align="center">
  <img src="../../assets/quit-without-saving-confirm.jpg" alt="Затемнённый экран выхода с нижней полосой подтверждения Выйти без сохранения" width="100%"><br>
  <sub><b>Подтверждение выхода без сохранения.</b> Выбор «Выйти без сохранения» затемняет экран за повторной проверкой с актуальными подсказками геймпада или клавиатуры.</sub>
</p>

> [!IMPORTANT]
> «Сохранить и выйти» дожидается подтверждения записи автосохранения от VISE перед закрытием игры. На неподдерживаемых сборках VISE без отслеживания записи сохранения эта опция отказывается закрывать игру, чтобы не рисковать несохранённым прогрессом.

---

### Фоны экрана выхода и предпросмотр

NativeQuit перебирает 20 игровых фонов без повторов, пока активный список не пройдёт целиком, либо закрепляет один статичный фон. При наведении на любой фон в настройках показывается предпросмотр в реальном времени, декодированный из локальных файлов игры; этот репозиторий не содержит игровых текстур.

1. Колючая проволока (розовый)
2. Пальмы (розовый)
3. Каблуки и купюры (розовый)
4. Бассейн и круг-фламинго (синий)
5. Каблуки и мартини (синий)
6. Фламинго (синий)
7. Роскошная яхта
8. Суперкар
9. Панорама города
10. Пляжные зонты
11. Пляж сверху
12. Гидросамолёт
13. Отель ар-деко
14. Мартини и очки
15. Пистолет и патроны
16. Болотные травы
17. Пальмы (фиолетовый)
18. Пальмовая роща (фиолетовый)
19. Пальмовые листья
20. Лестница бассейна (синий)

---

### Управление, языки и закрытие

- **Любое устройство ввода.** Одновременно работает с Xbox, PlayStation, Nintendo Switch, клавиатурой и мышью, отображая подходящие значки кнопок.
- **Корректное завершение.** Закрывает игру как Alt+F4 без зависшего фонового процесса, совместимо с оверлеями Frame Generation и переключается на отрисованную панель, если полноэкранные экраны отключены или недоступны.
- **13 языков.** Автоматически подстраивается под язык игры или выбирается вручную: английский, французский, немецкий, итальянский, испанский, португальский, польский, русский, корейский, японский, упрощённый китайский, традиционный китайский и турецкий.
- **Уведомления об обновлениях.** Необязательные уведомления при запуске о выходе новой версии NativeQuit или VISE.

## Настройки в игре

Все параметры собраны в 3 вкладках меню паузы в разделе Меню паузы, VISE Plugins, Native Quit на VISE `v1.2.2+`. Изменения вступают в силу мгновенно и сохраняются в `NativeQuit.ini`.

| Вкладка | Параметры |
| :--- | :--- |
| Выход и экран | Сохранять перед выходом, Пропускать подтверждение, Нативный полноэкранный экран, Случайный фон экрана выхода, Фон экрана выхода |
| Фоны | Включает или исключает каждый из 20 именованных фонов из случайной ротации с карточкой предпросмотра при наведении |
| Параметры | Язык, Проверять обновления, Предупреждать об устаревшем VISE |

> [!NOTE]
> Ручные правки в `NativeQuit.ini` также подхватываются на лету во время работы игры. Все ключи перечислены в [NativeQuit.ini.example](../../NativeQuit.ini.example). Журнал записывается в `NativeQuit.log` рядом с плагином.

## Выпуски

Полную историю выпусков смотрите в [CHANGELOG.md](../../CHANGELOG.md).

## Сборка из исходников ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

Требуется [Rust](https://www.rust-lang.org/) согласно [`rust-toolchain.toml`](../../rust-toolchain.toml).

```powershell
git clone https://github.com/0xAuro/NativeQuit.git
cd NativeQuit
cargo build --release --locked
```

Переименуйте `target\release\NativeQuit.dll` в `NativeQuit.asi`, скопируйте `NativeQuit.ini.example` в `NativeQuit.ini` и поместите оба файла в `plugins/`.

## Благодарности

NativeQuit опирается на следующие проекты с открытым исходным кодом:

- Разработка NativeQuit, интерфейс меню паузы и локализация — [@0xAuro](https://github.com/0xAuro).
- [VISE](https://github.com/letilav0/VISE) (MIT) — загрузчик плагинов и API страниц GameUI (см. [THIRD-PARTY.txt](../../THIRD-PARTY.txt)).
- [bcpack-rs](https://github.com/Ahmet-Dedeler/bcpack-rs) от Ahmet Dedeler (MIT OR Apache-2.0) — detiling Gfx10 во время выполнения и декодирование текстур предпросмотра BC7/BC1 (см. [THIRD-PARTY.txt](../../THIRD-PARTY.txt)).
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Public Domain), адаптировано через [@thyaguster](https://github.com/thyaguster) (MIT) — значки контроллеров и клавиатуры.

## Лицензия

GPL-3.0-or-later. Не связано с правообладателем игры. Этот репозиторий не распространяет файлы игры, ресурсы, сохранения или проприетарные бинарные файлы SDK. См. [LICENSE](../../LICENSE).
