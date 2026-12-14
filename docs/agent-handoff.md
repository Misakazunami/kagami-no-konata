# Kagami no Konata — Agent 交接文档

> 更新日期：2026-12-15
> 仓库：`git@github.com:Misakazunami/kagami-no-konata.git`
> 分支：`main`
> 历史交接基线：`1c77d9e`；当前提交与远程同步状态请执行 `git log -5 --oneline`、`git status -sb` 确认，不在本文硬编码。
> 下文 P0–P3.4 与 CI run 15 记录属于历史基线，不代表本轮代码已通过新的远程 CI。

本文是给“换到另一台电脑后接手项目的 agent”看的压缩上下文。用户文档请看 [`docs/linux.md`](linux.md) 和 [`README.md`](../README.md)；本文记录实现状态、约束、代码地图、验证缺口和下一步。

## 本轮更新摘要（2026-12-15）

- 完善直接网页读取：无需搜索服务，支持正文/标题/候选链接提取、字符分页、编码声明和有界响应读取；无 JavaScript、登录态或内置浏览器。
- 安全审查覆盖命令参数、管道输出、目录复制符号链接、工作区引用与快照清理；这些是应用级校验，不是操作系统进程沙箱，构建脚本与桌面操作仍有风险。
- 新增数据库迁移 `016_workspace_tombstones.sql`，避免移除的工作区 ID 指向后续新增目录；删除工作区会清理相关会话绑定和回滚记录，不删除工作区原文件。
- 修复指定提供商模型切换、人设热重载、记忆导入事务/向量一致性及部分前端生命周期问题。
- README 中英文重新组织，忽略规则同步运行数据、凭据与构建产物；锁文件、迁移、vendor 源码仍应提交。
- 本机 Windows 回归基线：`cargo test --locked --lib` 为 485 通过、1 忽略（真实数据库用例），前端构建/格式检查通过；后续审查修复后的最终测试数以提交说明为准。Linux/Wayland 实机验证仍未补齐，不能借本机测试声称跨平台完整验证。

---

---

## 0. 给新 agent 的启动提示词

可以把下面这段直接发给新 agent：

```text
你接手当前工作目录中的 Kagami no Konata 项目（Windows 可能是 D:\kagami-no-konata，
Linux 可能是 ~/kagami-no-konata）。
先读 docs/agent-handoff.md 和 docs/linux.md，再执行 git log -5、git status 确认状态。
项目是 Tauri v2 + React 19 + Rust 的本地优先桌面 AI 伙伴。Windows 行为必须保持不变；
X11 是正式支持基线；Wayland 的截图/全局快捷键/layer-shell/EIS 都是运行时 opt-in 的实验能力，
默认关闭，失败必须显式回退，不能伪装成功。
P0–P3.4 代码已完成并在 CI 通过，但 P3.1–P3.4 还没有在真实 Wayland 桌面验证。
不要一上来重构平台层；先按文档搭建环境、跑测试，再做实机验证和必要修复。
```

---

## 1. 项目一句话

Kagami no Konata 是一个本地优先的桌面 AI 伙伴：React 前端负责聊天、人设、记忆、设置和 Live2D 悬浮窗；Rust/Tauri 后端负责 LLM 代理、工具调用、记忆存储、桌面控制和平台适配。

工具以 `tools::builtin_registry` 注册结果为准；不要依赖历史源文件数或行数判断当前功能。

Linux 适配的目标不是“所有桌面环境完全等价”，而是：

- **X11 / Xorg：正式支持基线**，悬浮窗定位、置顶、托盘、全局快捷键、截图、键鼠控制均按设计工作。
- **Wayland：实验 / 降级**。基础聊天、人设、记忆、文件工具、MCP、Live2D 可用；高级桌面能力通过显式环境变量逐项启用，并在运行时探测。
- **Windows：保持原有行为不变**，不能被 Linux 改动回归。

---

## 2. 硬约束（不要违背）

1. **Windows 行为不变。**
   平台差异放在 `src-tauri/src/platform/` 和目标平台依赖里；不要为了 Linux 改 Windows 的窗口、托盘、输入路径。

2. **X11 仍是正式支持基线。**
   Wayland 能力不能“默认开启”或悄悄替换 X11 路径。用户需要完整桌面能力时，文档应引导切换到 X11/Xorg 会话。

3. **Wayland 能力必须显式 opt-in、运行时探测、默认关闭。**
   当前实现使用环境变量，不是 Cargo feature：
   - `KONATA_WAYLAND_SCREENSHOT=1`
   - `KONATA_WAYLAND_GLOBAL_SHORTCUTS=1`
   - `KONATA_WAYLAND_LAYER_SHELL=1`
   - `KONATA_WAYLAND_INPUT=1`

   环境变量解析规则：空值或 `"0"` 为关闭，其它非空值视为开启（见 `platform/linux.rs::env_flag`）。

