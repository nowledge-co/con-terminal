use super::*;
use con_agent::{AgentConfig, AgentProvider};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum ModelTestRoute {
    Active,
    Suggestions,
    Provider,
}

impl ModelTestRoute {
    fn id(self) -> &'static str {
        match self {
            Self::Active => "test-active-model",
            Self::Suggestions => "test-suggestions-model",
            Self::Provider => "test-provider-model",
        }
    }

    fn status_id(self) -> &'static str {
        match self {
            Self::Active => "active-model-test-status",
            Self::Suggestions => "suggestions-model-test-status",
            Self::Provider => "provider-model-test-status",
        }
    }

    fn action_label(self) -> &'static str {
        match self {
            Self::Active => "Test active model",
            Self::Suggestions => "Test suggestions model",
            Self::Provider => "Test provider default model",
        }
    }
}

// Keep the inputs with the result so switching models, endpoints or credentials
// cannot make a previous response look like a check of the current route.
#[derive(PartialEq)]
struct ModelTestTarget {
    provider: ProviderKind,
    config: ProviderConfig,
    temperature: Option<f64>,
}

#[derive(Clone, Copy)]
enum ModelTestOutcome {
    Checking,
    Responded,
    Configuration,
    Failed,
    TimedOut,
}

pub(super) struct ModelTest {
    target: ModelTestTarget,
    outcome: ModelTestOutcome,
}

async fn check_model(config: AgentConfig) -> ModelTestOutcome {
    let budget = config
        .effective_max_tokens(&config.provider)
        .unwrap_or(128)
        .min(128);
    let provider = AgentProvider::new(config);
    if provider.validate_request_configuration().is_err() {
        return ModelTestOutcome::Configuration;
    }

    match tokio::time::timeout(
        Duration::from_secs(25),
        provider.complete_with_options("Reply with OK.", "Keep your answer short.", budget),
    )
    .await
    {
        Ok(Ok(response)) if !response.trim().is_empty() => ModelTestOutcome::Responded,
        Ok(_) => ModelTestOutcome::Failed,
        Err(_) => ModelTestOutcome::TimedOut,
    }
}

impl SettingsPanel {
    fn config_for_model_test(&self, route: ModelTestRoute, cx: &App) -> AgentConfig {
        let mut config = self.config.agent.clone();
        config
            .providers
            .set(&self.selected_provider, self.read_provider_inputs(cx));
        config.provider = match route {
            ModelTestRoute::Provider => self.selected_provider.clone(),
            _ => Self::provider_for_saved_transport(&self.config, &config.provider),
        };
        config.temperature = self.temperature_input.read(cx).value().parse().ok();

        if route == ModelTestRoute::Suggestions {
            config.suggestion_model.provider =
                Some(Self::effective_suggestion_provider(&self.config));
            config = config.suggestion_agent_config();
        }
        config
    }

    fn start_model_test(
        &mut self,
        route: ModelTestRoute,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .model_tests
            .values()
            .any(|test| matches!(test.outcome, ModelTestOutcome::Checking))
        {
            return;
        }

        let config = self.config_for_model_test(route, cx);
        self.model_tests.insert(
            route,
            ModelTest {
                target: ModelTestTarget::from(&config),
                outcome: ModelTestOutcome::Checking,
            },
        );
        cx.notify();

        let request = self.oauth_runtime.spawn(check_model(config));
        cx.spawn_in(window, async move |this, window| {
            let outcome = request.await.unwrap_or(ModelTestOutcome::Failed);
            let _ = window.update(|_, cx| {
                let _ = this.update(cx, |panel, cx| {
                    if let Some(test) = panel.model_tests.get_mut(&route) {
                        test.outcome = outcome;
                        cx.notify();
                    }
                });
            });
        })
        .detach();
    }

