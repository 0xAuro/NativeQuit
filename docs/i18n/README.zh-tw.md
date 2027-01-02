<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeQuit/refs/heads/main/assets/icon.png" alt="NativeQuit 圖示" width="100">
</p>

<h1 align="center">NativeQuit</h1>

<p align="center">
  獨立的 <a href="https://github.com/letilav0/VISE">VISE</a> 外掛，在暫停選單中加入<strong>結束遊戲</strong>按鈕，支援儲存並結束、20 張附帶即時預覽的結束背景、自適應控制器按鍵圖示以及 13 種語言。所有選項皆可在暫停選單中即時生效。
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
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <strong>繁體中文</strong> | <a href="README.tr.md">Türkçe</a>
</p>

## 安裝

需要 Windows 10 或 11 x64，建議使用 [VISE](https://github.com/letilav0/VISE) `v1.2.2+`，最低需求為支援 ABI 1.10 以上的 `v1.1.0+`。

1. 從 [Releases](https://github.com/0xAuro/NativeQuit/releases) 下載 `NativeQuit-vX.Y.Z.zip`。
2. 將 `NativeQuit.asi` 與 `NativeQuit.ini` 解壓縮到 `plugins/` 資料夾。
3. 啟動遊戲並在暫停選單中選擇**結束遊戲**，或開啟暫停選單 → VISE Plugins → Native Quit 即時自訂背景與選項。

## 功能

### 儲存並結束

選擇**結束遊戲**後會開啟遊戲原生全螢幕結束提示，提供**儲存並結束**、**不儲存直接結束**與**取消**三個按鈕。

- **經過驗證的自動儲存。** **儲存並結束**會觸發自動儲存，並等待 VISE 確認存檔寫入完成後才關閉遊戲。若任務期間無法儲存，遊戲會保持開啟並通知你。
- **未儲存結束確認。** 選擇**不儲存直接結束**會壓暗結束畫面，顯示簡潔的**是** / **否**再次確認。你也可以關閉**結束前儲存**改回經典提示，或開啟**略過結束確認**直接關閉遊戲。

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/pause-menu-entry.png" alt="遊戲暫停選單中的結束遊戲項目" width="100%"><br>
      <sub><b>暫停選單項目。</b> 直接在暫停選單中加入「結束遊戲」，在較舊版本 VISE 中則位於 VISE Plugins 內。</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/confirm-modal.jpg" alt="包含儲存並結束、不儲存直接結束與取消按鈕的全螢幕結束畫面" width="100%"><br>
      <sub><b>全螢幕儲存並結束。</b> 在遊戲原生提示畫面上儲存後關閉、不儲存結束或取消。</sub>
    </td>
  </tr>
</table>
</div>

<p align="center">
  <img src="../../assets/quit-without-saving-confirm.jpg" alt="壓暗後的結束提示畫面與底部不儲存直接結束確認列" width="100%"><br>
  <sub><b>未儲存結束確認。</b> 選擇「不儲存直接結束」會壓暗畫面並進入二次確認，同時即時顯示控制器或鍵盤按鍵提示。</sub>
</p>

> [!IMPORTANT]
> 「儲存並結束」會等待 VISE 確認自動存檔寫入完成後才關閉遊戲。在不支援存檔寫入追蹤的舊版 VISE 上，為避免進度遺失，「儲存並結束」會拒絕直接結束。

---

### 結束背景與即時預覽

NativeQuit 會在 20 張遊戲背景之間輪換，在本輪啟用清單播完前不會重複，也能固定為單張靜態背景。在設定中將游標移到任何背景上都會顯示從本機遊戲檔案即時解碼的預覽圖；本儲存庫不包含任何遊戲材質檔案。

1. 鐵絲網圍欄（粉色）
2. 棕櫚樹（粉色）
3. 高跟鞋與鈔票（粉色）
4. 泳池與紅鶴浮圈（藍色）
5. 高跟鞋與馬丁尼（藍色）
6. 雙紅鶴（藍色）
7. 豪華遊艇
8. 超級跑車
9. 城市天際線
10. 沙灘陽傘
11. 俯瞰沙灘
12. 水上飛機
13. 裝飾藝術飯店
14. 馬丁尼與墨鏡
15. 手槍與子彈
16. 濕地蘆葦
17. 棕櫚樹（紫色）
18. 棕櫚樹林（紫色）
19. 棕櫚葉
20. 泳池扶梯（藍色）

---

### 輸入、語言與結束機制

- **支援各種輸入裝置。** 同時支援 Xbox、PlayStation、Nintendo Switch 控制器與鍵盤滑鼠，並顯示對應的按鍵圖示。
- **乾淨結束。** 如同 Alt+F4 一般關閉遊戲而不會殘留卡住的背景處理程序，相容畫格生成（Frame Generation）覆蓋層；若全螢幕提示關閉或無法使用，則會改用自繪面板。
- **13 種語言。** 自動跟隨遊戲語言，也可手動挑選：英語、法語、德語、義大利語、西班牙語、葡萄牙語、波蘭語、俄語、韓語、日語、簡體中文、繁體中文與土耳其語。
- **更新提醒。** 可選於啟動時在 NativeQuit 或 VISE 推出新版本時顯示通知。

## 遊戲內設定

在 VISE `v1.2.2+` 上，所有選項皆收錄在暫停選單 → VISE Plugins → Native Quit 的 3 個分頁中。變更會立即生效並儲存至 `NativeQuit.ini`。

| 分頁 | 選項 |
| :--- | :--- |
| 結束與提示 | 結束前儲存、略過結束確認、原生全螢幕提示、隨機提示背景、提示畫面背景 |
| 背景 | 逐一開啟或排除 20 張已命名背景是否加入隨機輪換，游標停駐時顯示即時預覽卡片 |
| 選項 | 語言、檢查更新、VISE 過舊警告 |

> [!NOTE]
> 在遊戲執行期間手動編輯 `NativeQuit.ini` 也會即時重新載入。所有設定鍵皆列於 [NativeQuit.ini.example](../../NativeQuit.ini.example)，記錄檔會寫入外掛旁的 `NativeQuit.log`。

## 版本發布

完整版本歷程請見 [CHANGELOG.md](../../CHANGELOG.md)。

## 從原始碼建置 ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

需要依據 [`rust-toolchain.toml`](../../rust-toolchain.toml) 安裝 [Rust](https://www.rust-lang.org/)。

```powershell
git clone https://github.com/0xAuro/NativeQuit.git
cd NativeQuit
cargo build --release --locked
```

將 `target\release\NativeQuit.dll` 重新命名為 `NativeQuit.asi`，將 `NativeQuit.ini.example` 複製為 `NativeQuit.ini`，再將兩者放入 `plugins/`。

## 致謝

NativeQuit 建立於以下開源專案之上：

- NativeQuit 開發、暫停選單介面與多語系在地化：[@0xAuro](https://github.com/0xAuro)。
- [VISE](https://github.com/letilav0/VISE)（MIT）提供主機外掛載入器與 GameUI 頁面 API（見 [THIRD-PARTY.txt](../../THIRD-PARTY.txt)）。
- [bcpack-rs](https://github.com/Ahmet-Dedeler/bcpack-rs)（Ahmet Dedeler，MIT OR Apache-2.0）提供執行期 Gfx10 去平鋪與 BC7/BC1 材質預覽解碼（見 [THIRD-PARTY.txt](../../THIRD-PARTY.txt)）。
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts)（CC0 1.0 Public Domain），由 [@thyaguster](https://github.com/thyaguster)（MIT）改編，提供控制器與鍵盤圖示。

## 授權條款

GPL-3.0-or-later。與遊戲版權持有者無任何關聯。本儲存庫不包含任何遊戲檔案、資產、存檔或專有 SDK 二進位檔。詳見 [LICENSE](../../LICENSE)。
