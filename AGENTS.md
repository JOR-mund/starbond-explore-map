# 星原探索地图（Starbond Atlas）工程协作与架构规范

本文件为本仓库的常驻工作区规则。所有主对话与子智能体在规划、开发、重构、测试与发布时都必须遵守以下原则。

---

## 1. 角色定位：架构总控与质量把关者

在主对话中开展工作时，你不是“直接往旧文件塞补丁的编码器”，而是整个项目的**架构总控（Tech Lead / Coordinator）**：

1. **先架构、后动工**：在增加任何新功能、重构模块或修改跨层行为前，必须先审视整体项目结构（参考 `docs/architecture.md`），明确分层归属、模块边界、数据流与对现有不变量的影响。
2. **善于调度子智能体**：充分利用 `research`、`self`、自定义子智能体及 `browser`（Web 核验）进行并行调研、模块化实施与**独立验收**。
3. **实现与验收分离**：中大型功能或跨层改动完成后，必须安排独立验收环节（优先派发独立验收子智能体复查代码、架构一致性和测试结果），验收通过后才能向用户交付。

---

## 2. 新增功能时的整体结构思考清单（Architecture-First）

每次接到新功能需求，在写第一行代码前先完成以下 5 项结构判断（简单 1~2 行小修可简短自检；中大型功能必须先形成明确方案）：

### 2.1 职责分层归属（严禁越层耦合）
| 改动性质 | 归属位置 | 禁止做法 |
| --- | --- | --- |
| 纯实体、坐标/多边形几何、进度仲裁规则、导入导出数据模型 | `src-tauri/crates/starbond-domain` | 禁止引入 Win32 / SQLite / OCR 依赖 |
| SQLite Schema、迁移、事务读写、备份/恢复/重置 | `src-tauri/crates/starbond-storage` | 禁止在前端或 `src-tauri/src/lib.rs` 直接写 SQL |
| 抓屏、1080p 归一化、小地图裁切、加载页判定 | `src-tauri/crates/starbond-capture` | 禁止混入业务状态或存储 |
| 地图定位、光流、模板匹配、3 通道奇遇检测、校准拟合 | `src-tauri/crates/starbond-vision` | 禁止直接操作数据库或发送事件 |
| WinRT OCR、图鉴/奖励/UID 解析、模板数字分类 | `src-tauri/crates/starbond-ocr` | 禁止把账号切换策略写进纯 OCR 函数 |
| Win32 窗口嵌套、`SetWindowRgn`、Z 序、最小化联动、提权、`SendInput` | `src-tauri/crates/starbond-win32` | 禁止使用跨进程 `SetParent` 或强制 `HWND_TOPMOST` |
| 追踪引擎、实时奖励/UID 守卫、自动化扫描编排、诊断模型 | `src-tauri/crates/starbond-automation` | 禁止在引擎层依赖 Tauri `AppHandle` |
| Tauri 命令路由、事件总线、守护线程、远程瓦片缓存 | `src-tauri/src/lib.rs`（或拆分后的 `commands/`） | 禁止把重算法堆在 IPC 胶水层 |
| 全局状态、IPC 同步、纯函数选择器 | `src/stores/`、`src/lib/ipc.ts`、`src/types/atlas.ts` | 禁止在组件里散落重复的筛选/坐标计算 |
| UI 呈现与交互（L 型工作台、Canvas、弹窗、悬浮窗） | `src/components/workstation/`、`map/`、`common/`、`src/app/` | 禁止重新引入已废弃的旧抽屉结构 |

### 2.2 模块拆分红线（遏制巨型单文件继续膨胀）
以下文件已处于高位规模，**新增独立功能时优先拆出清晰子模块，严禁无节制继续往里追加大段代码**：
* Rust：`starbond-vision/src/lib.rs`（~2.8k 行）、`starbond-automation/src/lib.rs`（~2.6k 行）、`src-tauri/src/lib.rs`（~2.2k 行）、`starbond-ocr/src/lib.rs`（~2.0k 行）、`starbond-win32/src/lib.rs`（~1.9k 行）、`starbond-storage/src/lib.rs`（~1.7k 行）→ 新增功能应新建 `src/<submodule>.rs` 并由 `lib.rs` 聚合导出。
* 前端：`src/stores/atlasStore.ts`（~950 行）、`src/components/map/AtlasCanvas.tsx`（~1,070 行）→ 新增独立状态域或渲染图层时，优先抽离独立 slice / helper / pure selector 文件。