4. **失败不能伪装成功。**
   能力探测、门户授权、layer-shell 初始化、EIS 连接失败时，必须：
   - 把对应能力置为 `false`；
   - 在设置页 / 日志 / 工具错误里给出具体原因；
   - 保持应用可启动、聊天可用；
   - 不返回黑屏截图、不假装点击成功、不假装窗口已激活。

5. **EIS 安全策略不可放宽：**
   - 每次 `os_control` 都单独审批；
   - **永不被会话 AUTO 或免审批名单绕过**；
   - 没有可用截图时禁止 `mouse_click`；
   - Wayland 下 `activate_window` 始终不可用；
   - 负绝对坐标直接拒绝；
   - 输入命令有 deadline，调用方超时后不得补执行。

6. **线程 / 生命周期约束：**
   - `gtk_layer_init_for_window` 及所有 GTK 调用只能在主线程，且必须在悬浮窗首次 `show()` 前、窗口 realize 前执行。
   - `Enigo::new`（libei/EIS）可能阻塞等待用户授权，必须放在独立 std 线程；不能放在 Tokio runtime 或 UI 线程。
   - EIS 会话由该独立线程独占持有，工具层通过命令通道发送动作。

---

## 3. 完成状态

| 阶段 | 内容 | 状态 |
|---|---|---|
| P0 | Linux 打包（deb / AppImage / rpm）、CI、运行依赖、冒烟测试 | ✅ 代码完成，CI 通过 |
| P1 | 平台抽象：会话探测、能力模型、窗口定位 / 全局快捷键 / 输入后端枚举 | ✅ 代码完成，CI 通过 |
| P2 | Unix 权限加固、文件拒绝清单、子进程环境白名单、进程组回收 | ✅ 代码完成，CI 通过 |
| P3.1 | Wayland 只读截图 + `look_at_screen` | ✅ 代码完成，CI 通过；⚠️ 真实 Wayland 未验证 |
| P3.2 | XDG 门户全局快捷键 | ✅ 代码完成，CI 通过；⚠️ 真实 Wayland 未验证 |
| P3.3 | wlr-layer-shell 悬浮窗定位 / 置顶 / 自由拖拽 | ✅ 代码完成，CI 通过；⚠️ 真实 Wayland 未验证 |
| P3.4 | XDG RemoteDesktop + libei/EIS 键鼠注入 | ✅ 代码完成，CI 通过；⚠️ 真实 Wayland 未验证 |
| 文档 | README / README_EN / `.gitignore` / `docs/linux.md` | ✅ 已同步并推送 |

**重要：** CI 只证明 Linux 上能编译、单元测试 / clippy 通过、Xvfb 下能启动和打包；它不能证明 GNOME / KDE / Sway / Hyprland 上的门户、layer-shell、EIS 实际可用。不要在未实机验证前把 P3 描述为“已稳定支持”。

---

## 4. 架构与代码地图

### 4.1 数据流

```text
React 前端
  ├─ invoke("get_platform_capabilities") ──► commands/platform.rs ──► platform::current_capabilities()
  ├─ invoke("move_float_window_by") ──────► commands/window.rs ────► platform::move_float_window_by()
  ├─ 监听 "input-injection-status" / "global-shortcut-status" ──► uiStore 合并动态能力
  └─ 普通窗口操作 / 托盘 / 全局快捷键插件（Windows / X11）

Agent harness
  └─ os_control 工具 ──► platform::{input_move_abs,input_click,input_type_text,input_key_combo,activate_window}
                       └─ screen::{capture_for_model,image_to_screen}

Linux platform 实现
  ├─ platform/linux/layer_shell.rs   ── dlopen libgtk-layer-shell.so.0
  ├─ platform/linux/input.rs          ── 独立线程 + ashpd/reis/enigo 0.6 libei
  └─ platform/linux/global_shortcuts.rs ── ashpd GlobalShortcuts + zbus
```

### 4.2 关键文件

