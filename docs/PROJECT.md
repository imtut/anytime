# 随时问（Ask Anytime）

随时问是一个轻量级桌面悬浮 AI 助手小窗。指针停在屏幕指定角落超过设定延迟后，小窗会在该角附近平滑出现，内嵌手机比例的网页，用来登录预设 AI 站点或自定义网址并直接提问。

当前仓库基于 **Tauri 2 + React 19 + TypeScript + Vite** 构建，已完成双窗口架构、角落悬停检测、macOS 原生标题栏与动画、预设/自定义站点加载，以及本地设置持久化；**真正的不抢焦点面板（`NSPanel` / `WS_EX_NOACTIVATE`）、Windows 端动画与标题栏对等、以及全屏/调度台覆盖**仍在后续规划中，见 [FEATURES.md](FEATURES.md)。

## 窗口与架构

应用采用双窗口 + 系统托盘常驻架构：

- **设置窗口（`main`）**：承载 React 设置界面，默认尺寸 **390×591**（最小 **320×398**），启动时隐藏，点击关闭按钮仅隐藏窗口。可通过 macOS 菜单栏/托盘菜单或快捷键 `Cmd/Ctrl + ,` 唤出。
- **悬浮网页窗口（`feature`）**：默认尺寸 **390×591**（最小 **320×398**），开启 `always_on_top`、`skip_taskbar` 与初始 `focused(false)`，在 macOS 上设置 `ActivationPolicy::Accessory` 隐藏 Dock 图标。
- **macOS 原生标题栏控制**：通过 `objc2` 在悬浮窗标题栏右侧注入原生的 **后退、前进、固定（Pin）** 按钮，定时同步 WebView 历史栈状态。

## 唤出与隐藏

后端 `hover` 监控线程每 **40 毫秒**轮询一次鼠标全局坐标与所在显示器边界（macOS 使用 `CoreGraphics`，Windows 使用 `user32`），支持多显示器：

| 触发角配置 | 屏幕位置 |
| --- | --- |
| `top-left` | 左上 |
| `top-right` | 右上（默认） |
| `bottom-left` | 左下 |
| `bottom-right` | 右下 |

- **热区范围**：角落 **36pt** 正方形区域。
- **悬停延迟**：可配置 `0–5000` 毫秒，默认 **300 毫秒**；未满延迟离开热区则不触发。
- **自动隐藏**：指针同时离开热区与悬浮窗 **700 毫秒**后自动收起；若开启标题栏「固定（Pin）」，则保持常驻。
- **显隐动画（macOS）**：支持 12 种基于 `NSAnimationContext` 的动画样式（默认 `fade-slide`），并通过自增 `generation` 防止快速进出热区时动画回调冲突。

## 网页与登录

悬浮窗内嵌独立 WebView，登录态保存在应用自身的 WebView 数据目录中，重启后保留。切换站点后立即通过 `window.navigate` 跳转。

### 预设站点

| id | 名称 | 默认地址 |
| --- | --- | --- |
| `dubber` | 豆包 | `https://www.doubao.com` |
| `deepseek` | DeepSeek | `https://chat.deepseek.com` |
| `qwen` | 通义千问 | `https://chat.qwen.ai` |
| `gemini` | Gemini | `https://gemini.google.com` |
| `chatgpt` | ChatGPT | `https://chatgpt.com`（默认） |

同时支持添加多条**自定义网址**（需以 `http://` 或 `https://` 开头）。

## 设置持久化

- 设置内容包含：触发角、悬停延迟（毫秒）、动画样式、当前选中站点及自定义网址列表。
- 修改后自动防抖保存至系统应用配置目录的 `settings.json`，并实时同步到悬停监控线程与 WebView。

## 平台覆盖（待完成）

- **不抢焦点面板**：当前仅设置 `focused(false)`，尚未升级为 macOS `NSPanel`（`NonactivatingPanel`）或 Windows `WS_EX_NOACTIVATE`。
- **Windows 全屏覆盖（阶段 6）**：盖住全屏独占应用及其它置顶窗口，尚未实现。
- **macOS 调度台覆盖（阶段 7）**：Mission Control 展开时保持小窗可见，尚未实现。

## 技术栈

- **桌面框架**：Tauri 2（`app.askanytime`，产品名「随时问」）
- **后端**：Rust（`src-tauri`），macOS 端使用 `objc2` / `objc2-app-kit` 实现原生标题栏按钮与窗口动画
- **前端**：React 19、TypeScript、Vite

桌面壳需要本机安装 Rust 后执行 `npm run tauri dev`；仅预览设置界面可执行 `npm run dev`。