    pub(super) fn render_model_test(&self, route: ModelTestRoute, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let ink = theme.foreground;
        let test = self.model_tests.get(&route);
        let checking = test.is_some_and(|test| matches!(test.outcome, ModelTestOutcome::Checking));
        let outcome = test
            .filter(|test| {
                test.target == ModelTestTarget::from(&self.config_for_model_test(route, cx))
            })
            .map(|test| test.outcome);
        let (message, color) = match outcome {
            Some(ModelTestOutcome::Checking) => {
                ("Waiting for the model to reply…", theme.muted_foreground)
            }
            Some(ModelTestOutcome::Responded) => ("Model responded.", theme.success),
            Some(ModelTestOutcome::Configuration) => (
                "Check the provider’s credentials and endpoint.",
                theme.danger,
            ),
            Some(ModelTestOutcome::Failed) => (
                "No reply. Check the model ID, sign-in and endpoint.",
                theme.danger,
            ),
            Some(ModelTestOutcome::TimedOut) => {
                ("The model took too long to reply. Try again.", theme.danger)
            }
            None if checking => ("Finishing the previous test…", theme.muted_foreground),
            None => ("Sends one short test request.", theme.muted_foreground),
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .min_h(px(28.0))
            .child(
                div()
                    .id(route.status_id())
                    .flex_1()
                    .min_w(px(150.0))
                    .role(Role::Status)
                    .aria_label(message)
                    .text_xs()
                    .text_color(color)
                    .child(message),
            )
            .child(
                crate::dialog_style::inset_action(Button::new(route.id()).small(), cx)
                    .label("Test Model")
                    .accessibility_label(route.action_label())
                    .icon(Icon::default().path("phosphor/pulse.svg").text_color(ink))
                    .loading_icon(
                        Icon::default()
                            .path("phosphor/circle-notch.svg")
                            .text_color(ink),
                    )
                    .loading(checking)
                    .disabled(
                        self.model_tests
                            .values()
                            .any(|test| matches!(test.outcome, ModelTestOutcome::Checking)),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.start_model_test(route, window, cx);
                    })),
            )
    }
}

impl From<&AgentConfig> for ModelTestTarget {
    fn from(config: &AgentConfig) -> Self {
        Self {
            provider: config.provider.clone(),
            config: config.providers.get_or_default(&config.provider),
            temperature: config.temperature,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

    #[tokio::test]
    async fn tests_the_configured_model_with_a_minimal_request() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            assert_eq!(line, "POST /v1/chat/completions HTTP/1.1\r\n");

            let mut length = None;
            loop {
                line.clear();
                assert!(socket.read_line(&mut line).await.unwrap() > 0);
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = Some(value.trim().parse::<usize>().unwrap());
                }
            }
            let mut body = vec![0; length.unwrap()];
            socket.read_exact(&mut body).await.unwrap();
            let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["model"], "con-fixture");
            assert_eq!(body["stream"], true);
            assert!(
                body.get("tools")
                    .is_none_or(|tools| tools.as_array().is_some_and(Vec::is_empty))
            );
            let messages = body["messages"].as_array().unwrap();
            assert_eq!(messages.len(), 2);
            assert_eq!(messages[1]["content"], "Reply with OK.");

            let response = concat!(
                "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"con-fixture\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"OK\"},\"finish_reason\":null}]}\n\n",
                "data: {\"id\":\"fixture\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"con-fixture\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n",
            );
            let headers = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                response.len(),
            );
            socket.write_all(headers.as_bytes()).await.unwrap();
            socket.write_all(response.as_bytes()).await.unwrap();
        });

        let mut config = AgentConfig::default();
        config.select_provider(ProviderKind::OpenAICompatible);
        config.providers.set(
            &config.provider,
            ProviderConfig {
                model: Some("con-fixture".into()),
                base_url: Some(endpoint),
                api_key: Some("fixture-key".into()),
                ..ProviderConfig::default()
            },
        );
        assert!(matches!(
            check_model(config).await,
            ModelTestOutcome::Responded
        ));
        server.await.unwrap();
    }
}
