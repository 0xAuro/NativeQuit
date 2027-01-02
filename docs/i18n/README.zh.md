<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeQuit/refs/heads/main/assets/icon.png" alt="NativeQuit 图标" width="100">
</p>

<h1 align="center">NativeQuit</h1>

<p align="center">
  独立的 <a href="https://github.com/letilav0/VISE">VISE</a> 插件，在暂停菜单中添加<strong>退出游戏</strong>按钮，支持保存并退出、20 张带实时预览的退出背景、自适应手柄按键图标以及 13 种语言。所有选项均可在暂停菜单中实时生效。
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
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <strong>简体中文</strong> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## 安装

需要 Windows 10 或 11 x64，推荐使用 [VISE](https://github.com/letilav0/VISE) `v1.2.2+`，最低需要支持 ABI 1.10 及以上的 `v1.1.0+`。

1. 从 [Releases](https://github.com/0xAuro/NativeQuit/releases) 下载 `NativeQuit-vX.Y.Z.zip`。
2. 将 `NativeQuit.asi` 和 `NativeQuit.ini` 解压到 `plugins/` 文件夹。
3. 启动游戏，在暂停菜单中选择**退出游戏**，或打开暂停菜单 → VISE Plugins → Native Quit 实时自定义背景与选项。

## 功能

### 保存并退出

选择**退出游戏**后会打开游戏原生全屏退出提示，提供**保存并退出**、**不保存直接退出**与**取消**三个选项。

- **经过校验的自动保存。** **保存并退出**会触发自动保存，并在 VISE 确认存档写入完成后再关闭游戏。若任务期间无法保存，游戏会保持运行并给出提示。
- **未保存退出二次确认。** 选择**不保存直接退出**会压暗退出界面并弹出快捷的**是** / **否**确认。也可以关闭**退出前保存**切回经典提示，或开启**跳过退出确认**直接退出。

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/pause-menu-entry.png" alt="游戏暂停菜单中的退出游戏入口" width="100%"><br>
      <sub><b>暂停菜单入口。</b> 直接在暂停菜单中加入“退出游戏”，在较旧版本 VISE 中则位于 VISE Plugins 内。</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/confirm-modal.jpg" alt="包含保存并退出、不保存直接退出和取消按钮的全屏退出界面" width="100%"><br>
      <sub><b>全屏保存并退出。</b> 在游戏原生提示界面上保存后关闭、不保存退出或取消。</sub>
    </td>
  </tr>
</table>
</div>

<p align="center">
  <img src="../../assets/quit-without-saving-confirm.jpg" alt="压暗后的退出提示界面及底部不保存直接退出确认栏" width="100%"><br>
  <sub><b>未保存退出确认。</b> 选择“不保存直接退出”后画面会变暗并弹出二次确认，同时实时显示手柄或键盘按键提示。</sub>
</p>

> [!IMPORTANT]
> “保存并退出”会等待 VISE 确认自动存档写入完成后才关闭游戏。在不支持存档写入追踪的旧版 VISE 上，为避免进度丢失，“保存并退出”会拒绝直接关闭游戏。

---

### 退出背景与实时预览

NativeQuit 会在 20 张游戏背景间轮换，在本轮启用列表播放完毕前不会重复，也可以固定为单张静态背景。在设置中将光标移到任意背景上即可查看从本地游戏文件实时解码的预览图；本仓库不包含任何游戏纹理文件。

1. 铁丝网围栏（粉色）
2. 棕榈树（粉色）
3. 高跟鞋与钞票（粉色）
4. 泳池与火烈鸟浮圈（蓝色）
5. 高跟鞋与马提尼（蓝色）
6. 双火烈鸟（蓝色）
7. 豪华游艇
8. 超级跑车
9. 城市天际线
10. 沙滩遮阳伞
11. 俯瞰沙滩
12. 水上飞机
13. 装饰艺术酒店
14. 马提尼与墨镜
15. 手枪与子弹
16. 湿地芦苇
17. 棕榈树（紫色）
18. 棕榈树林（紫色）
19. 棕榈叶
20. 泳池扶梯（蓝色）

---

### 输入、语言与退出机制

- **全设备输入。** 同时支持 Xbox、PlayStation、Nintendo Switch 手柄以及键盘和鼠标，并自动切换对应的按键图标。
- **干净退出。** 像 Alt+F4 一样直接关闭游戏，不会留下卡死的后台进程，兼容帧生成（Frame Generation）浮层；当全屏提示关闭或不可用时会自动回退到自绘面板。
- **13 种语言。** 自动跟随游戏语言，也可手动指定：英语、法语、德语、意大利语、西班牙语、葡萄牙语、波兰语、俄语、韩语、日语、简体中文、繁体中文和土耳其语。
- **更新提醒。** 可选在启动时检测 NativeQuit 或 VISE 是否有新版本并给出提示。

## 游戏内设置

在 VISE `v1.2.2+` 中，所有选项都位于暂停菜单 → VISE Plugins → Native Quit 下的 3 个标签页中。修改后立即生效并自动保存到 `NativeQuit.ini`。

| 标签页 | 选项 |
| :--- | :--- |
| 退出与提示 | 退出前保存、跳过退出确认、原生全屏提示、随机提示背景、提示界面背景 |
| 背景 | 逐一开启或排除 20 张已命名背景是否参与随机轮换，悬停时显示实时预览卡片 |
| 选项 | 语言、检查更新、VISE 过旧警告 |

> [!NOTE]
> 在游戏运行期间手动编辑 `NativeQuit.ini` 也会热重载生效。所有配置项均列于 [NativeQuit.ini.example](../../NativeQuit.ini.example)，日志输出至插件同目录下的 `NativeQuit.log`。

## 发布记录

完整版本变更历史请查看 [CHANGELOG.md](../../CHANGELOG.md)。

## 从源码构建 ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

需要通过 [`rust-toolchain.toml`](../../rust-toolchain.toml) 指定的 [Rust](https://www.rust-lang.org/) 工具链。

```powershell
git clone https://github.com/0xAuro/NativeQuit.git
cd NativeQuit
cargo build --release --locked
```

将 `target\release\NativeQuit.dll` 重命名为 `NativeQuit.asi`，将 `NativeQuit.ini.example` 复制为 `NativeQuit.ini`，然后把这两个文件放入 `plugins/`。

## 致谢

NativeQuit 基于以下开源项目构建：

- NativeQuit 开发、暂停菜单界面与多语言本地化：[@0xAuro](https://github.com/0xAuro)。
- [VISE](https://github.com/letilav0/VISE)（MIT）提供宿主插件加载器与 GameUI 页面 API（见 [THIRD-PARTY.txt](../../THIRD-PARTY.txt)）。
- [bcpack-rs](https://github.com/Ahmet-Dedeler/bcpack-rs)（Ahmet Dedeler，MIT OR Apache-2.0）提供运行时 Gfx10 去平铺与 BC7/BC1 纹理预览解码（见 [THIRD-PARTY.txt](../../THIRD-PARTY.txt)）。
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts)（CC0 1.0 Public Domain），经 [@thyaguster](https://github.com/thyaguster)（MIT）适配，提供手柄与键盘图标。

## 许可证

GPL-3.0-or-later。与游戏版权方无任何关联。本仓库不包含任何游戏文件、资源、存档或专有 SDK 二进制文件。详情见 [LICENSE](../../LICENSE)。
