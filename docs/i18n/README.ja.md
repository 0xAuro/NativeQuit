<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeQuit/refs/heads/main/assets/icon.png" alt="NativeQuit ロゴ" width="100">
</p>

<h1 align="center">NativeQuit</h1>

<p align="center">
  ポーズメニューに<strong>ゲームを終了</strong>ボタンを追加するスタンドアロン <a href="https://github.com/letilav0/VISE">VISE</a> プラグインです。セーブして終了、ライブプレビュー付きの20種類の終了背景、自動切替コントローラーアイコン、13言語に対応し、すべての設定をポーズメニューからリアルタイムに変更できます。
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
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <strong>日本語</strong> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## インストール

Windows 10 または 11 x64 と、[VISE](https://github.com/letilav0/VISE) `v1.2.2+`（推奨）、または ABI 1.10 以降を備えた `v1.1.0+`（最小要件）が必要です。

1. [Releases](https://github.com/0xAuro/NativeQuit/releases) から `NativeQuit-vX.Y.Z.zip` をダウンロードします。
2. `NativeQuit.asi` と `NativeQuit.ini` を `plugins/` フォルダに展開します。
3. ゲームを起動し、ポーズメニューから **ゲームを終了** を選択するか、ポーズメニュー → VISE Plugins → Native Quit を開いて背景やオプションをリアルタイムにカスタマイズします。

## 機能

### セーブして終了

**ゲームを終了** を選ぶと、**セーブして終了**、**セーブせずに終了**、**キャンセル** を備えたゲームの全画面終了確認が開きます。

- **検証付きオートセーブ。** **セーブして終了** はオートセーブを実行し、VISE が書き込み完了を確認するまで待ってからゲームを閉じます。ミッション中などでセーブできない場合は、ゲームを閉じずに通知します。
- **未セーブ終了の確認。** **セーブせずに終了** を選ぶと終了画面が暗くなり、**はい** / **いいえ** の再確認が表示されます。**終了前にセーブ** をオフにして従来の確認画面にしたり、**確認画面をスキップ** をオンにして即座に終了したりすることもできます。

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/pause-menu-entry.png" alt="ゲーム内ポーズメニューのゲームを終了項目" width="100%"><br>
      <sub><b>ポーズメニュー項目。</b> ポーズメニューに直接「ゲームを終了」を追加します。古い VISE ビルドでは VISE Plugins 内に表示されます。</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/confirm-modal.jpg" alt="セーブして終了、セーブせずに終了、キャンセルを備えた全画面終了確認" width="100%"><br>
      <sub><b>全画面のセーブして終了。</b> ゲームの警告画面上でセーブしてから終了、セーブせずに終了、またはキャンセルできます。</sub>
    </td>
  </tr>
</table>
</div>

<p align="center">
  <img src="../../assets/quit-without-saving-confirm.jpg" alt="下部にセーブせずに終了の確認バーが表示された暗転終了画面" width="100%"><br>
  <sub><b>未セーブ終了の再確認。</b> 「セーブせずに終了」を選ぶと画面が暗くなり、コントローラーやキーボードのリアルタイム表示付きで再確認されます。</sub>
</p>

> [!IMPORTANT]
> 「セーブして終了」はゲームを閉じる前に VISE によるオートセーブ書き込み完了の確認を待ちます。セーブ書き込み追跡に対応していない古い VISE ビルドでは、未保存の進行状況が失われるのを防ぐため終了を中止します。

---

### 終了背景とライブプレビュー

NativeQuit は有効な候補を一巡するまで重複なしで20種類のゲーム背景をローテーション表示するか、1つの固定背景を指定できます。設定画面で背景にカーソルを合わせるとローカルのゲームファイルからリアルタイムにデコードしたプレビューが表示され、このリポジトリにはゲームテクスチャを一切含みません。

1. 有刺鉄線フェンス（ピンク）
2. ヤシの木（ピンク）
3. ヒールと札束（ピンク）
4. プールとフラミンゴ浮き輪（ブルー）
5. ヒールとマティーニ（ブルー）
6. フラミンゴ（ブルー）
7. ラグジュアリーヨット
8. スーパーカー
9. 都市のスカイライン
10. ビーチパラソル
11. 真上から見たビーチ
12. 水上飛行機
13. アールデコ・ホテル
14. マティーニとサングラス
15. ハンドガンと弾丸
16. 湿地のススキ
17. ヤシの木（パープル）
18. ヤシ並木（パープル）
19. ヤシの葉
20. プールのはしご（ブルー）

---

### 入力・言語・終了処理

- **あらゆる入力に対応。** Xbox、PlayStation、Nintendo Switch コントローラー、キーボード、マウスに同時対応し、操作に合わせたボタンアイコンを表示します。
- **クリーンな終了。** Alt+F4 のようにバックグラウンドプロセスを残さず終了し、Frame Generation オーバーレイにも対応します。全画面アラートが無効または利用できない場合は描画パネルにフォールバックします。
- **13言語に対応。** ゲーム言語に自動追従するか、手動で選択できます：英語、フランス語、ドイツ語、イタリア語、スペイン語、ポルトガル語、ポーランド語、ロシア語、韓国語、日本語、簡体字中国語、繁体字中国語、トルコ語。
- **更新通知。** NativeQuit または VISE の新しいリリースがある場合に、起動時に任意で通知を表示します。

## ゲーム内設定

VISE `v1.2.2+` では、ポーズメニュー → VISE Plugins → Native Quit 内の3つのタブですべてのオプションを設定できます。変更は即座に反映され、`NativeQuit.ini` に保存されます。

| タブ | オプション |
| :--- | :--- |
| 終了と警告画面 | 終了前にセーブ、確認画面をスキップ、ネイティブ全画面アラート、背景をランダム表示、警告画面の背景 |
| 背景 | 20種類の名称付き背景それぞれをランダム候補に含めるか個別に切り替え（カーソル合わせでライブプレビュー表示） |
| オプション | 言語、アップデートを確認、古い VISE を警告 |

> [!NOTE]
> `NativeQuit.ini` を手動で編集した場合もゲーム実行中にホットリロードされます。すべてのキーは [NativeQuit.ini.example](../../NativeQuit.ini.example) に記載されています。ログはプラグインと同じ場所の `NativeQuit.log` に出力されます。

## リリース

完全な更新履歴は [CHANGELOG.md](../../CHANGELOG.md) をご覧ください。

## ソースからビルド ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

[`rust-toolchain.toml`](../../rust-toolchain.toml) で指定された [Rust](https://www.rust-lang.org/) が必要です。

```powershell
git clone https://github.com/0xAuro/NativeQuit.git
cd NativeQuit
cargo build --release --locked
```

`target\release\NativeQuit.dll` を `NativeQuit.asi` にリネームし、`NativeQuit.ini.example` を `NativeQuit.ini` にコピーして、両方を `plugins/` に配置してください。

## クレジット

NativeQuit は以下のオープンソースプロジェクトを活用しています：

- NativeQuit の開発、ポーズメニュー UI、ローカライズ：[@0xAuro](https://github.com/0xAuro)
- [VISE](https://github.com/letilav0/VISE)（MIT）— ホストプラグインローダーおよび GameUI ページ API（[THIRD-PARTY.txt](../../THIRD-PARTY.txt) 参照）
- [bcpack-rs](https://github.com/Ahmet-Dedeler/bcpack-rs)（Ahmet Dedeler、MIT OR Apache-2.0）— 実行時 Gfx10 デタイリングおよび BC7/BC1 テクスチャプレビューのデコード（[THIRD-PARTY.txt](../../THIRD-PARTY.txt) 参照）
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts)（CC0 1.0 Public Domain）、[@thyaguster](https://github.com/thyaguster)（MIT）による移植 — コントローラーおよびキーボードアイコン

## ライセンス

GPL-3.0-or-later。ゲームの権利保有者とは無関係です。このリポジトリにはゲームファイル、アセット、セーブデータ、およびプロプライエタリな SDK バイナリは含まれていません。詳細は [LICENSE](../../LICENSE) を参照してください。
