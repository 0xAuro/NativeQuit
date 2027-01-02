<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeQuit/refs/heads/main/assets/icon.png" alt="NativeQuit 로고" width="100">
</p>

<h1 align="center">NativeQuit</h1>

<p align="center">
  일시 정지 메뉴에 <strong>게임 종료</strong> 버튼을 추가하는 독립형 <a href="https://github.com/letilav0/VISE">VISE</a> 플러그인입니다. 저장하고 종료, 실시간 미리보기가 포함된 20종의 종료 배경, 자동 전환 컨트롤러 아이콘, 13개 언어를 지원하며 모든 옵션은 일시 정지 메뉴에서 즉시 적용됩니다.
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
  <a href="README.ru.md">Русский</a> | <strong>한국어</strong> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## 설치

Windows 10 또는 11 x64가 필요하며 [VISE](https://github.com/letilav0/VISE) `v1.2.2+` 이상을 권장합니다. 최소 요구 사양은 ABI 1.10 이상을 지원하는 `v1.1.0+`입니다.

1. [Releases](https://github.com/0xAuro/NativeQuit/releases)에서 `NativeQuit-vX.Y.Z.zip`을 다운로드합니다.
2. `NativeQuit.asi`와 `NativeQuit.ini`를 `plugins/` 폴더에 압축 해제합니다.
3. 게임을 실행하고 일시 정지 메뉴에서 **게임 종료**를 선택하거나, 일시 정지 메뉴 > VISE Plugins > Native Quit에서 배경과 옵션을 실시간으로 설정하세요.

## 기능

### 저장하고 종료

**게임 종료**를 선택하면 **저장하고 종료**, **저장하지 않고 종료**, **취소**가 포함된 게임의 전체 화면 종료 알림이 열립니다.

- **검증된 자동 저장.** **저장하고 종료**는 자동 저장을 실행한 뒤, VISE가 저장 완료를 확인할 때까지 기다렸다가 게임을 닫습니다. 임무 중 저장이 차단된 경우 게임을 닫지 않고 알려 줍니다.
- **저장하지 않고 종료 확인.** **저장하지 않고 종료**를 고르면 종료 화면이 어두워지며 간단한 **예** / **아니요** 재확인 창이 나타납니다. **종료 전 저장**을 꺼서 기본 확인 창을 쓰거나, **확인 건너뛰기**를 켜서 바로 종료할 수도 있습니다.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/pause-menu-entry.png" alt="게임 내 일시 정지 메뉴의 게임 종료 항목" width="100%"><br>
      <sub><b>일시 정지 메뉴 항목.</b> 일시 정지 메뉴에 게임 종료를 직접 추가하며, 구버전 VISE에서는 VISE Plugins 안에 표시됩니다.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/confirm-modal.jpg" alt="저장하고 종료, 저장하지 않고 종료, 취소 버튼이 있는 전체 화면 종료 알림" width="100%"><br>
      <sub><b>전체 화면 저장하고 종료.</b> 게임의 알림 화면에서 저장 후 종료, 저장하지 않고 종료, 취소를 바로 선택할 수 있습니다.</sub>
    </td>
  </tr>
</table>
</div>

<p align="center">
  <img src="../../assets/quit-without-saving-confirm.jpg" alt="하단에 저장하지 않고 종료 확인 표시줄이 있는 어두워진 종료 알림" width="100%"><br>
  <sub><b>미저장 종료 확인.</b> 저장하지 않고 종료를 선택하면 알림 화면이 어두워지며 컨트롤러 또는 키보드 버튼 안내와 함께 한 번 더 확인합니다.</sub>
</p>

> [!IMPORTANT]
> 저장하고 종료는 게임을 닫기 전에 VISE가 자동 저장 쓰기 완료를 확인할 때까지 기다립니다. 저장 쓰기 추적을 지원하지 않는 구버전 VISE에서는 진행 상황 유실을 막기 위해 강제로 종료하지 않습니다.

---

### 종료 배경 및 실시간 미리보기

NativeQuit은 활성화된 목록이 모두 나올 때까지 중복 없이 20종의 게임 배경을 순환하거나, 하나의 고정 배경을 지정할 수 있습니다. 설정에서 배경에 커서를 올리면 로컬 게임 파일에서 직접 디코딩한 실시간 미리보기가 표시되며, 이 저장소에는 게임 텍스처가 포함되어 있지 않습니다.

1. 철조망 울타리 (핑크)
2. 야자수 (핑크)
3. 하이힐과 지폐 (핑크)
4. 수영장과 플라밍고 튜브 (블루)
5. 하이힐과 마티니 (블루)
6. 플라밍고 한 쌍 (블루)
7. 럭셔리 요트
8. 슈퍼카
9. 도시 스카이라인
10. 해변 파라솔
11. 위에서 본 해변
12. 수상 비행기
13. 아르데코 호텔
14. 마티니와 선글라스
15. 권총과 탄환
16. 습지 갈대
17. 야자수 (퍼플)
18. 야자수 숲 (퍼플)
19. 야자수 잎
20. 수영장 사다리 (블루)

---

### 입력, 언어 및 종료 처리

- **모든 입력 장치 지원.** Xbox, PlayStation, Nintendo Switch 컨트롤러와 키보드, 마우스를 동시에 지원하며 입력에 맞는 버튼 아이콘을 표시합니다.
- **깔끔한 종료.** Alt+F4처럼 백그라운드 프로세스를 남기지 않고 종료하며, Frame Generation 오버레이와 함께 작동합니다. 전체 화면 알림이 꺼져 있거나 지원되지 않으면 자체 패널로 전환됩니다.
- **13개 언어.** 게임 언어를 자동으로 따르거나 수동으로 선택할 수 있습니다: 영어, 프랑스어, 독일어, 이탈리아어, 스페인어, 포르투갈어, 폴란드어, 러시아어, 한국어, 일본어, 중국어 간체, 중국어 번체, 튀르키예어.
- **업데이트 알림.** 새 NativeQuit 또는 VISE 버전이 출시되었을 때 시작 시 알림을 선택적으로 표시합니다.

## 게임 내 설정

VISE `v1.2.2+`에서는 일시 정지 메뉴 > VISE Plugins > Native Quit 아래 3개 탭에서 모든 옵션을 설정할 수 있습니다. 변경 사항은 즉시 적용되며 `NativeQuit.ini`에 저장됩니다.

| 탭 | 옵션 |
| :--- | :--- |
| 종료 및 알림 | 종료 전 저장, 확인 건너뛰기, 네이티브 전체 화면 알림, 무작위 알림 배경, 알림 배경 |
| 배경 | 커서를 올렸을 때 실시간 미리보기 카드와 함께 20개 배경을 무작위 순환 목록에 개별 포함 또는 제외 |
| 옵션 | 언어, 업데이트 확인, 구버전 VISE 경고 |

> [!NOTE]
> `NativeQuit.ini`를 직접 수정해도 게임 실행 중 즉시 다시 불러옵니다. 모든 설정 키는 [NativeQuit.ini.example](../../NativeQuit.ini.example)에 정리되어 있으며, 로그는 플러그인 옆 `NativeQuit.log`에 기록됩니다.

## 릴리스

전체 변경 이력은 [CHANGELOG.md](../../CHANGELOG.md)에서 확인하세요.

## 소스에서 빌드 ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

[`rust-toolchain.toml`](../../rust-toolchain.toml)에 지정된 [Rust](https://www.rust-lang.org/)가 필요합니다.

```powershell
git clone https://github.com/0xAuro/NativeQuit.git
cd NativeQuit
cargo build --release --locked
```

`target\release\NativeQuit.dll`의 이름을 `NativeQuit.asi`로 바꾸고 `NativeQuit.ini.example`을 `NativeQuit.ini`로 복사한 뒤 두 파일을 `plugins/`에 넣습니다.

## 크레딧

NativeQuit은 다음 오픈 소스 프로젝트를 기반으로 제작되었습니다:

- NativeQuit 개발, 일시 정지 메뉴 UI 및 현지화: [@0xAuro](https://github.com/0xAuro)
- [VISE](https://github.com/letilav0/VISE) (MIT) — 호스트 플러그인 로더 및 GameUI 페이지 API ([THIRD-PARTY.txt](../../THIRD-PARTY.txt) 참고)
- [bcpack-rs](https://github.com/Ahmet-Dedeler/bcpack-rs) (Ahmet Dedeler, MIT OR Apache-2.0) — 런타임 Gfx10 디타일링 및 BC7/BC1 텍스처 미리보기 디코딩 ([THIRD-PARTY.txt](../../THIRD-PARTY.txt) 참고)
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Public Domain), [@thyaguster](https://github.com/thyaguster) (MIT) 변환본 — 컨트롤러 및 키보드 아이콘

## 라이선스

GPL-3.0-or-later. 게임 권리 보유자와 무관합니다. 이 저장소에는 게임 파일, 에셋, 세이브 파일 또는 독점 SDK 바이너리가 포함되어 있지 않습니다. 자세한 내용은 [LICENSE](../../LICENSE)를 참고하세요.
