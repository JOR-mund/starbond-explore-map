# 星原探索地图 2.0 · Starbond Atlas

> 面向《蓝色星原：旅谣》Windows x64 平台的现代化开源探索地图与奇波收集桌面伴侣。
> 基于 **Tauri v2 + Rust 多 Crate 原生后端 + React 19 / TypeScript + Tailwind CSS v4 + 高 DPI Canvas 地图引擎 + SQLite (WAL)** 完整重构。

---

## 核心特性

### 1. 智能 L 型嵌套工作台与多桌面形态
- **L 型自动嵌套停靠（默认）**：基于 Win32 `SetWindowRgn` 物理 L 型镂空 + 双向 Z 序紧贴 + 双向最小化/还原联动（零跨进程 `SetParent`、零强制置顶 `HWND_TOPMOST`）。启动后自动检测并嵌套 16:9 游戏窗口至右下空腔，同时自动开启 90ms 实时小地图定位与默认特写视野（`1.52×`），左半部纯地图 100% 零遮挡、顶部横向功能栏与常驻实景图一目了然。
- **展开全幅大地图模式**：一键展开满幅大地图指挥探索，适合双屏或全图路线规划。
- **悬浮 HUD 模式（兼容无边框全屏）**：独立透明、鼠标穿透的小型悬浮指引窗显示当前子区、最近目标实景缩略图、距离与地标提示；随时按 `Alt + M` 瞬间呼出/收起大地图工作台。

### 2. 星穹琉璃 UI 与双色主题
- **星穹暗夜（Astral Dark）** 与 **晴空图志（Daylight Atlas）** 双主题一键切换。
- **三图完整资产内置（版本 `3217420`）**：
  - **夏露露村**（`tc-200000`）：1,588 点位 · 2 张实景配图
  - **新芽山谷**（`tc-100000`）：12,704 点位 · 5 大子区 · 299 张实景配图
  - **弗利斯城邦**（`tc-101000`）：12,847 点位 · 4 大子区 · **350 张实景配图**（2.0 全新完整纳入）
  - 合计 **27,139 处地图点位**、**651 张实景地标照片** 与 **215 种星临奇波立绘头像**。
- 右侧上下文详情卡支持高清实景预览、点击灯箱全屏放大、地标文字指引、空中奇遇标记、自定义本地配图、以及一键导入 Wiki 官方 JSON 备份（`azpr-public-map-progress/1`）。

### 3. 原生 Rust 视觉定位、自动完成与奇波图鉴同步
- **90ms 实时小地图视觉定位**：支持 PrintWindow 零遮挡捕获、1080p 归一化、小地图亮环自适应裁切、Rayon 多核并行的双通道全图绝对定位与加载页防误判。
- **奇遇自动识别完成 + 误标一键恢复**：3 次目击 + 2 秒消失防抖验证、挑战完成绿勾检测、可撤销队列与自动完成恢复面板。
- **零反射原生 WinRT 中文 OCR + 全自动图鉴扫描**：直接调用 `Windows.Media.Ocr.OcrEngine` 扫描「星临图志」、自动补扫漏项、3 帧 UID 核实、250ms 野外星结奖励实时监听，随时按住 `F8` 安全急停。
- **SQLite (WAL) 事务存储**：单文件轻量数据库，彻底替代分散 JSON 读写，避免断电或并发导致存档损坏。

---

## 工程目录结构

```text
├── assets/profiles/                 # 版本资产配置文件（如 cn-pc-3217420.json）
├── tools/asset-packer/pack.mjs      # 离线三图资产与实景照片打包管线
├── src/                             # React 19 + TypeScript + Tailwind v4 前端
│   ├── app/                         # 主工作台入口与独立透明 HUD 入口
│   ├── components/                  # 地图画布、奇遇、奇波图鉴、扫描控制台、校准面板
│   ├── stores/                      # Zustand 状态管理与纯函数选择器（含 Vitest 单测）
│   ├── lib/ipc.ts                   # Tauri IPC 桥接与浏览器离线预览回退层
│   └── styles/globals.css           # Astral Dark / Daylight Atlas 设计令牌
├── src-tauri/                       # Tauri v2 + Rust 多 Crate 工作空间
│   ├── src/                         # Tauri 命令路由、窗口管理、事件总线与远程瓦片缓存
│   ├── resources/assets-3217420/    # 离线打包生成的运行时资产（不重复编入 EXE）
│   └── crates/
│       ├── starbond-domain/         # 核心领域模型、多边形计算与星结优先级仲裁
│       ├── starbond-storage/        # SQLite (WAL) 多账号与撤销日志持久化
│       ├── starbond-vision/         # 模板匹配、光流追踪、地标校准、绿勾与消失防抖
│       ├── starbond-win32/          # 窗口枚举、并排停靠、虚拟桌面与安全 SendInput
│       ├── starbond-capture/        # PrintWindow 抓屏、小地图环定位与加载页检测
│       ├── starbond-ocr/            # 原生 WinRT 中文 OCR 与游戏界面/图鉴解析器
│       └── starbond-automation/     # 追踪引擎、实时奖励监听与自动图鉴扫描编排
└── docs/architecture.md             # 详细架构设计说明
```

---

## 环境要求与开发命令

### 环境准备
- **Windows 10 / 11 (x64)**（内置 Microsoft Edge WebView2 Runtime）
- **Node.js 20+**
- **Rust Stable Toolchain** (`x86_64-pc-windows-msvc`) + Visual Studio Build Tools (C++ Desktop / Windows SDK)

### 准备地图资源

仓库提供源码和资产打包脚本。完整地图、奇遇配图和 Windows 发布包需要另行准备。重新打包前，请在 PowerShell 将 STARBOND_SOURCE_DIR 指向你有权使用的本地资源根目录。该目录应包含 地图数据/3217420 和 奇遇地点资料。

~~~powershell
$env:STARBOND_SOURCE_DIR = 'D:\path\to\map-source'
npm run pack-assets
~~~

前端可以直接以模拟数据启动。打包 Windows 桌面端前需先生成地图资源。

### 常用命令

```bash
# 1. 安装前端依赖
npm ci

# 2. 需要完整地图或构建 Windows 包时，先按上节准备并打包离线资产
npm run pack-assets

# 3. 启动纯前端浏览器预览
npm run dev

# 4. 启动完整 Tauri 2.0 Windows 桌面端开发调试
npm run tauri dev

# 5. 运行前后端全部单元测试
npm test
cargo test --manifest-path src-tauri/Cargo.toml --workspace

# 6. 构建前端生产包 & Windows x64 安装包（NSIS）
npm run build
npm run tauri build
```

---

## 快捷键一览

| 快捷键 | 作用 |
| --- | --- |
| `Alt + M` | 悬浮 HUD 模式下随时呼出 / 隐藏主大地图窗口 |
| `F7`（可在「同步」页自定义为 `F6`/`F9`/`Alt+G`/关闭） | 快速完成当前指引奇遇或奇波刷新点 |
| `F8`（按住） | 自动化读取账号或扫描图鉴过程中的紧急中止 |