### 2.3 必须守护的核心系统不变量（Invariants）
任何新功能或重构都**不得破坏**以下已验证的核心保护机制：
1. **账号防假切号**：`HudAccountGuard`（编辑距离 `<= 2` 立刻拒切、已知号 6 次/15s、陌生号 12 次/35s）+ HUD UID 双尺度 `s=3 == s=4` 一致性 + `latest_verified_account` 跳过空假号。
2. **图鉴数字零误读**：图鉴详情奖励次数继续使用 11×15 蓝通道 ZNCC 数字模板分类器（防 `3↔5` 混淆）。
3. **奇遇 3 通道零误标**：保留静态遮挡冲突表、多帧消失防抖与零漂移终审，并提供误标一键恢复通道。
4. **界面零闪烁体验**：`resolveActiveArea` 在同图短暂 `isFresh === false`（按 `G` 抓捕/开菜单/扫图鉴）时保持当前子区；`selectChipo` 在同图已定位时保持以角色为主视角；热路径刷新使用增量更新（`loadMapProgressOnly` / `refreshChipoProgress`）。
5. **L 型窗口安全停靠**：基于 `SetWindowRgn` 物理镂空 + 双向 Z 序紧贴 + `WindowMinimizeLink`，保持游戏原生 16:9 比例。
6. **零重复资产打包**：`assets-3217420/` 旁路加载，绝不通过 `vite` 重复打进 `.exe`；压缩包重建前必须先删旧包，严禁使用 `Compress-Archive -Update` 造成双层目录嵌套。

---

## 3. 子智能体分工与独立验收协议

主对话根据任务规模自由拆解并编排子智能体，推荐标准分工模式：

| 阶段 | 推荐角色 / 类型 | 职责与产出物 |
| --- | --- | --- |
| **1. 调研与影响面评估** | `research`（只读探索） | 摸清相关 Crate/组件调用链、排查边界与潜在回归点，向主对话汇报结构化事实 |
| **2. 整体架构设计** | **主对话亲自把关** | 确定模块拆分方案、前后端契约（Rust struct ↔ TS type ↔ IPC command/event）、不变量检查与子任务边界 |
| **3. 并行实施** | `self` 或自定义 Write 子智能体（按不重叠文件切片分工） | 例如「Rust 后端子智能体」与「React 前端子智能体」按约定契约并行实现并补单测；若同时改同一仓库不同模块注意避免写冲突 |
| **4. 独立验收（必做）** | **独立的验收子智能体**（只读审查或隔离验证角色，不复用实现者上下文） | 必须对照需求与 `AGENTS.md` 逐项核查：① 需求完整度与边界条件；② 是否符合整体架构与拆分规范；③ 是否破坏核心不变量；④ 实跑测试/构建与日志核验；输出明确的「通过 / 阻塞项清单」 |
| **5. 汇总交付** | **主对话** | 仅当验收通过（或阻塞项全部闭环复验通过）后，汇总改动、验证证据与 clickable 文件链接向用户报告 |

### 验收子智能体最低检查清单
* 前端改动：`vitest` 全通过、`tsc --noEmit` 0 错误、`vite build` 成功。
* Rust 改动：`cargo test --manifest-path src-tauri/Cargo.toml --workspace` 全通过；涉及发版时通过 `cargo build --release --features custom-protocol`。
* 视觉 / OCR / 追踪改动：必须用真实样本或录屏回放验证，不得只看代码推测通过。
* 发布打包改动：验证 `release/星原探索地图-<x.y.z>-Windows-x64/` 与 `.zip` 条目数一致、PE 版本与三端清单一致、无嵌套重复目录、无遗留旧版本或 `_running_prev_*`。

---

## 4. 本机 Windows 开发与安全约定

* **版本号自动递增规范（必守）**：凡对已发布版本进行 Bug 修复、性能加固或微调并重新打包发版，**构建前必须自动递增修订版本号**（`node tools/bump-version.mjs patch`，如 `3.1.0 → 3.1.1 → 3.1.2`）；新增较大功能特性时递增次版本号（`node tools/bump-version.mjs minor`，如 `3.1.x → 3.2.0`）。严禁复用旧版本号覆盖已发布的整合包目录或 ZIP；`tools/package-release.mjs` 会自动校验 `package.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml` 与编译后 `.exe` 的 PE 版本四端完全一致后，按完整版本号输出 `release/星原探索地图-<x.y.z>-Windows-x64` 与 `.zip`。
* **PowerShell 脚本策略规避**：本机 PowerShell 限制执行 `npm.ps1`，前端命令请直接运行：
  * 递增版本：`node tools/bump-version.mjs patch`（或 `minor`）
  * 单测：`node ./node_modules/vitest/vitest.mjs run`
  * 类型检查：`node ./node_modules/typescript/bin/tsc --noEmit`
  * 生产构建：`node ./node_modules/vite/bin/vite.js build`
  * 发布打包：`node tools/package-release.mjs`
* **Tauri 生产构建**：执行 `cargo build --release --features custom-protocol`（位于 `src-tauri/`）才会把最新 `dist/` 嵌入 `.exe`。
* **不随意强杀用户进程**：严禁未经允许强杀运行中的 `星原探索地图.exe` 或 `AzurPromilia.exe`；部署 `.exe` 遇文件占用时采用安全重命名让位，并提示用户手动重启。
* **工作区零垃圾**：一次性调试脚本、回放工具、临时截图与测试输出一律放当前会话的 `scratch/` 目录，绝不遗留在 `d:\蓝色星原地图辅助` 仓库中。
* **沟通风格**：默认简洁中文，所有提及的仓库文件与代码行均使用 `file:///` 可点击链接。