| 文件 | 职责 |
|---|---|
| `src-tauri/src/platform/mod.rs` | `SessionType`、`GlobalShortcutBackend`、`WindowPositioningBackend`、`InputInjectionBackend`、`PlatformCapabilities`、动态状态叠加 `current_capabilities()`、跨平台命令包装 |
| `src-tauri/src/platform/linux.rs` | Wayland/X11 探测、四个 opt-in 开关、能力说明、X11 光标/窗口激活、Linux 服务入口 |
| `src-tauri/src/platform/linux/layer_shell.rs` | `dlopen` 绑定、`init/position/move_by`、角落计算、边距更新、GTK 主循环调度 |
| `src-tauri/src/platform/linux/input.rs` | EIS 后台线程、命令通道、deadline、panic 兜底、`input-injection-status` 广播 |
| `src-tauri/src/platform/linux/global_shortcuts.rs` | 门户会话、注册 host app、绑定 `Ctrl+Shift+K`、监听 `Activated/Closed`、状态广播 |
| `src-tauri/src/platform/windows.rs` | Windows 原有行为；不要为了 Linux 改这里 |
| `src-tauri/src/commands/platform.rs` | `get_platform_capabilities` |
| `src-tauri/src/commands/window.rs` | 悬浮窗显示/隐藏、`move_float_window_by`、layer-shell 定位分支 |
| `src-tauri/src/agent/harness/tools/os_control.rs` | 工具 schema、动作校验、EIS 截图门控、Wayland 不可用原因、审批权限 |
| `src-tauri/src/agent/harness/runner.rs` | 截图注入、`look_at_screen` 调用处理、EIS 强制审批 / AUTO 覆盖逻辑 |
| `src-tauri/src/agent/harness/screen.rs` | 截图、缩放映射、截图坐标 → 屏幕坐标 |
| `src-tauri/src/lib.rs` | setup 顺序、命令注册、托盘、layer-shell → EIS → 门户快捷键启动 |
| `src/components/float/FloatingWidget.tsx` | layer-shell 下 Pointer Capture 自由拖拽；其它平台原生拖拽 |
| `src/components/settings/SettingsPage.tsx` | 设置页平台能力 / 实验能力诊断展示 |
| `src/types/platform.ts` | 前端平台能力类型 |
| `src/types/events.ts` | `input-injection-status` / `global-shortcut-status` 事件类型 |
| `src/stores/uiStore.ts` | 事件到达后合并 `platform` 能力与 notes |
| `src/App.tsx` | 启动时读取能力、监听平台事件 |
| `docs/linux.md` | 用户向 Linux 支持说明、环境变量、限制、排查 |
| `.github/workflows/ci.yml` | Linux / Windows CI、Xvfb、打包、冒烟、失败注解 |

### 4.3 依赖与 vendor 补丁

`src-tauri/Cargo.toml`：

- 通用：`enigo 0.2`、`screenshots 0.8`、`image 0.25`、`base64 0.22`。
- Linux 目标：
  - `x11rb 0.13`：X11 光标 / 绝对移动 / EWMH 窗口激活；
  - `ashpd 0.14`（`global_shortcuts`）：XDG 门户；
  - `gtk 0.18` + `libloading 0.8`：layer-shell 运行时加载；
  - `enigo_libei`（包名 `enigo`，版本 `0.6`，`libei_tokio`）：EIS 输入。
- `[patch.crates-io] screenshots = { path = "vendor/screenshots" }`：
  - `screenshots 0.8.10` 在 Linux + 新版 Rust 下有两处 never-type 推断失败（`E0277: !: ReadAll`）；
  - vendor 只补了 `let _: () = proxy.method_call(...)` 的显式返回类型，不改变行为；
  - 上游发版修复后可删除 `vendor/screenshots` 与 `[patch.crates-io]`，但不要在没有验证的情况下去掉。

**两个 enigo 版本是故意的：**
- X11 / Windows 继续用 `enigo 0.2`；
- 只有 Wayland EIS 用 `enigo 0.6` 的 libei 后端；
- 两个实例隔离，避免同一动作执行两次。

---

## 5. P3 实现细节

### 5.1 P3.1 只读截图

- 开关：`KONATA_WAYLAND_SCREENSHOT=1`。
- 能力条件：Wayland 会话 + `DISPLAY`（XWayland 用于枚举显示器）+ `DBUS_SESSION_BUS_ADDRESS`。
- 后端：`screenshots` crate 的 Wayland 后端（GNOME Shell DBus → `org.freedesktop.portal.Screenshot` → `wlr-screencopy`）。
- 工具：`look_at_screen`，只在只读截图能力可用时出现；模型按需截一张，图片在下一轮对话前注入。
- 安全 / 行为：
  - 单次截图 20 秒超时；
  - 同一时间只允许一个截图请求在途；
  - 超时、拒绝、后端失败都明确报错，不返回黑屏或旧图；
  - 不能点击、输入、切换窗口；
  - 多显示器 / 分数缩放下 XWayland 几何可能不准。
- 关键函数：`screen::capture_for_model`、`screen::active_screen`、`screen::image_to_screen`、`runner::push_screen_frame`。

### 5.2 P3.2 门户全局快捷键

- 开关：`KONATA_WAYLAND_GLOBAL_SHORTCUTS=1`。
- 条件：Wayland + `DBUS_SESSION_BUS_ADDRESS` + 桌面实现 `org.freedesktop.portal.GlobalShortcuts`。
- 流程（`global_shortcuts.rs`）：
  1. 独立线程创建 current-thread Tokio runtime；
  2. 连接 DBus session；
  3. best-effort 向 `org.freedesktop.host.portal.Registry` 注册应用 ID；
  4. `GlobalShortcuts::create_session`；
  5. 先订阅 `Activated` / `Session.Closed`，再 `bind_shortcuts`；
  6. 只有门户确认绑定后，`set_portal_shortcut_status(true, ...)` 并广播 `global-shortcut-status`；
  7. 收到 `Activated` 直接调用 `toggle_main_window_now`，不再让前端插件重复注册。
