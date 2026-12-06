# 星原探索地图 3.2.3（Starbond Atlas）架构文档

本文档记录 **星原探索地图 3.2.3**（资产版本 `3217420`）的当前工程全貌、前后端分层职责、核心数据流、系统不变量与后续模块化演进方向。

---

## 1. 总体架构分层

应用采用 **前后端强隔离的 Tauri v2 混合架构**：前端只负责高频 2D 地图渲染、工作台交互与状态派发；所有 Windows 原生窗口嵌套、零遮挡抓屏、并行计算机视觉、原生 WinRT OCR 与 SQLite (WAL) 事务持久化全部下沉到 Rust 多 Crate 工作空间执行。

```mermaid
flowchart TB
    subgraph UI["Frontend (WebView2 · React 19 + TypeScript + Tailwind v4)"]
        Grid["App.tsx (L 型网格工作台)"]
        CmdCard["TopLeftCommandCard"]
        StatusBar["TopStatusBar"]
        Ribbons["ExploreRibbon / ChipoRibbon / RouteGuideRibbon / SyncCalibrationRibbon"]
        Canvas["AtlasCanvas (High-DPI 2D Canvas 引擎 + 路线/雷达/传送图层)"]
        Modals["ModalsAndToasts / HotkeySettingsModal (恢复 / 备份重置 / 快捷键配置 / 灯箱 / Toast)"]
        Store["Zustand atlasStore + routeStore + shinyStore + Pure Selectors"]
        Overlay["overlay.html (悬浮辅助小地图 + 路线/传送/星彩雷达指引)"]
    end

    subgraph Bridge["Tauri v2 IPC & Event Bus (src-tauri/src/)"]
        Cmd["50 Typed Commands (lib.rs + commands/routes.rs + hotkeys.rs)"]
        Evt["10 Real-time Push Events"]
        Proto["asset:// 本地资源流式协议"]
    end

    subgraph Core["Rust Workspace (src-tauri/crates)"]
        Auto["starbond-automation (引擎编排 · 90ms 追踪 · 160ms 奖励/UID · 星彩去重守卫 · 路线抑误标)"]
        Vis["starbond-vision (有界并行视觉 · 3 通道自动完成 · 双通道星彩雷达 · 校准)"]
        Cap["starbond-capture (PrintWindow · 1080p 归一化 · 小地图环裁切)"]
        Ocr["starbond-ocr (WinRT OCR · 11x15 模板数字分类 · 图鉴/野外解析)"]
        Win["starbond-win32 (L 型 SetWindowRgn · 双向 Z 序/最小化 · SendInput)"]
        Sto["starbond-storage (SQLite WAL · 多账号隔离 · 路线日进度 · 备份/重置)"]
        Dom["starbond-domain (纯领域模型 · 预设路线契约 · 北京 04:00 日切 · 星结仲裁)"]
    end

    Grid --> CmdCard & StatusBar & Ribbons & Canvas & Modals
    CmdCard & StatusBar & Ribbons & Canvas & Modals <--> Store
    Store <--> Cmd
    Evt --> Store
    Evt --> Overlay
    Canvas --> Proto

    Cmd --> Auto
    Cmd --> Sto
    Auto --> Vis & Cap & Ocr & Win & Sto
    Vis & Ocr & Sto --> Dom
```

---

## 2. 当前目录结构

