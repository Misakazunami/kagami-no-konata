use anyhow::{anyhow, Result};
use futures::stream::Stream;
use std::pin::Pin;
use std::sync::RwLock;

use crate::config::types::LlmProvider;

use super::backend::ChatBackend;
use super::openai::OpenAiClient;
use super::types::{ChatRequest, LlmMessage, ModelInfo, StreamChunk, ToolSchema};

/// 单次请求级别的参数覆盖（不改写用户配置，只作用于这一轮）
///
/// 存在的理由：会话级的"深度思考"开关与提供商配置里的默认值必须能分开——
/// 前者是**这一轮**的选择，后者是持久化的默认。`thinking` 为 `None`
/// 表示"沿用提供商默认"，与接入该开关之前的行为逐字节一致。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProviderOverrides {
    /// 本轮是否开启深度思考（`Some(false)` 会显式下发 `enable_thinking: false`）
    pub thinking: Option<bool>,
}

struct ProxyInner {
    client: OpenAiClient,
    provider: LlmProvider,
    overrides: ProviderOverrides,
}

/// LLM 统一调用代理
///
/// 内部使用 RwLock 保存提供商配置，可在共享引用上热更新
/// （切换模型/提供商后立即生效，无需重建代理）。
pub struct LlmProxy {
    inner: RwLock<ProxyInner>,
}

impl LlmProxy {
    /// 从提供商配置创建代理
    pub fn new(provider: &LlmProvider) -> Self {
        Self::with_overrides(provider, ProviderOverrides::default())
    }

    /// 带单轮参数覆盖创建代理（会话级模型路由使用：每个模型一个实例）
    pub fn with_overrides(provider: &LlmProvider, overrides: ProviderOverrides) -> Self {
        Self {
            inner: RwLock::new(ProxyInner {
                client: OpenAiClient::new(&provider.api_base_url, &provider.api_key),
                provider: provider.clone(),
                overrides,
            }),
        }
    }

    /// 使用新提供商配置热更新（无需可变引用）
    ///
    /// 覆盖项**故意不重置**：它描述的是"这一轮"的选择，
    /// 与提供商配置的持久化字段互不相干。
    pub fn update_provider(&self, provider: &LlmProvider) {
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        guard.client = OpenAiClient::new(&provider.api_base_url, &provider.api_key);
        guard.provider = provider.clone();
    }

    /// 快照当前配置（克隆后立即释放锁，避免跨 await 持锁）
    fn snapshot(&self) -> (OpenAiClient, LlmProvider, ProviderOverrides) {
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        (
            guard.client.clone(),
            guard.provider.clone(),
            guard.overrides,
        )
    }

