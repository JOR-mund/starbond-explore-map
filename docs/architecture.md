# 星原探索地图 2.0（Starbond Atlas）架构文档

本文档记录 **星原探索地图 2.0** 的核心工程分层、模块职责、数据流与关键技术决策。

---

## 1. 总体架构分层

应用采用 **前后端强隔离的 Tauri v2 混合架构**：UI 层只负责高频地图可视化渲染与交互表达，所有 Windows 原生调用、图像捕获、计算机视觉、WinRT OCR 与数据库事务全部沉入 Rust 多 Crate 工作空间执行。

```mermaid
flowchart TB
    subgraph UI["Frontend (WebView2 · React 19 + TS + Tailwind v4)"]
        Canvas["AtlasCanvas (High-DPI 2D Map Engine)"]
        Store["Zustand Store & Pure Selectors"]
        Panels["Explore / Chipo / Scanner / Calibration UI"]
        Overlay["Independent Transparent HUD Window"]
    end

    subgraph Bridge["Tauri v2 IPC & Event Bus"]
        Cmd["31 Typed Commands"]
        Evt["Real-time Push Events (Telemetry / AutoComplete / LiveReward / Progress)"]
        Proto["asset:// Local Resource Protocol"]
    end

    subgraph Core["Rust Workspace (src-tauri/crates)"]
        Auto["starbond-automation (Engine & Orchestrator)"]
        Vis["starbond-vision (Rayon Parallel Vision)"]
        Cap["starbond-capture (PrintWindow & Crop Tracker)"]
        Ocr["starbond-ocr (Native WinRT OcrEngine)"]
        Win["starbond-win32 (Window / SnapDock / VirtualDesktop / Input)"]
        Sto["starbond-storage (SQLite WAL)"]
        Dom["starbond-domain (Entities & Pure Rules)"]
    end

    Panels <--> Store
    Canvas <--> Store
    Store <--> Cmd
    Evt --> Store
    Evt --> Overlay
    Canvas --> Proto

    Cmd --> Auto
    Cmd --> Sto
    Auto --> Vis
    Auto --> Cap
    Auto --> Ocr
    Auto --> Win
    Auto --> Sto
    Vis --> Dom
    Ocr --> Dom
    Sto --> Dom
```

---

## 2. Rust Workspace Crate 职责边界

| Crate | 职责 | 关键设计要点 |
| --- | --- | --- |
| `starbond-domain` | 领域实体、点位/子区结构、Wiki JSON 解析、星结优先级仲裁 | 纯 Rust 零系统依赖，支持跨平台单元测试 |
| `starbond-storage` | SQLite (WAL) 数据库读写：账号、点位进度、撤销栈、奇波记录、扫描档案、配置 | 外键约束 + WAL 模式 + 原子撤销日志，彻底杜绝半写损坏 |
| `starbond-vision` | 小地图金色朝向箭头检测、帧间运动追踪、双通道全图绝对匹配、消失防抖、挑战绿勾、双点相似变换校准 | 使用 Rayon 并行搜索全图候选，保留蓝色覆盖层掩码过滤干扰 |
| `starbond-win32` | 游戏窗口枚举与 16:9 校验、平等并排 `SnapDock` 计算、窗口恢复、`IVirtualDesktopManager`、`SendInput` 安全点击与 `F8` 急停 | 每次自动输入前均校验目标窗口前台状态、无遮挡及 `GetClipCursor` |
| `starbond-capture` | `PrintWindow` 无遮挡抓图、1080p 基准缩放、小地图亮环自适应裁切、黑/白加载页过滤 | 双先验 HUD 框自适应精修，避免画面微移导致追踪漂移 |
| `starbond-ocr` | 原生 WinRT `Windows.Media.Ocr.OcrEngine` 中文识别、账号页/星之旅谣/图鉴横栏/详情页与野外星结提示解析 | 零反射直连 BGRA8 `SoftwareBitmap`，`RewardNoticeGate` 双清零 + 双帧确认防误触发 |
| `starbond-automation` | `AssetRepository` 资源加载、`TrackerEngine` 90ms 追踪循环、250ms 野外奖励与 3 帧 UID 监听、账号读取与图鉴全自动扫描/补扫 | 独立原子取消信号与后台线程，确保 UI 恒定 60fps 不阻塞 |

---

## 3. 离线资产管线与零重复打包策略

1. **离线预处理 (`tools/asset-packer/pack.mjs`)**：
   - 依据 `assets/profiles/cn-pc-3217420.json` 校验并提取三张大地图（夏露露村、新芽山谷、弗利斯城邦）的底图/瓦片、27,139 处点位、9 个子区多边形、215 种奇波立绘精灵图，以及全部 **651 张实景照片与地标文案**。
   - 输出至单一目录 `src-tauri/resources/assets-3217420/`（约 85.3 MB）。
2. **开发与生产零重复加载**：
   - 开发模式（`vite dev`）通过 `publicDir: 'src-tauri/resources'` 直接挂载静态资源；
   - 生产构建（`vite build`）配置 `copyPublicDir: false`，`dist/` 仅保留 ~350 KB 前端代码，不将 85 MB 图片重复编入 `.exe` 二进制；
   - Tauri 运行时通过 `get_bootstrap_data` 返回解析后的资源根目录，前端自动切换 `assetUrl()` 至原生 `asset://` 协议按需流式加载本地图片。

---

## 4. 关键状态流与响应式桌面布局

- **双色主题令牌**：`src/styles/globals.css` 通过 Tailwind v4 `@custom-variant dark` + CSS 变量令牌（`--surface-chrome`、`--glass-primary`、`--glass-card`、`--surface-subtle`、`--text-primary` 等）统一驱动暗色与浅色外观。
- **紧凑模式防碰撞**：`App.tsx` 通过 `ResizeObserver` 监测画布宽度，在 `SnapDock` 窄窗（`< 740px`）下打开右侧点位/奇波详情卡时自动让位左侧抽屉，避免浮层重叠。
- **热路径无闪烁刷新**：后台触发 `encounter-auto-completed` 时调用轻量 `loadMapProgressOnly()` 仅增量更新完成状态，不重置相机视口与当前选中点。