```text
d:\蓝色星原地图辅助\
├── AGENTS.md                        # Antigravity 工作区永久规则（架构思维 + 子智能体协作与独立验收协议）
├── README.md                        # 项目说明与开发/快捷键指南
├── docs/
│   ├── architecture.md              # 本文档：最新架构与演进地图
│   └── promo/                       # 宣传封面与视频脚本
├── assets/profiles/                 # 版本资产配置（cn-pc-3217420.json）
├── tools/
│   ├── asset-packer/pack.mjs        # 离线三图与 651 张实景图打包管线
│   └── package-release.mjs          # 一键绿色整合包与 ZIP 构建脚本
├── src/                             # React 19 + TS + Tailwind v4 前端
│   ├── app/                         # App.tsx / main.tsx / overlay.tsx
│   ├── components/
│   │   ├── workstation/             # TopLeftCommandCard / TopStatusBar / ExploreRibbon / ChipoRibbon / RouteGuideRibbon / TeleportGuidanceBadge / SyncCalibrationRibbon
│   │   ├── map/                     # AtlasCanvas.tsx / routeCanvasLayer.ts / overviewMiniLayer.ts / shinyCanvasLayer.ts / MapTakeoffOverviewCard.tsx / OverlayMiniMap.tsx / OverlayTeleportPill.tsx / OverlayActionPanels.tsx / OverlayChipoPager.tsx
│   │   └── common/                  # ModalsAndToasts.tsx / HotkeySettingsModal.tsx / ShinyAlertBanner.tsx（星彩提醒横幅 / 全局快捷键配置 / 误标恢复 / 备份还原重置 / 灯箱 / Toast）
│   ├── stores/                      # atlasStore.ts / routeStore.ts / shinyStore.ts（+单测）
│   ├── lib/                         # ipc.ts / appVersion.ts / backup.ts / hotkeys.ts / targetSelection.ts / teleportGuidance.ts / routeGuidance.ts / mapOverviewBounds.ts / shinyAlertSound.ts / overlayRoutePayload.ts / overlayPayload.ts / overlayChipoPager.ts（+单测）
│   ├── types/                       # atlas.ts / routes.ts / shiny.ts（前后端共享类型与几何辅助）
│   └── styles/                      # globals.css（Astral Dark / Daylight Atlas 主题令牌）
├── src-tauri/                       # Tauri v2 + Rust Workspace (v3.2.3)
│   ├── src/                         # lib.rs（50 命令/10 事件）/ commands/routes.rs / hotkeys.rs / dock_policy.rs / overlay_window.rs
│   ├── resources/assets-3217420/    # 离线运行时资产（712 文件，含 routes/ 9 条预设路线，约 85.4 MB，不重复编入 EXE）
│   └── crates/                      # 7 个分层业务 Crate（含 routes.rs / shiny.rs / shiny_radar.rs / shiny_guard.rs / route_progress.rs / resolution.rs / bounds_policy.rs / ring_profile.rs / scale_profile.rs 子模块）
└── release/                         # 最新可分发产物（星原探索地图-3.2.3-Windows-x64/ 或双变体省电按需3D版/全时3D预扫版整合包与 .zip）
```

---

## 3. 前后端模块职责与核心机制

### 3.1 Rust Workspace Crate 边界

