# WuWa Mod Manager（鸣潮 Mod 管理器 v2）

基于 **Tauri v2（Rust + React + TypeScript + Tailwind CSS）** 构建的轻量级、跨平台鸣潮（Wuthering Waves / WWMI）Mod 管理工具。

## 核心特性
- **三栏联动本地管理**：按角色自动分组（支持 1.0–3.0+ 角色词典、伴生机兵 `:mecha` / 武器 `:weapon` 形态隔离、同角色单选互斥与一键冲突修复）、启发式预览图筛选、拖放本地压缩包导入与安全移至回收站卸载。
- **新角色自发现与持久化**：自动同步 GameBanana `Skins` 最新子分类并持久化新角色，支持自定义中文译名、识别别名与手动归类来源/风格。
- **WWMI 游戏内快捷键解析与在线改键**：自动解析 Mod `.ini` 中的 `[Key...]` 切换按键，支持全局已生效 Mod 按键速查（`Ctrl + K`）、撞键冲突检测及可视化按键录制写回 `.ini`（自动 `.bak` 备份）。
- **搭配预设方案（Presets）**：一键保存当前所有启用 Mod 组合，随时整套切换。
- **内置 Mod 市场与 8 线程断点续传**：对接 GameBanana API v11 官方精确分类接口（每页 50 条并发拉取）、支持多版本压缩包自选、原生异步 8 线程 Range 分片断点续传 + 多轮残片自动补齐。
- **灵活代理通道**：默认自动探测系统代理与本机常见代理端口（市场浏览与下载共用），自动对接本机 Clash / Mihomo 控制 API 切换节点，亦支持独立订阅隔离出口。
- **跨平台工程**：核心代码解耦 Windows / macOS / Linux，支持 GitHub Actions 三端自动构建与 Releases 分发。

## 本地开发
前置依赖：Node.js 20+、`pnpm`、Rust Stable（Windows 需 WebView2，Linux 需 `libwebkit2gtk-4.1-dev`）。

```bash
pnpm install
pnpm tauri dev
```

## 构建与发版
本地单文件构建：
```bash
pnpm tauri build --no-bundle
```

推送版本标签即可触发 GitHub Actions 三端自动打包并发布到 Releases：
```bash
git tag v2.1.0
git push origin v2.1.0
```
