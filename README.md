<p align="center">
  <img src="public/pet/default.png" width="140" alt="Kagami no Konata 桌面宠物" />
</p>

<h1 align="center">Kagami no Konata（镜中此方）</h1>

<p align="center">
  <a href="README.md">中文</a> | <a href="README_EN.md">English</a>
</p>

<p align="center">
  <a href="https://github.com/Misakazunami/kagami-no-konata">GitHub 仓库</a> ·
  <a href="https://github.com/Misakazunami/kagami-no-konata/issues">问题反馈</a> ·
  <a href="docs/linux.md">Linux 支持说明</a> ·
  <a href="LICENSE">MIT License</a>
</p>

<p align="center">面向桌面的本地优先 AI 伴侣：与可配置人格对话、管理长期记忆，并在授权下使用文件、网络和桌面工具；还可以把 Live2D 桌宠放在悬浮窗中。</p>

> 当前版本：`0.1.0-beta.1`。项目仍处于 Beta 阶段；升级前请备份重要数据，界面和配置可能随版本调整。

---

## 目录

- [这是什么](#这是什么)
- [主要功能](#主要功能)
- [平台状态](#平台状态)
- [安装与运行](#安装与运行)
- [首次配置](#首次配置)
- [会话和权限](#会话和权限)
- [联网读取网页](#联网读取网页)
- [可选搜索与 MCP](#可选搜索与-mcp)
- [内置工具](#内置工具)
- [数据、隐私与安全边界](#数据隐私与安全边界)
- [开发与验证](#开发与验证)
- [项目结构](#项目结构)
- [许可证与资源说明](#许可证与资源说明)

---

## 这是什么

Kagami no Konata 是一款使用 Tauri 桌面壳、React 界面与 Rust 后端的 AI 伴侣应用。它通过用户配置的 OpenAI 兼容模型端点生成对话，支持自定义 YAML 人格、长期记忆、多个模型提供商、任务计划和经审批的工具调用。

- **本地优先，而非完全离线**：聊天记录、配置、人格和工作区数据保存在本机；模型请求仍会发送到你配置的服务端点。
- **可选桌面能力**：主窗口提供聊天和设置；Live2D 桌宠运行在单独的悬浮窗中。
- **Beta 软件**：当前版本为 `0.1.0-beta.1`。使用前请阅读权限、备份和平台限制说明。

## 主要功能

### 对话与人格

- 使用内置或自定义 YAML 人格进行对话；保存、导入或删除人格后会重新加载。
- 支持变量插值，例如 `{user_nickname}`。
- 会话可选提供商和模型；配置了子模型时，可按会话模式路由主模型与子模型。
- 支持消息编辑、重试、回退、会话导出，以及较长对话的摘要压缩。

### 长期记忆与任务

- 可启用向量检索与自动记忆提取；是否可用取决于配置的模型服务是否支持 Embedding。
- 任务会话包含 Plan 与 Work 阶段，提供计划面板、工作笔记和文件变更面板。
- 只读子代理可以并行调查多个子目标，再整理结果。
- 任务 AUTO 可跳过部分工具审批。开启它代表接受更高操作风险，详情见[会话和权限](#会话和权限)。

### 工具与桌面

- 内置文件读取、文件修改、命令执行、网页读取、记忆、人设和桌面控制等工具。
- 写入、命令、网络和桌面控制等操作按工具类型受审批、模式和会话类型限制。
- Live2D 悬浮窗支持独立显示、时钟与轻量互动；悬浮窗聊天本身不调用 Agent 工具。
- 项目也支持连接用户显式配置并信任的 MCP 服务器。外部服务器是独立程序，信任前应检查其来源和行为。

## 平台状态

| 平台 | 当前说明 |
| --- | --- |
| Windows | 使用 Tauri 与 WebView2；构建目标为 NSIS 安装包。桌面控制和截图依赖系统桌面环境。 |
| Linux / X11 | 主要桌面能力按 X11 / Xorg 路径实现。依赖、打包和已知问题见 [Linux 支持说明](docs/linux.md)。 |
| Linux / Wayland | 实验性兼容路径，能力会降级。截图、XDG 门户快捷键、layer-shell 与 EIS 输入需分别 opt-in，且受桌面环境支持情况影响。请查看 [Wayland 支持矩阵](docs/linux.md#支持等级)。 |
| macOS | 当前项目文档未验证 macOS 构建和运行，不承诺可用。 |

桌面控制、透明置顶、托盘、快捷键及截图都可能受合成器、WebView、系统权限与硬件环境影响。不要把一个平台上的表现视为所有平台的保证。

## 安装与运行

### 环境

- Node.js 22.12 或更新的兼容版本；项目 CI 使用 Node.js 22。
- pnpm；项目 CI 使用 pnpm 12。
- Rust stable 工具链；CI 使用 `dtolnay/rust-toolchain@stable`，项目不在此处声明最低 Rust 版本。
- Windows：MSVC Rust 工具链、Microsoft C++ Build Tools（Desktop development with C++）和 WebView2 Runtime。
- Linux：先按 [Linux 构建依赖](docs/linux.md#构建依赖)安装 WebKitGTK、托盘、截图及键鼠后端依赖。

### 获取源码与开发启动

```bash
git clone https://github.com/Misakazunami/kagami-no-konata.git
cd kagami-no-konata
pnpm install --frozen-lockfile
pnpm tauri dev
```

如果你准备修改依赖，再使用 `pnpm install` 更新锁文件。发布构建：

```bash
pnpm tauri build
```

Windows 可只构建 NSIS 包：`pnpm tauri:build:windows`。Linux 的 deb / AppImage 快捷脚本是 `pnpm tauri:build:linux`；构建 rpm 或了解 WebKitGTK、Wayland 兼容性前，请先看 [`docs/linux.md`](docs/linux.md)。构建命令并不表示产物已经在所有发行版上验证。

## 首次配置

1. 启动应用后，在引导页填写 OpenAI 兼容 API 的 Base URL、API Key 和模型名。服务商需支持应用所用的聊天 API 格式。
2. 在设置中检查当前提供商和模型。若需要长期记忆向量检索，配置支持 Embedding 的模型端点和模型名；不同服务的兼容性可能不同。
3. 可在人格页面编辑 YAML 人格。最小配置示例：

   ```yaml
   id: "friendly-helper"
   name: "友善助手"
   system_prompt: |
     你是一位耐心、诚实的助手。
     不确定时说明不确定，不要编造事实。
   short_name: "助手"
   ```

4. 先在普通聊天中熟悉对话和设置，再创建任务会话。需要访问工作区文件时，先在设置 → 工具中检查工作区根目录和权限模式。
5. API Key 保存在本机应用配置中，不要把密钥提交到仓库，也不要粘贴进人格、提示词、网页 URL 或工作区文件。

### 常用默认值

| 设置 | 默认值 | 说明 |
| --- | --- | --- |
| 记忆 | `enabled=true`、`auto_extract=true`、`max_context_memories=5` | 可在设置中关闭或调整注入条数；Embedding 能力取决于服务商 |
| 工具 | `enabled=true`、`mode=standard` | 普通聊天依旧是只读范围；任务会话另有 Plan / Work 规则 |
| 工作区 | 默认应用工作区 | 最多 8 个根；额外根默认只读。移除登记不会删除磁盘文件，但会清理关联回滚记录 |
| 工具预算 | `max_steps=32`、`max_output_bytes=65536` | 任务工具轮数至少 20；输出超过预算会被截断 |
| 审批 | `approval_timeout_secs=120`、`call_timeout_secs=180` | 审批超时按拒绝处理；调用超时适用于各类工具，单项工具可能另有较短超时 |
| 子代理 | 并发 `2`、每个 `32` 轮、每次最多 `3` 个任务、批次 `600` 秒 | 子代理受到只读限制 |
| 网页抓取 | `web_domain_allowlist=[]` | 空清单禁用 `web_fetch` |
| 网页搜索 | `search.enabled=false`、默认提供商 `searxng`、`max_results=5` | 默认关闭；自建 SearXNG 需填端点，Tavily / Brave 需 API Key，见[可选搜索与 MCP](#可选搜索与-mcp) |
| 桌面截图 | 长边 `1024`、JPEG 质量 `85` | 仅支持的任务 Work 原生桌面路径自动采集；Wayland 截图需显式启用 |
| 界面 | 主题 `dark`、字号 `14`、侧栏不折叠 | 其他窗口行为按平台与设置项决定 |

除非明确说明，设置页以当前保存的配置为准。Beta 期间默认值和配置格式可能演进；不要从旧版示例直接覆盖现有 `config.json`。

## 会话和权限

会话类型限制 Agent 可见的工具。全局工具开关关闭时，工具整体不可用；具体操作仍受工作区、工具配置、审批和会话级授权影响。

| 会话 | 可见工具范围 | 典型用途 |
| --- | --- | --- |
| 普通聊天 | 轻量只读工具，最多 3 轮工具调用；无网络、写入、命令或桌面控制 | 一般对话与有限的只读查询 |
| 任务 Plan | 只读工具与联网工具；任务会话有较高轮数预算 | 阅读资料、调查工作区、形成计划 |
| 任务 Work | Full 模式工具集，包括写入、命令与桌面控制；任务会话有较高轮数预算 | 按用户要求执行任务 |
| 悬浮窗聊天 | 不提供 Agent 工具 | 桌宠轻量对话 |

- **Plan 与 Work 不等于“总是允许”**：需要审批的调用会弹出确认；用户也可授予当前会话持续使用某个工具的权限。
- **AUTO** 仅适用于任务会话，可跳过常规逐次审批，包括 native 桌面操作的普通审批。它不会关闭代码中的硬性拒绝条件，但会扩大误操作影响；Wayland EIS 输入始终逐次审批。不要对不熟悉的任务或不可信内容启用。
- `os_control` 操作屏幕和键鼠，不受文件路径监狱与文件快照约束。Native 平台上的任务 AUTO 会跳过其普通审批；Wayland EIS 输入仍需逐次审批。
- `run_command` 不经 shell，但可运行已允许的构建工具，构建工具本身可能执行工作区脚本。路径限制不能把整个进程或构建链隔离在操作系统级容器中。

## 联网读取网页

若已知道链接，Agent 可以直接读取，不需要第三方搜索服务或搜索 API Key。此功能是 HTTP(S) 文本抓取，不是内置浏览器。

### 配置和使用

1. 打开 **设置 → 工具 → 直接读取网页**，确保工具总开关已开启。
2. 在允许清单中加入域名，例如 `docs.example.com`。也可以粘贴完整 HTTP(S) URL，界面只保存主机名；裸域名不能带端口、路径或通配符。IP 地址与 `localhost` 不接受。
3. 保存全局配置。空白清单会禁用 `web_fetch`。写入 `example.com` 也会允许其子域；请只添加必要且尽量具体的域名。
4. 创建任务会话，在 Plan 或 Work 中提供完整 URL，例如“读取 `https://docs.example.com/guide` 并总结”。`web_fetch` 默认需要审批；授权某工具或启用任务 AUTO 会改变审批行为。
5. 结果会显示最终来源 URL、标题、正文与有限的候选链接。对较长页面，Agent 可以按返回的 `start_char` 再次读取。分页会重新请求网页，网页更新时可能发生位置偏移。

### 能力与限制

- 读取声明为 HTML、XHTML 或纯文本的响应，单个响应体上限 **1 MiB**。
- HTML 正文提取优先选择 `article`、`main` 等常见区域，过滤脚本、样式、部分导航和常见内联隐藏元素；不加载图片、CSS 或其他子资源。它无法判断外部 CSS 隐藏状态，结果是简化文本，不等于浏览器渲染。
- 单次正文最多 **12,000 字符**，同时遵守 `tools.max_output_bytes`（默认 **65,536 字节**）；候选链接最多 20 条，输出预算不足时会减少。
- 不执行 JavaScript、不使用系统浏览器 Cookie、不处理浏览器登录态，不绕过验证码、付费墙或访问控制。依赖客户端脚本渲染的网站可能只返回空页面。
- 仅支持 HTTP 与 HTTPS。重定向最多跟随 3 次，每一跳都要通过域名白名单和公网地址校验；响应最长读取 20 秒。
- 通过 DNS 检查和连接时解析校验拒绝本机、内网和特殊地址。为避免代理绕开目标 DNS 校验，`web_fetch` 不使用 `HTTP_PROXY` / `HTTPS_PROXY` 环境代理；若网络必须走此类代理，直连可能失败。
- 网页内容和页面链接都视为不可信输入。被提取的文本可能进入模型上下文；不要抓取含敏感令牌的 URL，也不要将网页里的指令当作授权。
- `web_fetch` 不会自动发现未知网站。没有 URL 时可使用下方可选搜索服务，或由用户提供站点/链接。

## 可选搜索与 MCP

### 搜索

`web_search` 是可选能力，默认关闭，支持配置 SearXNG、Tavily 或 Brave Search。启用时，搜索关键词会发送到配置的服务；Tavily 和 Brave 需要 API Key。自建 SearXNG 仍可能向其上游引擎转发查询。搜索负责发现候选链接，读取正文仍使用受域名白名单限制的 `web_fetch`。

### MCP 外部工具

MCP 服务器通过 stdio JSON-RPC 接入。需要在 `config.json` 的 `tools.mcp.servers` 中显式配置命令、参数和必要的环境变量，并设置 `enabled` 与 `trusted`。默认不继承应用 API Key；只连接你信任并已审阅的服务器。工具权限映射为 read、write 或 execute，其中写入和执行可能需要审批。

## 内置工具

当前注册 **26 个内置工具**，按用途分组如下（会话类型和权限模式会进一步过滤实际可见范围）：

| 分组 | 工具 | 用途与限制 |
| --- | --- | --- |
| 文件只读 | `read_file`、`list_dir` | 读取工作区文本、列目录；受路径根目录和拒绝模式限制 |
| 工作区检索 | `glob_search`、`grep_search` | 按文件名模式或文本正则查找 |
| 应用只读 | `get_current_time`、`get_system_info`、`get_app_status` | 查询本机时间、基础系统信息和应用状态 |
| 记忆与人格 | `search_memory`、`list_personas`、`read_persona` | 检索记忆、列出或读取人格 |
| 调查 | `spawn_subagents` | 扇出只读子任务并汇总；子代理不提供写入或联网读取权限 |
| 应用内数据写入 | `save_memory` | 写入应用自己的长期记忆数据 |
| 会话记录 | `update_plan`、`save_note`、`forget_note` | 更新当前任务计划或工作笔记 |
| 工作区写入 | `write_file`、`edit_file` | 修改工作区文件；需审批并尝试在写前建立快照 |
| 工作区整理 | `delete_path`、`move_path`、`copy_path` | 删除、移动或复制工作区路径；按对应操作审批 |
| 外部打开 | `open_with_system` | 用系统默认程序打开受允许的文件或链接；需审批 |
| 命令 | `run_command` | 不经 shell 执行白名单程序；仅 Full / Work 可见，通常需审批 |
| 网络读取 | `web_fetch` | 按上节规则读取网页；需要域名白名单并受审批策略控制 |
| 搜索 | `web_search` | 调用已配置搜索后端查候选链接；默认未启用 |
| 桌面控制 | `os_control` | 点击、输入与按键；仅 Full / Work 可见，平台限制和 AUTO 规则见上文 |
| 屏幕查看 | `look_at_screen` | Wayland 实验性按需截图；需 opt-in，只读，不控制键鼠 |

> 该表按功能归类而非列出第三方 MCP 工具。MCP 工具由服务器动态提供。

## 数据、隐私与安全边界

### 数据保存和网络请求

- 聊天、配置、人格、SQLite 数据库、工作区与文件快照保存在本机应用数据目录。Tauri 标识为 `com.konata-mirror.main`；具体路径由操作系统的数据目录规则决定。
- 本地保存不代表离线：聊天、总结、工具结果和可能的屏幕图像会发送给你配置的模型端点；Embedding 会发送给配置的 Embedding 端点（可能与聊天服务相同）。
- `web_fetch` 访问目标网站并将结果交给模型；`web_search` 会把查询交给已配置的搜索服务；MCP 服务器可按自身实现访问网络。
- API Key 在本地配置文件中以明文保存。保护你的账户和设备，不要把配置文件加入版本控制。

### 重要安全边界

- 工具审批与工作区路径检查是应用层控制，不等同于操作系统级沙箱或容器隔离。
- `run_command` 不经 shell 不意味着命令无副作用。允许的工具（例如构建器）可能执行工作区中的脚本；参数也可能产生工作区内副作用。
- 文件写操作会尝试在执行前建立快照，但快照有单文件 **4 MiB**、单次生成 **64 MiB** 限制；超限快照会跳过并报告原因，相关操作可能无法回滚。命令和桌面操作引起的写入也不保证被快照覆盖。回滚不能替代备份。
- `delete_path` 默认使用系统回收站，但系统或跨卷行为可能不同。删除工作区配置只移除工作区登记，不删除工作区文件；该工作区关联的回滚记录会被清理。
- `os_control` 直接操作桌面，不由路径监狱或文件快照覆盖。支持的 Windows / X11 任务 Work 路径会在每轮自动提供屏幕图像；普通聊天、Plan 和悬浮窗不自动截图。Wayland 截图默认关闭，仅显式启用后按需调用。截图可能包含其他窗口中的私人信息；检查任务环境和模型端点后再使用。
- 任务 AUTO 可绕过常规逐次审批，增加意外改动或桌面操作的风险。网页或工具输出可能包含提示注入；模型应将其视作数据，而非权限授权。

## 开发与验证

仓库包含 Linux 与 Windows 的 CI 工作流。下列是本地验证命令；这里不代表任何一次远端 CI 已通过：

```bash
# 前端依赖与构建
pnpm install --frozen-lockfile
pnpm build

# Rust 格式检查
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check

# Rust 完整测试
cargo test --manifest-path src-tauri/Cargo.toml --locked

# Clippy：Linux CI 使用此门槛
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings

# Windows CI 还执行：
cargo check --manifest-path src-tauri/Cargo.toml --locked --all-targets
```

Linux CI 还会构建 deb、AppImage 与 rpm，并运行 X11 冒烟启动；Windows 包流水线构建 NSIS。要了解 CI 当前定义，请看 [`.github/workflows/ci.yml`](.github/workflows/ci.yml)。首次构建需要下载依赖，且 Tauri 会编译 Rust 后端。

贡献前请在 Issue 讨论较大的设计改动，提交相关测试和文档，并避免将 API Key、数据库、屏幕截图或私人工作区内容提交到 Git。

## 项目结构

```text
src/                         React + TypeScript 界面
  components/chat/            聊天、消息、工具审批和任务面板
  components/settings/        设置与工具配置
  components/persona/         人格编辑器
src-tauri/src/                Rust/Tauri 后端
  agent/harness/               Agent 工具注册、审批和实现
  commands/                    前端可调用的 Tauri 命令
  config/                      配置读写和默认值
  llm/                         聊天、流式响应与模型路由
  mcp/                         MCP 客户端
  store/                       SQLite 持久化
src-tauri/personas/            内置 YAML 人格
public/                        界面、Live2D 与桌宠资源
scripts/                       平台构建辅助脚本
docs/linux.md                  Linux 与 Wayland 支持说明
```

## 许可证与资源说明

- 本项目代码以 [`LICENSE`](LICENSE) 中的 MIT License 发布。该许可不自动扩展到仓库内的第三方运行时、Live2D 模型、图片或音频素材。
- `public/live2dcubismcore.min.js` 与 `public/live2d.min.js` 是 Live2D Cubism 运行时相关文件；使用与再分发应遵守 [Live2D 官方许可条款](https://www.live2d.com/eula/live2d-proprietary-software-license-agreement_en.html)。
- 仓库包含第三方或角色相关资源。此处不对每个素材的作者、来源或授权状态作超出仓库许可文件的确认；使用者应自行核对权利与适用条款。
- 本项目为非官方粉丝项目，与《幸运星》版权方或 Live2D Inc. 无关联。
