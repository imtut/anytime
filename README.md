# Anytime（随时问）

一个轻巧的桌面角落悬浮网页小窗。把鼠标停在屏幕任意角落，即可在手边快速呼出你需要的任何网页——可以是在线便签、文档、待办清单、看板、播放器，或是内置的几个常用 AI 网页预设；移开鼠标后自动收起，不打断当前工作流。

基于 **Tauri 2 + React + TypeScript + Rust** 构建，支持 macOS 与 Windows。

![Anytime（随时问）主视觉](docs/assets/hero.webp)

## 官网与下载

- **项目主页**：[tut.wang/apps/anytime](https://tut.wang/apps/anytime)
- **最新版本下载**：[GitHub Releases](https://github.com/imtut/anytime/releases/latest)（提供 Windows x64 与 macOS Apple Silicon 安装包）

> **macOS 首次打开提示**：当前安装包暂未进行 Apple 签名与公证。将 `随时问.app` 拖入「应用程序」后，若提示「无法验证开发者」或「已损坏」，可在终端执行 `xattr -cr "/Applications/随时问.app"`，或在「系统设置 → 隐私与安全性」中点击「仍要打开」。

## 特性

### 角落悬停、原生控制与 12 种动效

![Anytime 核心交互](docs/assets/interaction.webp)

- **角落悬停唤出**：支持屏幕四个角落（左上、右上、左下、右下）与多显示器热区触发，可自定义悬停延迟（`0–5000ms`），离开后自动隐藏。
- **窗口控制与固定**：macOS 与 Windows 10/11 原生风格标题栏，支持一键固定（Pin）常驻置顶，以及网页内前进/后退导航。
- **12 种显隐动画**：支持淡入滑动、从角落滑入、缩放弹出、顶部落下、角落绽放、神奇效果等 12 种过渡动效（含无动画秒开），并自动适配系统深浅色外观。

### 任意网页自由配置，万物皆可浮窗

![Anytime 万物皆可浮窗](docs/assets/scenarios.webp)

- **任意网页自由配置**：不限制用途，可添加任意 `http://` / `https://` 网址与备注名称，自动获取站点图标，并在独立 WebView 中持久化保存登录状态。
- **常用 AI 开箱即用**：内置 DeepSeek（默认）、豆包、通义千问、Gemini、ChatGPT 预设，即装即用。
- **轻量常驻托盘**：通过系统菜单栏 / 托盘随时打开设置或呼出小窗（支持 `Cmd/Ctrl + ,`），内置首次使用引导，设置修改自动保存并实时生效。

## 本地开发

环境要求：
- Node.js 18+
- Rust 工具链（见 [Tauri 环境准备](https://tauri.app/start/prerequisites/)）

```sh
npm install
npm run tauri dev
```

如果只预览设置界面（不启动桌面壳）：

```sh
npm run dev
```

## 项目文档

- [产品与架构说明](docs/PROJECT.md)
- [功能分期与进度](docs/FEATURES.md)

## License

[MIT](./LICENSE)