- 默认触发：`CTRL+SHIFT+k`，实际按键由桌面环境管理，设置页显示门户返回的 trigger。
- 应用 ID：`com.konata-mirror.main`。注意 `ashpd::AppID` 不允许中间段带 `-`，所以这里用原始 zbus 调 `Register`；deb / rpm 会安装隐藏的 `com.konata-mirror.main.desktop`。AppImage 不会写宿主机 `/usr/share/applications`，GNOME 50+/xdg-desktop-portal 1.21+ 可能需要 AppImageLauncher 集成或手动复制 desktop 文件。
- 失败：取消 / 拒绝 / 会话关闭 / 门户缺失都明确提示，能力保持 false。

### 5.3 P3.3 layer-shell 定位 / 置顶 / 拖拽

- 开关：`KONATA_WAYLAND_LAYER_SHELL=1`。
- 条件：Wayland + 合成器支持 `zwlr_layer_shell_v1` + 运行库 `libgtk-layer-shell.so.0`。
- 运行时加载：
  - `libloading` 依次尝试 `libgtk-layer-shell.so.0`、`libgtk-layer-shell.so`；
  - 缺库、缺符号、合成器不支持、窗口已 realize 都只让能力保持 false，应用正常启动。
- 初始化（`lib.rs` setup，悬浮窗首次 show 前）：
  - `layer_shell::init`；
  - `Top` 层；
  - 只锚定 left/top，位置统一用 left/top 边距表达；
  - 默认边距 20 逻辑像素；
  - `exclusive_zone = -1`，不预留工作区；
  - `keyboard_mode = OnDemand`，需要输入时可获得焦点但不强制抢占；
  - v1 固定主显示器（`primary_monitor`，回退 `monitor(0)`）。
- 拖拽：
  - `FloatingWidget.tsx` 在 `windowPositioningBackend === "layer_shell"` 时使用 Pointer Capture；
  - 前端把指针增量 `dx/dy` 通过 `invoke("move_float_window_by")` 发给后端；
  - 后端更新 left/top 边距，不调用 `set_position`；
  - `glib::idle_add_once` 合并高频更新，只在主循环空闲时写一次边距；
  - 位置 clamp 在显示器范围内。
- 已知限制：
  - GNOME / Mutter 不支持 layer-shell；
  - 多显示器 / 分数缩放位置未实机验证；
  - 拖拽平滑度取决于 WebKitGTK 是否能持续提供指针增量；不跟手时用预设角落。
- 关键函数：`layer_shell::init`、`position`、`move_by`、`set_position`、`schedule_update`、`apply_pending`；`platform::init_float_window_layer_shell`、`position_float_window_layer_shell`、`move_float_window_by`。

### 5.4 P3.4 EIS 键鼠注入

- 开关：`KONATA_WAYLAND_INPUT=1`。
- 条件：Wayland + `DBUS_SESSION_BUS_ADDRESS` + 桌面实现 `org.freedesktop.portal.RemoteDesktop` 的 `ConnectToEIS`（版本 2+）。
- 实现：
  - `enigo 0.6` 的 `libei_tokio` 后端（内部 ashpd + reis），不是手写 EIS；
  - `input.rs::start` 启动独立 std 线程；
  - `Enigo::new` 可能阻塞等待系统授权，绝不能放到 Tokio runtime / UI 线程；
  - 连接成功后设置 `EIS_INPUT_READY = true`，广播 `input-injection-status`；
  - 工具层通过 `dispatch` 发送命令，命令带 15 秒 deadline；
  - `catch_unwind` 兜底 enigo 内部 panic；线程崩溃 / 会话断开都会把能力写回 false。
- 支持：鼠标点击（左/右/中、双击）、键盘输入、组合键、绝对移动。
- 不支持 / 拒绝：
  - 窗口激活始终不可用；
  - 负绝对坐标直接拒绝（多显示器在主屏左侧/上方时）；
  - 分数缩放 / HiDPI 坐标可能不准；
  - 非 ASCII 键盘输入受合成器 xkb keymap 限制，可能失败并明确报错。
- 安全门控（`os_control.rs`）：
  - `enabled()` 使用 `current_capabilities().input_injection`；
  - 每次调用入口再次检查 `os_control_unavailable_reason()`；
  - `mouse_click` 前检查 `screen_capture`，没有截图直接报错；
  - `runner.rs` 对 EIS 强制 `Permission::OsControl` 审批，并覆盖会话 AUTO / 免审批名单；
  - 审批被拒绝时不执行工具。

---

## 6. 平台能力与前端契约

`PlatformCapabilities`（`src-tauri/src/platform/mod.rs`）关键字段：

