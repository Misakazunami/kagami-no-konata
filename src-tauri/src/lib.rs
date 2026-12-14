mod agent;
mod appdata;
mod commands;
mod config;
mod llm;
mod mcp;
mod memory;
mod persona;
mod platform;
mod store;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};

use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager};

use agent::chat_agent::ChatAgent;
use agent::dispatcher::AgentDispatcher;
use agent::harness::approve::{new_approval_map, ApprovalMap};
use agent::harness::tools::builtin_registry;
use config::types::{AppConfig, DEFAULT_WORKSPACE_DIR_NAME};
use llm::proxy::LlmProxy;
use persona::engine::PersonaEngine;
use store::chat_store::ChatStore;
use store::memory_store::MemoryStore;

/// 进行中的生成任务（注册到 `AppState::cancel_flags`，供 `stop_generation` 取消）
pub struct ActiveStream {
    pub session_id: String,
    pub cancel: Arc<AtomicBool>,
}

/// 全局应用状态
pub struct AppState {
    /// 用 `Arc` 共享：MCP 工具需要在每次调用前对照**实时配置**检查
    /// 服务器是否仍被信任/启用（用户在设置里撤销信任必须立即生效）
    pub config: Arc<Mutex<AppConfig>>,
    /// 共享 Agent 调度器（内部状态热更新，无需外层锁）
    pub dispatcher: Arc<AgentDispatcher>,
    /// 存储句柄用 `Arc` 包装：工具运行时需要在 `send_message` 的 async 流程里
    /// 长期持有它们（`Arc<Mutex<T>>` 的解引用与 `Mutex<T>` 完全一致，
    /// 既有的 `state.chat_store.lock()` 写法不受影响）
    pub chat_store: Arc<Mutex<ChatStore>>,
    pub memory_store: Arc<Mutex<MemoryStore>>,
    /// 共享人格引擎（聊天 Agent 与记忆/人设工具共用）
    pub personas: Arc<RwLock<PersonaEngine>>,
    /// 应用数据目录
    ///
    /// **启动后不可变，因此故意不加锁**：它与 `config` 曾经构成一对 ABBA 死锁
    /// （保存配置持 data_dir 等 config，而发消息/列工作区持 config 等 data_dir），
    /// 去掉这把锁后死锁从结构上消失，`config` 成为唯一需要排序的全局锁。
    pub app_data_dir: PathBuf,
    /// 进行中生成的取消标记（key = stream_id）
    ///
    /// 历史实现从未写入过这个字段，导致 `stop_generation` 与 `cancel` 完全是死代码。
    pub cancel_flags: Mutex<HashMap<String, ActiveStream>>,
    /// 等待用户决定的工具审批（key = approval_id）
    pub pending_approvals: ApprovalMap,
}