| Crate | 当前规模 | 核心职责 | 关键设计要点 |
| --- | ---: | --- | --- |
| `starbond-domain` | `lib.rs` + `resolution.rs` + `routes.rs` | 领域实体、点位/子区多边形判定、预设路线与每日进度模型、Wiki 备份解析、星结进度仲裁 | 纯 Rust 零系统依赖；含北京时间 `04:00` 日切 `game_day_key_beijing_04`（Howard Hinnant 算法）；星结优先级：`LiveReward (新于扫描) > ManualOverride > CatalogScan > StaticConfig > Unknown` |
| `starbond-storage` | `lib.rs` + `route_progress.rs` | SQLite (WAL) 多账号持久化、点位/撤销栈、奇波进度、预设路线每日打卡 `route_progress`、扫描档案、完整 JSON 备份/恢复/范围重置 | `latest_verified_account` 优先真实已扫描/已读档账号；`account_has_saved_data` 过滤空壳假号；`ProgressBackupFile.route_progress` 默认向后兼容 2.0/3.0 旧备份 |
| `starbond-capture` | `lib.rs` + `ring_profile.rs` | `PrintWindow` 零遮挡捕获、1080p 基准缩放、小地图亮环自适应裁切、黑/白加载页检测 | 双先验 HUD 框精修，降低画面缩放和偏移引起的追踪抖动 |
| `starbond-vision` | ~2,850 行 | 朝向箭头检测、帧间光流、Rayon 双通道全图定位、局部重锚定、3 通道自动完成、双点相似变换校准 | 通道 A（挑战绿勾）+ 通道 B（目击后模板消失防抖）+ 通道 C（近场直判缺席 + 静态遮挡冲突表 + 零漂移终审） |
| `starbond-ocr` | `lib.rs` + `scale_profile.rs` | 原生 WinRT `OcrEngine` 中文识别、HUD UID 精准读取、星临图志横栏/详情解析、野外多卡星结监听 | HUD UID 紧框 `[125,1054,210,26]` + 双尺度一致性（按分辨率自适应缩放档）+ 禁内部空格；图鉴奖励次数采用 11×15 蓝通道 ZNCC 数字模板分类器（消除 `3↔5` 误读）；`RewardNoticeGate` 双清零 + 双帧确认 |
| `starbond-win32` | `lib.rs` + `bounds_policy.rs` | 窗口枚举与 16:9 约束、L 型 `SetWindowRgn` 物理镂空、双向 Z 序紧贴、`WindowMinimizeLink`、提权探测与 UAC 重启、安全 `SendInput` 与 `F8` 急停 | 严禁跨进程 `SetParent` 与强制 `HWND_TOPMOST`；每次输入前校验前台、无遮挡与光标锁定 |
| `starbond-automation` | ~2,700 行 | `AssetRepository`（含 9 条预设路线加载）、`TrackerEngine`（90ms 追踪循环、160ms 野外奖励/UID 监听、账号读取、图鉴全扫/补扫）、`HudAccountGuard` | `HudAccountGuard` 立即拒绝 1~2 位编辑距离 OCR 混淆；切向已知小号需 6 次/15s、切向陌生号需 12 次/35s；路线导航激活时 `encounter_auto_complete_suppressed` 抑制 Phase 3/4 奇遇自动完成以杜绝飞掠误标；`v3.2.3` 星彩雷达支持双编译变体：默认省电按需 3D（`on_demand`，常态无星彩时 3D 通道完全休眠 0% CPU / 0 MB，仅小地图命中后开启 3D 融合）与 Cargo feature `shiny-world3d-always` 全时 3D 预扫版（`always_3d`，支持「3D 先看到 + 1 帧小地图极速确认」，常态 3D 约 ~23.4 ms/s / ~2.3% 单核 CPU / 0 MB/s 堆抖动） |
| `src-tauri/src/` | `lib.rs` + `commands/routes.rs` + `hotkeys.rs` + `dock_policy.rs` + `overlay_window.rs` | 50 个 Tauri 命令路由（含 6 个路线与抑误标命令、2 个全局快捷键配置与录制守卫命令）、10 类事件推送、全局热键管理线程（`hotkeys.rs`，支持键盘组合与鼠标侧键/中键热更新）、160ms L 框守护线程、悬浮窗管理（含路线载荷与智能传送指引）、远程瓦片缓存、10s 指纹去重只读诊断快照 `live-diagnostics.json` | 宿主胶水层，不放复杂算法；`get_shiny_radar_state` 下发当前编译变体 `world3dPrecheckMode`（`on_demand` / `always_3d`）；错误统一转为清晰中文提示 |

### 3.2 Tauri 实时推送事件总线（10 类）
* `tracking-telemetry`：90ms 追踪状态（坐标、朝向、地图、新鲜度、账号校验状态）
* `shiny-sighting-updated`：双通道（90ms 小地图 360° + 160ms 复用缓存帧 3D 视野；`v3.2.3` 默认 `on_demand` 按需触发 3D，启用 Cargo feature `shiny-world3d-always` 时开启 `always_3d` 全时 3D 预扫）星彩奇波实时发现与重置事件（含世界坐标、中文方位、约估米数与单只去重标记 `isNewAlert`）
* `encounter-auto-completed`：奇遇 3 通道自动完成事件（前端触发轻量 `loadMapProgressOnly()`，不重置视角）
* `live-reward-detected`：野外多卡实时星结进度更新（触发 `refreshChipoProgress()` + Toast）
* `automation-progress`：账号读取 / 星临图志全扫与补扫进度及结束通知
* `hotkey-complete-target`：原生全局热键（默认 `F7`）触发完成当前指引点
* `dock-layout-changed` / `desktop-mode-changed`：L 型停靠几何与桌面形态同步
* `overlay-hud-update`：向独立透明悬浮窗 `overlay.html` 推送地图上下文、全图缩略底图上下文（`overviewAreas` / `overviewTeleports`）、点位列表、奇波横板翻页速查数据、预设路线载荷（`activeRoute` / `routeQuickList`）、智能传送指引（`teleportHint`）、指引卡载荷与交互锁定状态（悬浮窗同时直连订阅 `tracking-telemetry` 以 90ms 实时刷新角色坐标与距离）
* `overlay-action`：悬浮窗功能栏、统一功能下拉与底部奇波/路线速查卡向主窗状态桥派发操作（切模式、选奇波、切路线/选路线/切换分段、重定位、扫图鉴、读账号、切停靠等）