```text
os, sessionType,
trayClickEvents, trayMenu, trayReliable,
windowPositioning, windowPositioningBackend,
alwaysOnTop,
globalShortcut, globalShortcutBackend,
screenCapture, screenCaptureOnly,
inputInjection, inputInjectionBackend,
activateWindow, osControl,
closeActionDefault, notes
```

前端 camelCase 字段见 `src/types/platform.ts`。

动态状态叠加：

- `platform::capabilities()`：进程内一次性探测，返回静态结果。
- `platform::current_capabilities()`：在静态结果上叠加：
  - `PORTAL_SHORTCUT_READY/NOTE`；
  - `LAYER_SHELL_READY/NOTE`；
  - `EIS_INPUT_READY/NOTE`；
  - layer-shell 成功时 `always_on_top = true`。
- 前端启动读取一次能力，然后监听：
  - `global-shortcut-status` → `uiStore.setGlobalShortcutStatus`；
  - `input-injection-status` → `uiStore.setInputInjectionStatus`；
  - 事件中的 `available/message` 会更新 `platform` 能力与 `notes`。

**注意：** 工具门控和设置页应优先使用 `current_capabilities()`，不要在异步事件之后继续依赖启动时的静态值。

---

## 7. 环境变量

| 变量 | 作用 | 默认 |
|---|---|---|
| `KONATA_FORCE_X11=1` | Wayland 会话中强制本应用使用 XWayland（设置 `GDK_BACKEND=x11`）。只覆盖本应用窗口；原生 Wayland 窗口仍不能截图/注入 | 关闭 |
| `KONATA_WAYLAND_SCREENSHOT=1` | 启用只读 Wayland 截图 / `look_at_screen`；需要 `DISPLAY` + `DBUS_SESSION_BUS_ADDRESS` | 关闭 |
| `KONATA_WAYLAND_GLOBAL_SHORTCUTS=1` | 尝试通过 XDG 门户绑定 `Ctrl+Shift+K`；需要 DBus 和门户支持 | 关闭 |
| `KONATA_WAYLAND_LAYER_SHELL=1` | 尝试用 wlr-layer-shell 定位悬浮窗；需要合成器支持 + `libgtk-layer-shell.so.0` | 关闭 |
| `KONATA_WAYLAND_INPUT=1` | 通过 XDG RemoteDesktop + libei/EIS 注入键鼠；需要门户授权；鼠标点击要求先启用截图 | 关闭 |
| `KONATA_WEBKIT_SAFE=1` | WebKitGTK 兼容模式：`WEBKIT_DISABLE_DMABUF_RENDERER=1`、`WEBKIT_DISABLE_COMPOSITING_MODE=1`、`__NV_DISABLE_EXPLICIT_SYNC=1` | 关闭 |
| `KONATA_SMOKE_TEST=1` | 启动 2 秒后自动退出，供 CI / 打包冒烟 | 关闭 |

补充：

- 已显式设置的同名变量不会被覆盖。
- 检测到 NVIDIA 驱动时自动设置 `WEBKIT_DISABLE_DMABUF_RENDERER=1`。
- 本地 `src-tauri/.cargo/config.toml` 可能配置了 rsproxy.cn 镜像；它被 `src-tauri/.gitignore` 的 `/.cargo/` 忽略，新机器按网络环境自行重建，不要提交。

---

## 8. 构建、测试与 CI

### 8.1 Linux 构建依赖（Ubuntu / Debian）

```bash
sudo apt-get update
sudo apt-get install -y \
  build-essential curl wget file \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev \
  librsvg2-dev libxdo-dev libxcb1-dev libxrandr-dev \
  libdbus-1-dev libssl-dev libxkbcommon-dev patchelf rpm
```

- `libxdo-dev`：X11 键鼠后端；
- `libxkbcommon-dev`：enigo libei/EIS 编译期需要；
- `libxcb1-dev` / `libxrandr-dev`：screenshots X11 后端；
- `libayatana-appindicator3-dev`：托盘；
- `rpm`：只构建 `.rpm` 时需要；
- layer-shell 运行库不参与编译，运行时需要时安装：Debian/Ubuntu `libgtk-layer-shell0`，Fedora `gtk-layer-shell`，Arch `gtk-layer-shell`。

还需要 Node.js 22.12+（CI 使用 22）、pnpm 12、Rust stable（与 CI 一致）。

### 8.2 命令

```bash
pnpm install --frozen-lockfile
pnpm build

# 只构建 deb + AppImage
pnpm tauri:build:linux

# 或显式指定格式
pnpm tauri build --bundles deb,appimage,rpm
```

测试 / lint（Linux CI 在 Xvfb 下跑）：

```bash
xvfb-run -a cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
```

X11 冒烟：

```bash
dbus-run-session -- xvfb-run -a env \
  KONATA_SMOKE_TEST=1 \
  WEBKIT_DISABLE_DMABUF_RENDERER=1 \
  ./src-tauri/target/release/kagami-no-konata
```