/// 创建工作区目录并写入标识文件
///
/// 放在应用数据目录下（`%APPDATA%/com.konata-mirror.main/workspace`）：
/// 这是一个天然受限的默认沙箱——工具无法通过 `..` 或符号链接逃到父目录
/// （父目录里放着 config.json 与 data.db）。
fn bootstrap_workspace(app_data_dir: &std::path::Path) -> std::io::Result<PathBuf> {
    let root = app_data_dir.join(DEFAULT_WORKSPACE_DIR_NAME);
    std::fs::create_dir_all(&root)?;

    let marker = root.join(".konata-workspace");
    if !marker.exists() {
        std::fs::write(&marker, "konata-mirror-workspace v1\n")?;
    }
    Ok(root)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 必须在 Tauri/GTK 初始化之前设置：GDK_BACKEND、WebKitGTK 兼容变量等。
    platform::apply_startup_env();

    tauri::Builder::default()
        // 单实例必须最先注册：Linux 通过 DBus 实现，第二次启动会聚焦已有窗口。
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .expect("Failed to get app data dir");

            // ─── 分家后的一次性数据迁移 ───
            //
            // 本应用此前与另一条开发线共用 bundle id `com.konata-mirror.app`，
            // 两套迁移编号互相污染（真实事故：`no such column: context_summary`）。
            // 现在 identifier 已经独立，但用户的聊天记录 / API Key / 人格 / 工作区
            // 都还在旧目录里，因此这里**只复制、不删除**地搬一次，
            // 否则用户会以为"数据全没了"。必须在 load_config 之前执行。
            if let Some(legacy_dir) = appdata::resolve_legacy_dir(&app_data_dir) {
                match appdata::migrate_legacy_data_dir(&app_data_dir, &legacy_dir) {
                    Ok(report) if report.performed => {
                        println!(
                            "[appdata] 已从旧数据目录迁移：{} → {}（{}）",
                            legacy_dir.display(),
                            app_data_dir.display(),
                            report.copied.join("、")
                        );
                        for note in &report.notes {
                            eprintln!("[appdata] 提示：{}", note);
                        }
                    }
                    Ok(report) => {
                        println!(
                            "[appdata] 跳过旧数据迁移（{}）",
                            report
                                .skipped_reason
                                .unwrap_or_else(|| "未知原因".to_string())
                        );
                    }
                    Err(e) => eprintln!("[appdata] 旧数据迁移失败（不影响启动）: {}", e),
                }
            }

            let app_config = config::load_config(&app_data_dir).expect("Failed to load config");

            let conn = store::db::init_db(&app_data_dir).expect("Failed to init database");
            let chat_store = Arc::new(Mutex::new(ChatStore::new(conn)));

            // 回收过期的工作区改动快照：快照里的文件是磁盘上的真实占用，
            // 用户每改一次文件就留一份，必须有自动回收。
            // 失败只记录：清理垃圾不该拦住应用启动。
            {
                let snapshots =
                    agent::harness::SnapshotStore::new(&app_data_dir, chat_store.clone());
                let pruned = snapshots.prune(agent::harness::snapshot::KEEP_DAYS);
                if pruned > 0 {
                    eprintln!("[snapshot] 已回收 {} 组过期文件快照", pruned);
                }
                // 只报告配置中缺失的工作区引用，不因配置恢复默认而清除回滚数据。
                if let Err(e) =
                    commands::tools::reconcile_workspace_references(&app_config, &chat_store)
                {
                    eprintln!("[workspace] 清理历史工作区引用失败（不影响启动）: {}", e);
                }
            }

            // 第二个连接不再执行迁移（migrations 只应运行一次），
            // 只应用 WAL / foreign_keys 等连接级 PRAGMA。
            let mem_conn =
                store::db::open_connection(&app_data_dir).expect("Failed to open memory db");
            let memory_store = MemoryStore::new(mem_conn);
            // 一次性回填旧格式记忆向量（JSON → 归一化 BLOB）
            memory_store
                .backfill_embeddings()
                .expect("Failed to backfill embeddings");

            // 共享人格引擎（内置 + 磁盘用户自定义）
            let persona_engine =
                PersonaEngine::load_all(&app_data_dir).expect("Failed to init persona engine");
            let personas = Arc::new(RwLock::new(persona_engine));

            // 工具运行时：默认工作区固定在应用数据目录下的 workspace/
            //
            // 创建失败**不能**让应用起不来（磁盘只读、目录被占都可能发生）：
            // 记录错误并关掉工具开关，聊天功能必须继续可用。
            let mut app_config = app_config;
            if let Err(e) = bootstrap_workspace(&app_data_dir) {
                eprintln!("[harness] 工作区初始化失败，已禁用工具功能: {}", e);
                app_config.tools.enabled = false;
            }

            // MCP：只连接用户在配置里启用且标记为可信的服务器。
            // 走阻塞实现（每次握手最多等 HANDSHAKE_TIMEOUT），因此不需要在这里
            // 造一个临时 runtime——子进程的管道也就不会跟着 runtime 一起失效。
            // 任何一台起不来都只影响它自己，不拖垮应用启动。
            //
            // 配置句柄以 `Arc` 交给每个 McpTool：descriptor()/call() 每次都对照
            // 实时配置，取消信任/停用/删除服务器立即生效（见 mcp::McpTool::enabled）。
            // 工具总开关关闭时不再拉起任何外部进程。
            let active_provider = app_config.llm.active_provider().clone();
            let config_handle = Arc::new(Mutex::new(app_config));
            let mcp_tools = if config_handle
                .lock()
                .map(|config| config.tools.enabled)
                .unwrap_or(false)
            {
                mcp::connect_configured(&config_handle)
            } else {
                Vec::new()
            };
            let tool_registry = Arc::new(builtin_registry().with_extra(mcp_tools));
            let llm_proxy = LlmProxy::new(&active_provider);
            let chat_agent = ChatAgent::new(llm_proxy, personas.clone(), tool_registry);
            let dispatcher = Arc::new(AgentDispatcher::new(chat_agent));

            app.manage(AppState {
                config: config_handle.clone(),
                dispatcher,
                chat_store: chat_store.clone(),
                memory_store: Arc::new(Mutex::new(memory_store)),
                personas,
                app_data_dir,
                cancel_flags: Mutex::new(HashMap::new()),
                pending_approvals: new_approval_map(),
            });

            // ─── 系统托盘 ─────────────────────────
            // 托盘初始化失败不能让整个应用起不来：Linux 缺少 AppIndicator
            // 宿主/库时，聊天等核心功能仍应可用。
            if let Err(e) = setup_tray(app) {
                eprintln!("[tray] 初始化失败，应用继续运行：{e}");
            }

            // ─── Wayland layer-shell 悬浮窗定位（实验，默认关闭） ───
            // 必须在悬浮窗首次 show() 之前初始化；失败只降级为合成器摆放。
            if let Some(float_win) = app.get_webview_window("float") {
                platform::init_float_window_layer_shell(&float_win);
            }

            // ─── Wayland EIS 键鼠注入（实验，默认关闭） ───
            // 只有显式 KONATA_WAYLAND_INPUT=1 才会启动；后台线程会请求系统授权。
            platform::start_input_service(app.handle().clone());

            // ─── Wayland 全局快捷键门户（实验，默认关闭） ───
            // Windows/X11 走前端 tauri-plugin-global-shortcut；只有显式
            // KONATA_WAYLAND_GLOBAL_SHORTCUTS=1 的 Wayland 会话才会真正启动
            // 后台门户服务。绑定结果通过 global-shortcut-status 事件回报。
            platform::start_global_shortcut_service(app.handle().clone());

            // ─── 窗口关闭拦截（根据配置决定行为） ───────
            let main_window = app.get_webview_window("main").unwrap();
            let window_clone = main_window.clone();
            let app_handle = app.handle().clone();
            main_window.on_window_event(move |event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    let close_action = app_handle
                        .state::<AppState>()
                        .config
                        .lock()
                        .map(|c| c.ui.close_action.clone())
                        .unwrap_or_else(|_| {
                            platform::capabilities().close_action_default.to_string()
                        });

                    match close_action.as_str() {
                        "exit" => {
                            // 通过事件循环正常退出：让托管状态（MCP 子进程、
                            // 数据库连接等）的析构函数有机会运行。
                            // `std::process::exit` 会跳过全部清理并留下孤儿进程。
                            api.prevent_close();
                            app_handle.exit(0);
                        }
                        "hide_and_float" => {
                            // 隐藏主窗口并打开悬浮窗
                            api.prevent_close();
                            let _ = window_clone.hide();
                            if let Some(float_win) = app_handle.get_webview_window("float") {
                                let _ = float_win.set_shadow(false);
                                let position = app_handle
                                    .state::<AppState>()
                                    .config
                                    .lock()
                                    .map(|c| c.ui.float_position.clone())
                                    .unwrap_or_else(|_| "bottom-right".to_string());
                                commands::window::position_float_window(
                                    &app_handle,
                                    &float_win,
                                    &position,
                                );
                                let _ = float_win.show();
                                let _ = float_win.set_focus();
                            }
                            let _ = app_handle.emit("float-visibility-changed", true);
                        }
                        _ => {
                            // 默认：隐藏到后台
                            api.prevent_close();
                            let _ = window_clone.hide();
                        }
                    }
                }
            });

            // CI/自动化冒烟测试：启动完成后短暂运行再退出。
            // 只由环境变量触发，正常启动路径完全不受影响。
            if std::env::var_os("KONATA_SMOKE_TEST").is_some() {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    handle.exit(0);
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::chat::send_message,
            commands::chat::stop_generation,
            commands::chat::preview_rewind,
            commands::chat::delete_messages_from,
            commands::chat::regenerate_message,
            commands::chat::edit_message,
            commands::chat::create_session,
            commands::chat::set_task_mode,
            commands::chat::set_session_auto_approve,
            commands::chat::set_session_model,
            commands::chat::set_session_workspace,
            commands::chat::find_or_create_today_session,
            commands::chat::update_session_title,
            commands::chat::get_sessions,
            commands::chat::get_messages,
            commands::chat::delete_session,
            commands::platform::get_platform_capabilities,
            commands::settings::get_config,
            commands::settings::update_config,
            commands::settings::test_llm_connection,
            commands::settings::fetch_models,
            commands::settings::get_model_catalog,
            commands::settings::set_active_model,
            commands::settings::add_provider,
            commands::settings::update_provider,
            commands::settings::delete_provider,
            commands::settings::set_active_provider,
            commands::settings::test_provider_connection,
            commands::settings::fetch_provider_models,
            commands::persona::list_personas,
            commands::persona::get_persona_summary,
            commands::persona::get_persona_yaml,
            commands::persona::save_persona,
            commands::persona::delete_persona,
            commands::memory::list_memories,
            commands::memory::delete_memory,
            commands::memory::clear_memories,
            commands::backup::export_memories,
            commands::backup::import_memories,
            commands::backup::export_personas,
            commands::backup::import_personas,
            commands::stats::get_usage_stats,
            commands::stats::reset_usage_stats,
            commands::stats::get_session_usage,
            commands::tools::list_tools,
            commands::tools::resolve_tool_approval,
            commands::tools::get_tool_invocations,
            commands::tools::get_plan,
            commands::tools::clear_plan,
            commands::tools::update_plan_items,
            commands::tools::list_session_grants,
            commands::tools::revoke_session_grant,
            commands::tools::list_mcp_servers,
            commands::tools::test_mcp_server,
            commands::tools::get_notes,
            commands::tools::clear_notes,
            commands::tools::get_snapshot,
            commands::tools::restore_snapshot,
            commands::tools::list_session_snapshots,
            commands::tools::get_tool_safety_summary,
            commands::tools::list_workspaces,
            commands::tools::add_workspace,
            commands::tools::update_workspace,
            commands::tools::remove_workspace,
            commands::window::show_main_window,
            commands::window::hide_main_window,
            commands::window::toggle_main_window,
            commands::window::show_float_window,
            commands::window::hide_float_window,
            commands::window::toggle_float_window,
            commands::window::is_float_visible,
            commands::window::move_float_window_by,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// 创建系统托盘。
///
/// Linux 使用 AppIndicator：左键通常直接弹菜单，`TrayIconEvent` 不会触发；
/// 因此菜单项必须自己提供“显示/隐藏主窗口”的完整入口。
fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let toggle_item = MenuItemBuilder::with_id("toggle-main", "显示/隐藏主窗口").build(app)?;
    let float_item = MenuItemBuilder::with_id("float", "打开悬浮窗").build(app)?;
    let settings_item = MenuItemBuilder::with_id("settings", "设置").build(app)?;
    let quit_item = MenuItemBuilder::with_id("quit", "退出").build(app)?;

    let menu = MenuBuilder::new(app)
        .item(&toggle_item)
        .item(&float_item)
        .separator()
        .item(&settings_item)
        .separator()
        .item(&quit_item)
        .build()?;

    let Some(icon) = app.default_window_icon().cloned() else {
        eprintln!("[tray] 默认窗口图标不可用，跳过托盘初始化");
        return Ok(());
    };

    let _tray = TrayIconBuilder::new()
        .icon(icon)
        .tooltip("Kagami no Konata")
        .menu(&menu)
        .show_menu_on_left_click(platform::tray_menu_on_left_click())
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "toggle-main" => toggle_main_window_visible(app),
            "float" => toggle_float_window_from_tray(app),
            "settings" => {
                show_main_window(app);
                let _ = app.emit("navigate-to", "settings");
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let tauri::tray::TrayIconEvent::Click {
                button: tauri::tray::MouseButton::Left,
                button_state: tauri::tray::MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main_window_visible(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn toggle_main_window_visible(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        let _ = window.hide();
    } else {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn toggle_float_window_from_tray(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("float") else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        let _ = window.hide();
        let _ = app.emit("float-visibility-changed", false);
    } else {
        let _ = window.set_shadow(false);
        let position = app
            .state::<AppState>()
            .config
            .lock()
            .map(|config| config.ui.float_position.clone())
            .unwrap_or_else(|_| "bottom-right".to_string());
        commands::window::position_float_window(app, &window, &position);
        let _ = window.show();
        let _ = window.set_focus();
        let _ = app.emit("float-visibility-changed", true);
    }
}