    /// 获取可用模型列表
    pub async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        let (client, _, _) = self.snapshot();
        client.list_models().await
    }

    /// 获取文本嵌入向量
    pub async fn embed(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>> {
        let (client, provider, _) = self.snapshot();
        client.embed(&provider.embedding_model, texts).await
    }

    /// 非流式调用
    pub async fn chat(&self, messages: Vec<LlmMessage>) -> Result<String> {
        let (client, request, label) = {
            let (client, provider, overrides) = self.snapshot();
            let label = provider_label(&provider);
            (
                client,
                build_chat_request(&provider, overrides, messages, false, None),
                label,
            )
        };
        client
            .chat(&request)
            .await
            .map_err(|e| anyhow!("LLM 请求失败 · {label}：{e}"))
    }

    /// 流式调用
    pub async fn chat_stream(
        &self,
        messages: Vec<LlmMessage>,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamChunk>> + Send>>> {
        self.chat_stream_with_tools(messages, None).await
    }

    /// 带工具声明的流式调用
    pub async fn chat_stream_with_tools(
        &self,
        messages: Vec<LlmMessage>,
        tools: Option<Vec<ToolSchema>>,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamChunk>> + Send>>> {
        let (client, request, label) = {
            let (client, provider, overrides) = self.snapshot();
            let label = provider_label(&provider);
            (
                client,
                build_chat_request(&provider, overrides, messages, true, tools),
                label,
            )
        };
        client
            .chat_stream(&request)
            .await
            .map_err(|e| anyhow!("LLM 请求失败 · {label}：{e}"))
    }
}

/// 报错时用来定位"是哪家、哪个模型"的短标签（不包含密钥）
fn provider_label(provider: &LlmProvider) -> String {
    let name = provider.name.trim();
    if name.is_empty() {
        provider.model.clone()
    } else {
        format!("{}（{}）", provider.model, name)
    }
}

#[async_trait::async_trait]
impl ChatBackend for LlmProxy {
    async fn chat(&self, messages: Vec<LlmMessage>) -> Result<String> {
        LlmProxy::chat(self, messages).await
    }

    async fn chat_stream(
        &self,
        messages: Vec<LlmMessage>,
        tools: Option<Vec<ToolSchema>>,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamChunk>> + Send>>> {
        self.chat_stream_with_tools(messages, tools).await
    }
}

fn build_chat_request(
    provider: &LlmProvider,
    overrides: ProviderOverrides,
    messages: Vec<LlmMessage>,
    stream: bool,
    tools: Option<Vec<ToolSchema>>,
) -> ChatRequest {
    let tools = tools.filter(|t| !t.is_empty());
    // 单轮覆盖优先；未覆盖时沿用提供商的持久化默认（历史行为）。
    //
    // **能力过滤必须放在合并之后**：先把 `Some(false)` 过滤成 `None` 再回落
    // 提供商默认 `true`，会把用户的"显式关闭"反转成开启（真实缺陷）。
    // 判定为不支持时一律不发该字段——严格端点会对未知字段直接 400。
    let enable_thinking = match overrides.thinking {
        Some(value) => Some(value),
        None => provider.enable_thinking.then_some(true),
    }
    .filter(|_| crate::llm::capabilities::provider_supports_thinking(provider, &provider.model));
    // OpenAI 原生推理模型的参数规则：
    // - 不接受任意 temperature（只允许默认值），最稳妥的是完全不发送；
    // - 输出上限必须用 max_completion_tokens，而不是 max_tokens。
    // 其它模型（含各类 OpenAI 兼容网关）保持原有参数不变，避免把可用请求改成 400。
    let native_reasoning = crate::llm::capabilities::is_openai_reasoning_model(&provider.model);
    let (max_tokens, max_completion_tokens) = if native_reasoning {
        (None, provider.max_tokens)
    } else {
        (provider.max_tokens, None)
    };
    ChatRequest {
        model: provider.model.clone(),
        messages,
        max_tokens,
        max_completion_tokens,
        temperature: (!native_reasoning).then_some(provider.temperature),
        stream,
        enable_thinking,
        tool_choice: tools.as_ref().map(|_| "auto".to_string()),
        tools,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider() -> LlmProvider {
        let mut p = LlmProvider::new("测试", "https://example.com/v1", "sk-test");
        // 用"显式开关型"模型（Qwen3 家族）作为默认，原生推理模型见专门用例
        p.model = "qwen3-32b".to_string();
        p
    }

    fn request_json(provider: &LlmProvider, overrides: ProviderOverrides) -> serde_json::Value {
        let req = build_chat_request(
            provider,
            overrides,
            vec![LlmMessage::user("hi")],
            true,
            None,
        );
        serde_json::to_value(&req).unwrap()
    }

    /// 未覆盖 + 提供商默认关闭 ⇒ 请求体里**没有** enable_thinking（与接入前一致）
    #[test]
    fn thinking_field_absent_when_unset() {
        let json = request_json(&provider(), ProviderOverrides::default());
        assert!(json.get("enable_thinking").is_none(), "{json}");
    }

    /// Full 模式下 `os_control` 必须真的进入请求体的 `tools` 数组
    ///
    /// 真实报障：模型声称"工具栏里没有注册 os_control"，而它同一分钟刚成功
    /// 调用过。这条断言把"我们这边到底发没发"钉死，避免以后再靠模型自述排查。
    #[test]
    fn full_mode_ships_os_control_in_the_request() {
        use crate::agent::harness::tools::builtin_registry;
        use crate::config::types::ToolMode;

        let tools = builtin_registry().schemas(ToolMode::Full);
        let req = build_chat_request(
            &provider(),
            ProviderOverrides::default(),
            vec![LlmMessage::user("hi")],
            true,
            Some(tools),
        );
        let json = serde_json::to_value(&req).unwrap();

        let tools = json["tools"].as_array().expect("tools 必须是数组");
        let names: Vec<&str> = tools
            .iter()
            .map(|tool| tool["function"]["name"].as_str().unwrap_or_default())
            .collect();
        assert!(names.contains(&"os_control"), "{names:?}");
        assert_eq!(json["tool_choice"], "auto");

        // 动作枚举也要完整下发，否则模型只能凭空猜参数形状
        let os_control = tools
            .iter()
            .find(|tool| tool["function"]["name"] == "os_control")
            .unwrap();
        let actions = os_control["function"]["parameters"]["properties"]["action"]["enum"]
            .as_array()
            .expect("action 必须是枚举");
        for action in [
            "mouse_click",
            "keyboard_type",
            "key_press",
            "activate_window",
        ] {
            assert!(
                actions.iter().any(|value| value == action),
                "缺少动作 {action}：{actions:?}"
            );
        }
    }

    /// 只读模式不该把桌面控制工具发给模型
    #[test]
    fn readonly_mode_never_ships_os_control() {
        use crate::agent::harness::tools::builtin_registry;
        use crate::config::types::ToolMode;

        let tools = builtin_registry().schemas(ToolMode::ReadOnly);
        let req = build_chat_request(
            &provider(),
            ProviderOverrides::default(),
            vec![LlmMessage::user("hi")],
            true,
            Some(tools),
        );
        let json = serde_json::to_value(&req).unwrap();
        let names: Vec<&str> = json["tools"]
            .as_array()
            .expect("只读模式仍有读类工具")
            .iter()
            .map(|tool| tool["function"]["name"].as_str().unwrap_or_default())
            .collect();
        assert!(!names.contains(&"os_control"), "{names:?}");
    }

    /// 提供商默认开启 ⇒ 下发 true
    #[test]
    fn provider_default_turns_thinking_on() {
        let mut p = provider();
        p.enable_thinking = true;
        let json = request_json(&p, ProviderOverrides::default());
        assert_eq!(json["enable_thinking"], serde_json::json!(true));
    }

    /// 会话级开关必须能**关掉**提供商默认打开的思考
    #[test]
    fn session_override_can_disable_provider_default() {
        let mut p = provider();
        p.enable_thinking = true;
        let json = request_json(
            &p,
            ProviderOverrides {
                thinking: Some(false),
            },
        );
        assert_eq!(
            json["enable_thinking"],
            serde_json::json!(false),
            "显式关闭必须真的发出去，而不是退回'不发字段'"
        );
    }

    #[test]
    fn session_override_can_enable_thinking() {
        let json = request_json(
            &provider(),
            ProviderOverrides {
                thinking: Some(true),
            },
        );
        assert_eq!(json["enable_thinking"], serde_json::json!(true));
        // 其他字段不受影响
        assert_eq!(json["model"], "qwen3-32b");
        assert_eq!(json["stream"], true);
        assert!(json.get("tools").is_none());
    }

    /// 原生推理模型（官方端点不认 `enable_thinking`）绝不能收到该字段，
    /// 即使提供商默认打开了思考
    #[test]
    fn native_reasoner_never_receives_the_field() {
        let mut p = provider();
        p.model = "gpt-5".to_string();
        p.enable_thinking = true;
        let json = request_json(
            &p,
            ProviderOverrides {
                thinking: Some(true),
            },
        );
        assert!(
            json.get("enable_thinking").is_none(),
            "严格端点会 400：{json}"
        );
    }

    /// 用户显式关闭必须保留"关闭"语义，而不能因为模型不支持该字段
    /// 就回落到提供商默认（历史缺陷：Some(false) 被 filter 成 None，
    /// 再被 provider.enable_thinking=true 反转成开启）
    #[test]
    fn explicit_off_is_never_flipped_back_to_on() {
        let mut p = provider();
        p.model = "gpt-4o".to_string();
        p.enable_thinking = true;
        let json = request_json(
            &p,
            ProviderOverrides {
                thinking: Some(false),
            },
        );
        assert!(
            json.get("enable_thinking").is_none(),
            "不支持时不下发；绝不能变成 true：{json}"
        );
    }

    /// 未指定 max_tokens（None）⇒ 请求体里**没有**该字段，由服务商决定上限
    #[test]
    fn max_tokens_absent_when_unset() {
        let p = provider();
        assert_eq!(p.max_tokens, None);
        let json = request_json(&p, ProviderOverrides::default());
        assert!(json.get("max_tokens").is_none(), "{json}");
    }

    /// 显式设置 max_tokens ⇒ 原样下发
    #[test]
    fn max_tokens_is_sent_when_set() {
        let mut p = provider();
        p.max_tokens = Some(4096);
        let json = request_json(&p, ProviderOverrides::default());
        assert_eq!(json["max_tokens"], serde_json::json!(4096));
        assert!(json.get("max_completion_tokens").is_none(), "{json}");
        let temperature = json["temperature"]
            .as_f64()
            .expect("普通模型继续发送 temperature");
        assert!((temperature - p.temperature as f64).abs() < 1e-6, "{json}");
    }

    /// OpenAI 原生推理模型：不发 temperature / max_tokens，长度限制改用 max_completion_tokens
    #[test]
    fn native_reasoner_uses_max_completion_tokens_without_temperature() {
        for model in ["o1", "o3-mini", "o4-mini", "gpt-5", "openai/gpt-5.1"] {
            let mut p = provider();
            p.model = model.to_string();
            p.max_tokens = Some(2048);
            p.temperature = 0.2;
            let json = request_json(&p, ProviderOverrides::default());
            assert!(
                json.get("temperature").is_none(),
                "{model} 不接受非默认 temperature：{json}"
            );
            assert!(
                json.get("max_tokens").is_none(),
                "{model} 应改用 max_completion_tokens：{json}"
            );
            assert_eq!(json["max_completion_tokens"], serde_json::json!(2048));
            assert!(json.get("enable_thinking").is_none(), "{json}");
        }

        // 未配置上限时两个字段都不该出现
        let mut p = provider();
        p.model = "o3-mini".to_string();
        let json = request_json(&p, ProviderOverrides::default());
        assert!(json.get("max_tokens").is_none(), "{json}");
        assert!(json.get("max_completion_tokens").is_none(), "{json}");
        assert!(json.get("temperature").is_none(), "{json}");
    }

    /// 非 OpenAI 推理模型（含第三方 reasoner）保持原参数，不能被一刀切误伤
    #[test]
    fn non_openai_reasoners_keep_original_parameters() {
        for model in ["deepseek-reasoner", "deepseek-r1", "qwq-32b", "gpt-4o"] {
            let mut p = provider();
            p.model = model.to_string();
            p.max_tokens = Some(1024);
            p.temperature = 0.3;
            let json = request_json(&p, ProviderOverrides::default());
            assert_eq!(
                json["max_tokens"],
                serde_json::json!(1024),
                "{model}: {json}"
            );
            let temperature = json["temperature"].as_f64().expect("temperature");
            assert!((temperature - 0.3).abs() < 1e-6, "{model}: {json}");
            assert!(
                json.get("max_completion_tokens").is_none(),
                "{model}: {json}"
            );
        }
    }

    /// 覆盖项属于"这一轮"：热更新提供商配置不得把它冲掉
    #[test]
    fn override_survives_provider_hot_update() {
        let proxy = LlmProxy::with_overrides(
            &provider(),
            ProviderOverrides {
                thinking: Some(false),
            },
        );
        let mut updated = provider();
        updated.model = "deepseek-chat".to_string();
        proxy.update_provider(&updated);

        let (_, provider, overrides) = proxy.snapshot();
        assert_eq!(provider.model, "deepseek-chat");
        assert_eq!(overrides.thinking, Some(false));
    }
}