Windows：

```bash
pnpm tauri:build:windows
```

### 8.3 CI

`.github/workflows/ci.yml`：

- 触发：`push` 到 `main`、`pull_request`；
- Linux (`ubuntu-22.04`)：
  - 安装 Tauri 依赖（含 `xvfb`、`dbus-x11`）；
  - `pnpm install --frozen-lockfile`；
  - `pnpm build`；
  - `xvfb-run cargo test`；
  - `cargo clippy --all-targets -- -D warnings`；
  - 构建 deb / AppImage / rpm；
  - Xvfb 冒烟启动；
  - 失败时把日志末尾和 `error/panic` 行写入 check-run 注解；
  - 上传 `linux-bundles`。
- Windows (`windows-latest`)：
  - `cargo check` / `cargo clippy`；
  - NSIS 打包并上传。

**历史 CI 记录：** 代码基线 `3fc4578` 的 run 15 全绿。之后的 `d1013fb`、`867c5f4`、`47f5897`、`1c77d9e` 仅改文档 / 忽略规则。本轮提交包含代码与迁移变更，必须重新观察对应提交的 Actions，不能沿用旧 CI 结论。

---

## 9. 已验证 vs 未验证

### 已验证

- Linux 编译、单元测试、clippy（CI，Xvfb）。
- deb / AppImage / rpm 打包（CI）。
- X11 下 Xvfb 启动冒烟（CI）。
- Windows `cargo check` / clippy / NSIS 打包（CI）。
- 平台探测的纯逻辑单元测试：
  - `classify_session_prefers_explicit_xdg_type`
  - `classify_session_falls_back_to_display_vars`
  - `classify_session_ignores_blank_xdg_type`
  - `env_flag_treats_zero_and_empty_as_off`
  - `shortcut_backend_requires_wayland_opt_in_and_dbus`
  - layer-shell 角落计算 `corner_presets_stay_inside_monitor`
  - EIS 负坐标拒绝 `negative_absolute_coordinates_are_rejected_before_dispatch`
  - `os_control` 按键解析 / 审批 / AUTO 覆盖等测试。

### 未验证（关键缺口）

- 真实 GNOME / KDE Plasma / Sway / Hyprland 上的 P3.1–P3.4。
- XDG 门户的实际授权流程、取消 / 拒绝 / 会话关闭。
- layer-shell 在多显示器、分数缩放、不同合成器上的位置与拖拽。
- EIS 在真实桌面上的点击 / 键盘 / 组合键 / xkb 布局。
- XWayland 截图在纯 Wayland、无 XWayland、多屏下的表现。
- Windows 真实桌面回归（CI 只能证明编译和测试）。
- AppImage 在宿主机的门户 app ID 解析（desktop 文件不写入宿主机）。

---

## 10. 新机器接手步骤

1. **克隆仓库**

   ```bash
   git clone git@github.com:Misakazunami/kagami-no-konata.git
   cd kagami-no-konata
   git log -5 --oneline
   git status --short --branch
   ```

2. **安装工具链**
   - Node.js 22 LTS；
   - pnpm 12（仓库 CI 使用 pnpm 12）；
   - Rust stable（与 CI 一致，不在此声明最低版本）；
   - 按 8.1 安装 Linux 构建依赖；
   - 如需 layer-shell 实机测试，安装 `libgtk-layer-shell0`。

3. **可选：Cargo 镜像**
   如果新机器访问 crates.io 慢，在 `src-tauri/.cargo/config.toml` 配置镜像；该目录已被忽略，不要提交。

4. **恢复依赖并构建**

   ```bash
   pnpm install --frozen-lockfile
   pnpm build
   xvfb-run -a cargo test --manifest-path src-tauri/Cargo.toml
   cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
   pnpm tauri:build:linux
   ```

5. **X11 冒烟**

   ```bash
   dbus-run-session -- xvfb-run -a env \
     KONATA_SMOKE_TEST=1 \
     WEBKIT_DISABLE_DMABUF_RENDERER=1 \
     ./src-tauri/target/release/kagami-no-konata
   ```

6. **Wayland 实机验证**
   先装 `.deb`，再分别启用单个开关，避免多个实验能力互相干扰：

   ```bash
   KONATA_WAYLAND_SCREENSHOT=1 ./kagami-no-konata
   KONATA_WAYLAND_GLOBAL_SHORTCUTS=1 ./kagami-no-konata
   KONATA_WAYLAND_LAYER_SHELL=1 ./kagami-no-konata
   KONATA_WAYLAND_INPUT=1 KONATA_WAYLAND_SCREENSHOT=1 ./kagami-no-konata
   ```

   每次检查设置页平台说明、日志、能力字段是否与真实结果一致；把结果补进 `docs/linux.md` 的支持矩阵。

7. **提交前检查**

   ```bash
   git diff --check
   git status --short
   ```

   不要把 `src-tauri/.cargo/`、`src-tauri/target/`、`dist/` 或本地生成的安装包提交进去。