### 3.3 前端工作台与核心交互不变量
* **L 型工作台布局**（`App.tsx`）：左上 `TopLeftCommandCard` + 右上 `TopStatusBar` 与当前功能带（`ExploreRibbon` / `ChipoRibbon` / `RouteGuideRibbon` / `SyncCalibrationRibbon`）+ 左下 100% 零遮挡 `AtlasCanvas` + 右下物理镂空 16:9 游戏窗口。
* **同图子区保活不闪烁**（`resolveActiveArea`）：只要角色仍在当前地图且有最近一次有效坐标，按 `G` 抓捕、开大地图/菜单或扫完图鉴导致 `isFresh` 短暂为 `false` 时，保持当前子区不回退为全图。
* **奇波点选以角色为主**（`selectChipo`）：已定位且该奇波在角色当前地图有刷新点时，自动保持/切回角色所在地图与角色居中视角；仅跨图查看无刷新点奇波时才平移到目标图刷新点。

---

## 4. 离线资产与四站数据基准（版本 `3217420`）

* 资产目录 `src-tauri/resources/assets-3217420/` 由 `tools/asset-packer/pack.mjs` 生成（约 85.4 MB，712 个文件）：
  * **三张大地图**：新芽山谷（`tc-100000`，5 子区）、弗利斯城邦（`tc-101000`，4 子区）、夏露露村（`tc-200000`）
  * **点位与媒体**：27,139 处地图点位、651 张实景配图、215 种奇波立绘精灵图
  * **3.1 预设路线资产**（`routes/`）：`catalog.json` + 9 条实测坐标路线（日常速扫 ×2、全图拉网 ×2、热门联刷 ×3、每日偷蛋 ×2）
  * **交叉核验结论**：经与 Promilia.wiki、素素地图、PromiliaDex、B 站 BWIKI 四站比对，新芽山谷与弗利斯城邦 1,186 处奇波刷新点及 565 处奇遇点与源库坐标偏差 `0.00 px`。
* **零重复二进制策略**：`vite.config.ts` 生产构建关闭 `copyPublicDir`，前端产物体积约 350 KB；运行时通过 `asset://` 流式读取旁路 `assets-3217420/`，不将大图片编入 `.exe`。

---

## 5. 架构演进与模块化治理建议

当前部分核心模块仍为单文件结构（`starbond-vision` 2.8k 行、`starbond-automation` 2.6k 行、`src-tauri/src/lib.rs` 2.1k 行、`starbond-ocr` 2.0k 行、`starbond-win32` 1.9k 行、`starbond-storage` 1.7k 行、`atlasStore.ts` 957 行）。后续新增功能时应按以下原则逐步拆分：

1. **按业务子域拆分 Rust 子模块**：例如 `starbond-automation/src/` 拆出 `tracking.rs`、`live_rewards.rs`、`catalog_scan.rs`、`account_guard.rs`；`src-tauri/src/` 拆出 `commands/`、`dock.rs`、`diagnostics.rs`（`hotkeys.rs`、`dock_policy.rs`、`overlay_window.rs`、`commands/routes.rs` 已先行拆出）。
2. **保持前端状态薄而纯**：派生计算（筛选、路线排序、子区归属、指引目标）继续收敛为纯函数 selector 并配 `vitest` 单测，避免业务逻辑散落在 Ribbon JSX 中。
3. **跨层变更先定契约**：凡涉及新增命令、事件或数据库字段，先统一 `starbond-domain` ↔ `src/types/atlas.ts` ↔ `src/lib/ipc.ts` 契约，再拆分前后端并行开发与独立验收。
