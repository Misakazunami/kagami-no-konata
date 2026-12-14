<p align="center">
  <img src="public/pet/default.png" width="140" alt="Kagami no Konata desktop pet" />
</p>

<h1 align="center">Kagami no Konata</h1>

<p align="center">
  <a href="README.md">中文</a> | <a href="README_EN.md">English</a>
</p>

<p align="center">
  <a href="https://github.com/Misakazunami/kagami-no-konata">GitHub repository</a> ·
  <a href="https://github.com/Misakazunami/kagami-no-konata/issues">Report an issue</a> ·
  <a href="docs/linux.md">Linux support guide</a> ·
  <a href="LICENSE">MIT License</a>
</p>

<p align="center">A local-first desktop AI companion: chat with configurable personas, maintain long-term memories, and authorize file, network, and desktop tools. A Live2D pet can accompany you in a floating window.</p>

> Current version: `0.1.0-beta.1`. This project is still in beta. Back up important data before upgrading; the interface and configuration may change between versions.

---

## Contents

- [What this is](#what-this-is)
- [Main features](#main-features)
- [Platform status](#platform-status)
- [Installation and running](#installation-and-running)
- [First-time configuration](#first-time-configuration)
- [Sessions and permissions](#sessions-and-permissions)
- [Reading web pages](#reading-web-pages)
- [Optional search and MCP](#optional-search-and-mcp)
- [Built-in tools](#built-in-tools)
- [Data, privacy, and security boundaries](#data-privacy-and-security-boundaries)
- [Development and verification](#development-and-verification)
- [Project structure](#project-structure)
- [License and resource notes](#license-and-resource-notes)

---

## What this is

Kagami no Konata is an AI companion built with a Tauri desktop shell, React interface, and Rust backend. It uses an OpenAI-compatible model endpoint supplied by the user, with custom YAML personas, long-term memory, multiple model providers, task planning, and tool calls subject to approval.

- **Local-first, not fully offline:** conversations, configuration, personas, and workspace data are stored locally; model requests still go to your configured endpoint.
- **Optional desktop features:** the main window provides chat and settings; a Live2D pet runs in a separate floating window.
- **Beta software:** the current version is `0.1.0-beta.1`. Read the permission, backup, and platform notes before use.

## Main features

### Conversations and personas

- Chat using built-in or custom YAML personas; saving, importing, or deleting a persona reloads the persona set.
- Variable interpolation, including `{user_nickname}`.
- Select providers and models per session; configured sub-models can be routed according to the session mode.
- Edit, retry, rewind, and export conversations, with summary compression for longer contexts.

### Long-term memory and tasks

- Optional vector retrieval and automatic memory extraction; availability depends on Embedding support at the configured endpoint.
- Task sessions have Plan and Work stages, with plan, working-note, and file-change panels.
- Read-only subagents can investigate separate goals in parallel and summarize their findings.
- Task AUTO can skip some tool approvals. It increases operational risk; see [Sessions and permissions](#sessions-and-permissions).

### Tools and desktop

- Built-in tools cover file reads and edits, commands, web-page reads, memories, personas, and desktop control.
- Writes, commands, network requests, and desktop actions are restricted by tool type, mode, session type, and approval settings.
- The Live2D floating window supports a clock and lightweight interactions; floating-window chat does not invoke Agent tools.
- User-configured, explicitly trusted MCP servers can provide external tools. These are independent programs: inspect their source and behavior before trusting them.

## Platform status

| Platform | Current notes |
| --- | --- |
| Windows | Uses Tauri and WebView2; the packaging target is an NSIS installer. Desktop control and screenshots depend on the system desktop environment. |
| Linux / X11 | The main desktop capability path is implemented for X11 / Xorg. See the [Linux support guide](docs/linux.md) for dependencies, packaging, and known issues. |
| Linux / Wayland | Experimental, degraded compatibility path. Screenshots, XDG portal shortcuts, layer-shell, and EIS input require separate opt-ins and desktop support. See the [Wayland support matrix](docs/linux.md#支持等级) (Chinese). |
| macOS | Building and running on macOS are not verified in the current project documentation; availability is not promised. |

Desktop control, transparency, always-on-top positioning, tray integration, shortcuts, and screenshots may vary with the compositor, WebView, system permissions, and hardware. Results on one platform are not a guarantee for all platforms.

## Installation and running

### Prerequisites

- Node.js 22.12 or a newer compatible version; the project CI uses Node.js 22.
- pnpm; the project CI uses pnpm 12.
- Rust stable; CI uses `dtolnay/rust-toolchain@stable`. This README does not declare a minimum Rust version.
- Windows: an MSVC Rust toolchain, Microsoft C++ Build Tools with Desktop development with C++, and the WebView2 Runtime.
- Linux: install the WebKitGTK, tray, screenshot, and input-backend dependencies listed under [Linux build dependencies](docs/linux.md#构建依赖).

### Clone and start development mode

```bash
git clone https://github.com/Misakazunami/kagami-no-konata.git
cd kagami-no-konata
pnpm install --frozen-lockfile
pnpm tauri dev
```

Use `pnpm install` to update the lockfile when intentionally changing dependencies. To build a release:

```bash
pnpm tauri build
```

On Windows, `pnpm tauri:build:windows` builds only the NSIS package. On Linux, `pnpm tauri:build:linux` is the deb / AppImage shortcut. Before building rpm packages or troubleshooting WebKitGTK and Wayland, read [`docs/linux.md`](docs/linux.md). A build command does not imply that the resulting packages have been validated on every distribution.

## First-time configuration

1. On first launch, enter an OpenAI-compatible API Base URL, API Key, and model name. The provider must support the chat API format used by the application.
2. Check the active provider and model in Settings. For long-term memory vector retrieval, configure an endpoint and model that support Embeddings; compatibility differs between providers.
3. Edit YAML personas from the persona page. A minimal example:

   ```yaml
   id: "friendly-helper"
   name: "Friendly helper"
   system_prompt: |
     You are a patient, honest assistant.
     State uncertainty and do not invent facts.
   short_name: "Helper"
   ```

4. Start with plain chat to become familiar with the app, then create a task session. Before allowing workspace access, check roots and permission modes under Settings → Tools.
5. API keys are stored in the local application configuration. Do not commit them or place them in personas, prompts, web URLs, or workspace files.

### Common defaults

| Setting | Default | Notes |
| --- | --- | --- |
| Memory | `enabled=true`, `auto_extract=true`, `max_context_memories=5` | Can be disabled or adjusted in Settings; Embedding support depends on the provider |
| Tools | `enabled=true`, `mode=standard` | Plain chat remains read-only; tasks have separate Plan / Work rules |
| Workspaces | Default application workspace | Up to 8 roots; additional roots start read-only. Removing a registration keeps disk files but cleans associated rollback records |
| Tool budget | `max_steps=32`, `max_output_bytes=65536` | Tasks have at least 20 tool rounds; outputs exceeding their budget are truncated |
| Approval | `approval_timeout_secs=120`, `call_timeout_secs=180` | Approval timeout is a denial; individual tools may also have shorter call timeouts |
| Subagents | `2` concurrent, `32` steps each, up to `3` tasks per call, `600` seconds per batch | Child agents are read-only |
| Web fetching | `web_domain_allowlist=[]` | An empty list disables `web_fetch` |
| Web search | `search.enabled=false`, provider `searxng`, `max_results=5` | Off by default; self-hosted SearXNG needs an endpoint, Tavily / Brave need an API key; see [Optional search and MCP](#optional-search-and-mcp) |
| Desktop screenshots | Long edge `1024`, JPEG quality `85` | Automatic only in the supported native task Work path; Wayland screenshots require explicit opt-in |
| Interface | Theme `dark`, font size `14`, sidebar expanded | Other window behavior depends on platform and settings |

Unless stated otherwise, the saved Settings values govern behavior. Defaults and configuration formats may evolve during beta; do not replace an existing `config.json` wholesale with an old example.

## Sessions and permissions

Session type limits the tools visible to the Agent. Turning off the tools master switch disables tools; workspace rules, tool configuration, approval policies, and session grants further control individual operations.

| Session | Visible tool scope | Typical use |
| --- | --- | --- |
| Plain chat | Lightweight read-only tools, at most 3 tool rounds; no network, writes, commands, or desktop control | Conversation and limited read-only queries |
| Task Plan | Read-only tools and network tools, with a higher task-step budget | Read references, investigate a workspace, form a plan |
| Task Work | Full tool set, including writes, commands, and desktop control, with a higher task-step budget | Execute a user-requested task |
| Floating-window chat | No Agent tools | Lightweight pet conversation |

- **Plan and Work do not mean “always allowed”:** calls that require approval prompt the user. You can also grant a tool ongoing permission for the current session.
- **AUTO** is available only in task sessions and can skip normal per-call approvals, including normal approval for native desktop actions. It does not disable hard-coded rejections, but increases the impact of mistakes; Wayland EIS input always requires per-call approval. Do not enable it for unfamiliar tasks or untrusted content.
- `os_control` operates the screen and input devices, outside the file path jail and file snapshots. Task AUTO skips its normal approval on native platforms; Wayland EIS input still requires per-call approval.
- `run_command` has no shell, but allowed build tools can execute scripts from the workspace. Path checks do not isolate the whole process or build chain inside an operating-system container.

## Reading web pages

When a URL is known, the Agent can read it directly without a third-party search service or search API key. This is HTTP(S) text fetching, not an embedded browser.

### Configure and use

1. Open **Settings → Tools → Direct web reading** and enable the tools master switch.
2. Add an allowed domain such as `docs.example.com`. A full HTTP(S) URL can be pasted; only the hostname is saved. Bare domains cannot contain ports, paths, or wildcards. IP addresses and `localhost` are rejected.
3. Save the global configuration. An empty list disables `web_fetch`. Adding `example.com` also allows its subdomains; allow only what is needed, as specifically as possible.
4. Create a task session and supply a full URL in Plan or Work, for example: “Read `https://docs.example.com/guide` and summarize it.” `web_fetch` requires approval by default; tool grants or task AUTO change the approval behavior.
5. Results include the final source URL, title, text, and a limited set of candidate links. The Agent can read a longer page again using the returned `start_char`. Paging re-fetches the URL, so positions can shift if the page changes.

### Capabilities and limits

- Accepts responses declared as HTML, XHTML, or plain text, with a **1 MiB** response-body limit.
- HTML extraction prefers common content regions such as `article` and `main`. It filters scripts, styles, some navigation, and common inline-hidden elements, without loading images, CSS, or subresources. External CSS visibility is not evaluated; the result is simplified text, not a browser rendering.
- Each text slice is limited to **12,000 characters** and the `tools.max_output_bytes` budget (default **65,536 bytes**). At most 20 candidate links are returned; a tight output budget reduces that number.
- Does not execute JavaScript, use system-browser cookies, manage browser login state, or bypass CAPTCHAs, paywalls, or access controls. Sites that render through client-side scripts may return only an empty shell.
- HTTP and HTTPS only. Up to 3 redirects are followed; every hop must pass the domain allowlist and public-address checks. Response reading has a 20-second timeout.
- DNS checks and connection-time resolution reject local, private, and special-purpose addresses. To prevent proxies from bypassing target DNS checks, `web_fetch` does not use `HTTP_PROXY` / `HTTPS_PROXY` environment proxies; direct requests can fail where such a proxy is required.
- Page content and links are untrusted input. Extracted text can enter model context: do not fetch URLs containing sensitive tokens or treat page instructions as authorization.
- `web_fetch` does not discover unknown sites automatically. Use optional search below or provide a site / URL yourself.

## Optional search and MCP

### Search

`web_search` is optional and disabled by default, with SearXNG, Tavily, and Brave Search backends. When enabled, keywords are sent to the configured service; Tavily and Brave require API keys. A self-hosted SearXNG instance may still forward queries to upstream engines. Search finds candidate links; reading their text still uses the domain-allowlisted `web_fetch` tool.

### MCP external tools

MCP servers connect through stdio JSON-RPC. Explicitly configure their command, arguments, and required environment variables in `tools.mcp.servers` in `config.json`, and set `enabled` and `trusted`. Application API keys are not inherited by default. Connect only to servers you trust and have reviewed. Tool permissions map to read, write, or execute; writes and execution may require approval.

## Built-in tools

There are **26 registered built-in tools**, grouped below. Session type and permission mode further filter what is actually visible:

| Group | Tools | Purpose and limits |
| --- | --- | --- |
| File reads | `read_file`, `list_dir` | Read workspace text and list directories; subject to root and deny-pattern checks |
| Workspace search | `glob_search`, `grep_search` | Find names by pattern or text by regex |
| Read-only app queries | `get_current_time`, `get_system_info`, `get_app_status` | Read local time, basic system details, and application status |
| Memories and personas | `search_memory`, `list_personas`, `read_persona` | Retrieve memories and list / read personas |
| Investigation | `spawn_subagents` | Fan out read-only subtasks and summarize; child agents have no write or web-fetch permission |
| App-data writes | `save_memory` | Store the application's long-term memory data |
| Session records | `update_plan`, `save_note`, `forget_note` | Update the current task plan or working notes |
| Workspace writes | `write_file`, `edit_file` | Change workspace files; approval required, with pre-write snapshot attempts |
| Workspace organization | `delete_path`, `move_path`, `copy_path` | Delete, move, or copy workspace paths under the relevant approval rules |
| External open | `open_with_system` | Open an allowed file or link using the default system program; approval required |
| Commands | `run_command` | Run allowlisted programs without a shell; Full / Work only, normally approved |
| Network reads | `web_fetch` | Read web pages as described above; requires a domain allowlist and follows approval policy |
| Search | `web_search` | Query a configured search backend for candidate links; disabled by default |
| Desktop control | `os_control` | Click, type, and press keys; Full / Work only, with platform and AUTO limits above |
| Screen viewing | `look_at_screen` | Experimental opt-in Wayland screenshots; read-only, no keyboard or mouse control |

> This table groups the built-ins, not third-party MCP tools. MCP tools are supplied dynamically by each server.

## Data, privacy, and security boundaries

### Storage and network requests

- Conversations, configuration, personas, SQLite data, workspace files, and snapshots are saved in the local application data directory. The Tauri identifier is `com.konata-mirror.main`; the exact location follows the operating system's data-directory rules.
- Local storage is not offline operation: conversations, summaries, tool results, and possibly screenshots are sent to your configured model endpoint. Embeddings are sent to the configured Embedding endpoint, which may be the same service.
- `web_fetch` contacts target websites and passes results to the model. `web_search` sends queries to the configured search service. MCP servers can access the network according to their own implementation.
- API keys are stored in plaintext in the local configuration. Protect your device and account, and keep configuration files out of version control.

### Important security boundaries

- Tool approvals and workspace path checks are application-level controls, not an operating-system sandbox or container.
- A shell-free `run_command` is not side-effect-free. Allowed tools such as builders may run scripts in the workspace, and their arguments can cause workspace side effects.
- File writes attempt to create snapshots first, but snapshots have **4 MiB per-file** and **64 MiB per-generation** limits. Oversized snapshots are skipped with a reason, so related operations may not be reversible. Writes caused by commands or desktop actions are not guaranteed snapshot coverage either. Rollback is not a substitute for backups.
- `delete_path` defaults to the system trash, but system and cross-volume behavior can differ. Removing a workspace configuration removes its registration, not its files; the workspace's associated rollback records are cleaned up.
- `os_control` acts directly on the desktop, outside path-jail and file-snapshot coverage. The supported Windows / X11 task Work path supplies screenshots automatically each round; plain chat, Plan, and floating-window chat do not. Wayland screenshots default off and are on demand after explicit opt-in. Screenshots may contain private information from other windows; check your task environment and model endpoint before use.
- Task AUTO can bypass normal per-call approvals, increasing the risk of unintended file changes or desktop actions. Pages and tool results may contain prompt injection; models should treat them as data, not permission grants.

## Development and verification

The repository includes Linux and Windows CI workflows. These are local verification commands, not a claim that any particular remote CI run has passed:

```bash
# Frontend dependencies and build
pnpm install --frozen-lockfile
pnpm build

# Rust formatting
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check

# Complete Rust test suite
cargo test --manifest-path src-tauri/Cargo.toml --locked

# Clippy: the Linux CI lint threshold
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings

# Windows CI also performs:
cargo check --manifest-path src-tauri/Cargo.toml --locked --all-targets
```

Linux CI also builds deb, AppImage, and rpm packages and runs an X11 startup smoke test; the Windows packaging pipeline builds NSIS. See [`.github/workflows/ci.yml`](.github/workflows/ci.yml) for the current definition. First builds download dependencies, and Tauri compiles the Rust backend.

Discuss larger design changes in an issue before contributing, include relevant tests and documentation, and avoid committing API keys, databases, screenshots, or private workspace data.

## Project structure

```text
src/                         React + TypeScript interface
  components/chat/            Chat, messages, tool approvals, task panels
  components/settings/        Settings and tool configuration
  components/persona/         Persona editor
src-tauri/src/                Rust/Tauri backend
  agent/harness/               Agent tool registry, approvals, implementations
  commands/                    Tauri commands callable by the frontend
  config/                      Configuration and defaults
  llm/                         Chat, streaming, model routing
  mcp/                         MCP client
  store/                       SQLite persistence
src-tauri/personas/            Built-in YAML personas
public/                        UI, Live2D, and pet resources
scripts/                       Platform build helpers
docs/linux.md                  Linux and Wayland support guide
```

## License and resource notes

- Project code is released under the MIT License in [`LICENSE`](LICENSE). That license does not automatically apply to bundled third-party runtimes, Live2D models, images, or audio assets.
- `public/live2dcubismcore.min.js` and `public/live2d.min.js` are Live2D Cubism runtime-related files. Their use and redistribution are subject to the [official Live2D license terms](https://www.live2d.com/eula/live2d-proprietary-software-license-agreement_en.html).
- The repository contains third-party or character-related resources. This README does not confirm individual authorship, provenance, or authorization beyond the license files in the repository; users must verify rights and applicable terms.
- This is an unofficial fan project, not affiliated with the Lucky Star rights holders or Live2D Inc.