---

## 11. 下一步与验收标准

按优先级：

### P0：真实 Wayland 验证 P3.3 layer-shell

**目标：** 在 Sway 或 Hyprland（wlroots 系）上确认 layer-shell 路径可用，在 GNOME 上确认明确失败。

验收：

- [ ] 启动日志和设置页显示 layer-shell 已就绪 / 未就绪，原因具体；
- [ ] 预设角落（左上/中上/右上/左下/中下/右下）位置正确，窗口不超出显示器；
- [ ] 悬浮窗在 Top 层，高于普通窗口，不挤占工作区；
- [ ] Pointer Capture 拖拽能改变位置，松开后不漂移；
- [ ] 拖拽到边缘时被 clamp，不出现负边距 / 越界；
- [ ] GNOME/Mutter 上能力保持 false，应用仍可启动，悬浮窗按合成器默认摆放；
- [ ] 缺 `libgtk-layer-shell.so.0` 时能力 false，有明确安装提示。

### P0：真实 Wayland 验证 P3.4 EIS

**目标：** 在至少一个支持 RemoteDesktop `ConnectToEIS` 的桌面（KDE Plasma 6 / GNOME 较新版本 / wlroots + 门户后端）上确认授权、输入和安全门控。

验收：

- [ ] 首次启动弹出系统远程控制授权；拒绝后能力 false，聊天仍可用；
- [ ] 授权成功后 `input-injection-status` 为 available，设置页显示“EIS 已连接”；
- [ ] 启用截图并成功截图后，`mouse_click` 能点击正确位置；
- [ ] 未启用截图 / 未截过屏时，`mouse_click` 明确失败，键盘输入仍可用；
- [ ] 键盘输入和 `ctrl+s` / `alt+tab` 等组合键可用；
- [ ] 会话 AUTO 或免审批名单不能绕过每次 `os_control` 审批；
- [ ] `activate_window` 明确失败，不谎称已切换；
- [ ] 负绝对坐标被拒绝；分数缩放下的偏差被记录；
- [ ] 用户关闭门户会话 / 输入线程崩溃后能力写回 false，工具报明确错误；
- [ ] 命令超时后不会补执行。

### P1：真实 Wayland 验证 P3.1 / P3.2

验收：

- [ ] 只读截图：首次授权、20 秒超时、拒绝、重复调用在途拒绝、纯 Wayland 无 XWayland 时能力 false；
- [ ] `look_at_screen` 注入的是当前屏幕，不是旧图 / 黑屏；
- [ ] 多显示器 / 分数缩放偏差记录到 `docs/linux.md`；
- [ ] 门户快捷键：绑定成功前能力 false，确认后 true；
- [ ] `Ctrl+Shift+K` 能切换主窗口；用户在系统设置改键后设置页显示新 trigger；
- [ ] 取消 / 拒绝 / 会话关闭都明确提示；
- [ ] AppImage / 未安装二进制在 GNOME 50+ 下的 app ID 行为记录清楚。

### P1：Windows 回归

- [ ] `cargo test` / clippy / NSIS 打包通过；
- [ ] Windows 真实桌面：主窗口、悬浮窗、托盘、全局快捷键、截图、`os_control`、关闭行为与改动前一致；
- [ ] 确认没有把 Linux 目标依赖或 Wayland 代码路径带进 Windows 构建。

### P2：文档与工程收尾

- [x] 统一 `docs/linux.md` 中“运行时 opt-in / feature gate”的表述：已统一为环境变量 + 运行时探测口径，不引入 Cargo feature。
- [ ] 把真实测试结果补进 `docs/linux.md` 支持矩阵。
- [ ] 上游 `screenshots` 修复后，评估删除 `vendor/screenshots` 与 `[patch.crates-io]`。
- [ ] 如确认 GNOME 永远不支持 layer-shell，考虑在设置页更醒目地提示“请用 X11 或 wlroots 系”。
- [ ] 评估多显示器 layer-shell（选择显示器 / 负坐标）与 EIS 负坐标支持，但不要在没有实机的情况下贸然实现。

---

## 12. 已知坑与排查

| 现象 | 原因 / 处理 |
|---|---|
| 悬浮窗不能定位 | 未设 `KONATA_WAYLAND_LAYER_SHELL=1`；合成器不支持 layer-shell；缺 `libgtk-layer-shell.so.0`；窗口已 realize（初始化必须在首次 show 前） |
| layer-shell 在 GNOME 不可用 | Mutter 不支持 `zwlr_layer_shell_v1`，这是预期行为；改用 X11 或 Sway/Hyprland |
| 拖拽不跟手 | WebKitGTK 在 Wayland 下指针增量不稳定；改用预设角落，或检查 Pointer Capture 是否成功 |
| 门户快捷键一直“未就绪” | 未设开关；无 `DBUS_SESSION_BUS_ADDRESS`；桌面没实现 GlobalShortcuts；GNOME 50+ 缺 `.desktop` app ID；用户取消 |
| EIS 一直不可用 | 未设 `KONATA_WAYLAND_INPUT=1`；无 DBus；桌面不支持 `ConnectToEIS`；用户拒绝；线程 panic / 会话关闭 |
| EIS 点击被拒绝 | 没启用 `KONATA_WAYLAND_SCREENSHOT=1`，或还没成功截过屏；这是安全策略，不是 bug |
| EIS 键盘中文失败 | 合成器 xkb keymap 限制；非 ASCII 可能失败，需明确报错，必要时改用 X11 |
| EIS 点击位置偏 | 分数缩放 / HiDPI 坐标换算；记录环境与缩放比例，X11 仍是完整支持基线 |
| 截图失败 | 纯 Wayland 无 XWayland；缺 `DISPLAY` / DBus；首次授权被拒；多屏几何不一致 |
| 托盘不显示 | GNOME 需 AppIndicator 扩展；KDE/XFCE 需 StatusNotifierWatcher；应用仍可用快捷键/重启恢复 |
| 中文方框 | 安装 `fonts-noto-cjk`；检查 `fc-list :lang=zh` |
| AppImage 不能启动 | 缺 FUSE2；Ubuntu 22.04 装 `libfuse2`，24.04 装 `libfuse2t64`，或 `--appimage-extract-and-run` |
| NVIDIA 黑屏 / WebGL 异常 | 自动设置 `WEBKIT_DISABLE_DMABUF_RENDERER=1`；仍异常用 `KONATA_WEBKIT_SAFE=1` |
| Unix 进程组测试挂起 | 相关异步测试必须放进 Tokio runtime；CI 已修正，不要改回同步测试 |
| CI 里截图 / 门户 / EIS 测试失败 | Xvfb 只提供 X11 显示，不提供真实 Wayland 合成器 / 门户；这些能力只能实机验证，不要为此伪造 mock 通过 |

---

## 13. 最近提交（用于定位上下文）

```text
1c77d9e docs: 添加换机 agent 交接文档
47f5897 docs: 在项目结构中补充 vendor 补丁说明
867c5f4 docs: 同步 README 与 .gitignore 到 P3.3/P3.4
d1013fb docs: 说明 EIS 键盘输入受 xkb keymap 限制
3fc4578 fix(linux): 修正 clippy explicit_auto_deref 并格式化 layer-shell 绑定   ← CI run 15 全绿
294cb4d docs: 补充 EIS 分数缩放限制与 AUTO 例外说明
38b2b00 docs(linux): 补充 EIS 依赖与提示词能力描述
fd4f701 fix(linux): 修正 CI 暴露的 Unix 测试与 P3.3/P3.4 边界问题
85dd855 feat(linux): Wayland EIS 键鼠注入（P3.4）
1664359 feat(linux): Wayland layer-shell 悬浮窗定位与自由拖拽（P3.3）
0c84a06 fix(linux): vendor screenshots 修复新版 Rust 下的 Linux 构建
2a2a000 fix(ci): 记录 Linux 构建日志并写入失败注解
7ee6e02 fix(ci): 修正 pnpm workspace 配置并统一 pnpm 12
```

更早的 P0–P3.2 提交可用 `git log --oneline --all` 查看。

---

## 14. 相关文档

- [`README.md`](../README.md)：项目介绍、功能、构建、安全说明、项目结构。
- [`README_EN.md`](../README_EN.md)：英文版。
- [`docs/linux.md`](linux.md)：Linux 支持矩阵、构建、运行依赖、Wayland 限制、环境变量、排查。
- [`.github/workflows/ci.yml`](../.github/workflows/ci.yml)：CI 细节。
- `src-tauri/vendor/screenshots/`：临时 vendor 补丁，注意上游修复后清理。

---

## 15. 交接检查清单

新 agent 开始工作前：

- [ ] `git status` 干净，HEAD 与本文快照一致（或已知差异）。
- [ ] `pnpm install --frozen-lockfile` 成功。
- [ ] `pnpm build` 成功。
- [ ] `cargo test` / `clippy` 成功。
- [ ] 能启动 X11 冒烟。
- [ ] 明确当前机器有没有 Wayland 实机 / 门户 / layer-shell 运行库。
- [ ] 明确“CI 通过”不等于“Wayland 实机通过”。

完成任何 P3 修复后：

- [ ] 更新 `docs/linux.md` 的支持矩阵与限制。
- [ ] 如改变能力语义，同步 `src/types/platform.ts`、`src/types/events.ts`、`SettingsPage.tsx`。
- [ ] 如改变安全策略，补 `os_control` / `runner` 测试。
- [ ] 跑 Linux + Windows CI，确认没有回归。
- [ ] 不要提交本地镜像配置、构建产物或安装包。
