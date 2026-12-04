use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crossbeam_channel::Sender;
use rig_agent::agent::{
    AgentHook, HookContext, ObservationAction, TextDelta, ToolCall, ToolCallAction,
    ToolResultAction, ToolResultEvent,
};

use crate::provider::AgentEvent;

/// Tool approval decision sent from the UI back to the hook.
#[derive(Debug, Clone)]
pub struct ToolApprovalDecision {
    pub call_id: String,
    pub allowed: bool,
    pub reason: Option<String>,
}

/// Hook that bridges Rig's agent loop into con's event system.
///
/// Emits `AgentEvent`s for tool calls and tool results so the UI
/// can show what the agent is doing in real time.
///
/// For file access and effectful tools (e.g. file_read, terminal_exec),
/// blocks on an approval channel waiting for the user's decision before proceeding.
///
/// ## Channel design
///
/// Each `ConHook` instance gets its own dedicated `approval_rx`.
/// The harness creates a fresh channel pair per `send_message()` call
/// and passes the sender to the UI via a `ToolApprovalNeeded` harness
/// event. This avoids race conditions: only one hook instance reads
/// from each channel, and tool calls within a single agent request
/// are sequential (Rig's default concurrency is 1).
///
/// ## Streaming
///
/// `on_text_delta` fires during streaming via `stream_prompt()`,
/// emitting `AgentEvent::Token` for each text chunk. The UI
/// receives these incrementally for real-time text rendering.
#[derive(Clone)]
pub struct ConHook {
    event_tx: Sender<AgentEvent>,
    approval_rx: crossbeam_channel::Receiver<ToolApprovalDecision>,
    workspace_root: Option<std::path::PathBuf>,
    auto_approve: bool,
    cancel_flag: Arc<AtomicBool>,
}

impl ConHook {
    pub fn new(
        event_tx: Sender<AgentEvent>,
        approval_rx: crossbeam_channel::Receiver<ToolApprovalDecision>,
        auto_approve: bool,
        cancel_flag: Arc<AtomicBool>,
    ) -> Self {
        Self {
            event_tx,
            approval_rx,
            workspace_root: None,
            auto_approve,
            cancel_flag,
        }
    }
}

fn is_file_read(tool_name: &str) -> bool {
    matches!(tool_name, "file_read" | "list_files" | "search")
}

impl ConHook {
    pub(crate) fn with_workspace_root(mut self, root: std::path::PathBuf) -> Self {
        self.workspace_root = Some(root);
        self
    }
}

pub fn is_dangerous(tool_name: &str) -> bool {
    matches!(
        tool_name,
        "shell_exec"
            | "terminal_exec"
            | "batch_exec"
            | "file_read"
            | "list_files"
            | "search"
            | "file_write"
            | "edit_file"
            | "send_keys"
            | "ensure_remote_shell_target"
            | "remote_exec"
            | "ensure_local_coding_workspace"
            | "tmux_run_command"
            | "tmux_ensure_shell_target"
            | "tmux_ensure_agent_target"
    )
}

/// Poll interval when waiting for approval. Short enough to respond
/// quickly to cancellation, long enough to avoid busy-spinning.
const APPROVAL_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(200);

/// Total approval timeout: 5 minutes.
const APPROVAL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);

fn wait_for_tool_approval(
    approval_rx: &crossbeam_channel::Receiver<ToolApprovalDecision>,
    cancel_flag: &AtomicBool,
    call_id: &str,
    timeout: std::time::Duration,
    poll_interval: std::time::Duration,
) -> Option<ToolApprovalDecision> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        if cancel_flag.load(Ordering::Relaxed) {
            return None;
        }

        let remaining = deadline.checked_duration_since(std::time::Instant::now())?;
        match approval_rx.recv_timeout(remaining.min(poll_interval)) {
            Ok(decision) if decision.call_id == call_id => return Some(decision),
            Ok(decision) => {
                log::warn!(
                    "[agent] Ignoring approval for tool call {} while waiting for {}",
                    decision.call_id,
                    call_id,
                );
            }
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => return None,
        }
    }
}

impl AgentHook for ConHook {
    async fn on_tool_call(&self, _: &HookContext, call: ToolCall<'_>) -> ToolCallAction {
        match self
            .approve_tool_call(call.tool_name, call.internal_call_id, call.args)
            .await
        {
            ToolDispatchDecision::Allow => ToolCallAction::run(),
            ToolDispatchDecision::Deny(reason) => ToolCallAction::skip(reason),
        }
    }

    async fn on_tool_result(
        &self,
        _: &HookContext,
        result: ToolResultEvent<'_>,
    ) -> ToolResultAction {
        let _ = self.event_tx.send(AgentEvent::ToolCallComplete {
            call_id: result.internal_call_id.to_string(),
            tool_name: result.tool_name.to_string(),
            result: result.presentation.render(),
        });
        ToolResultAction::keep()
    }

    async fn on_text_delta(&self, _: &HookContext, event: TextDelta<'_>) -> ObservationAction {
        let _ = self
            .event_tx
            .send(AgentEvent::Token(event.delta.to_string()));
        ObservationAction::Continue
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ToolDispatchDecision {
    Allow,
    Deny(String),
}

impl ConHook {
    pub(crate) async fn approve_tool_call(
        &self,
        tool_name: &str,
        internal_call_id: &str,
        args: &str,
    ) -> ToolDispatchDecision {
        let call_id = internal_call_id.to_string();
        let tool_name = tool_name.to_string();
        let args = if is_file_read(&tool_name) {
            if let Some(root) = &self.workspace_root {
                let mut display: serde_json::Value = serde_json::from_str(args)
                    .unwrap_or_else(|_| serde_json::json!({"arguments": args}));
                if let Some(fields) = display.as_object_mut() {
                    fields.insert("workspace_root".into(), serde_json::json!(root));
                }
                display.to_string()
            } else {
                args.to_string()
            }
        } else {
            args.to_string()
        };
        let event_tx = self.event_tx.clone();
        let approval_rx = self.approval_rx.clone();
        let auto_approve = self.auto_approve;
        let cancel_flag = self.cancel_flag.clone();

        async move {
            let _ = event_tx.send(AgentEvent::ToolCallStart {
                call_id: call_id.clone(),
                tool_name: tool_name.clone(),
                args: args.clone(),
            });

            if !is_dangerous(&tool_name) || auto_approve {
                return ToolDispatchDecision::Allow;
            }

            let _ = event_tx.send(AgentEvent::ToolApprovalNeeded {
                call_id: call_id.clone(),
                tool_name: tool_name.clone(),
                args: args.clone(),
            });

            // Poll for approval with short intervals so we can respond
            // to cancellation (e.g. app quit) without blocking shutdown.
            let decision = tokio::task::block_in_place(|| {
                wait_for_tool_approval(
                    &approval_rx,
                    &cancel_flag,
                    &call_id,
                    APPROVAL_TIMEOUT,
                    APPROVAL_POLL_INTERVAL,
                )
            });

            let _ = event_tx.send(AgentEvent::ToolApprovalEnded {
                call_id: call_id.clone(),
            });

            match decision {
                Some(d) if d.allowed => ToolDispatchDecision::Allow,
                Some(d) => ToolDispatchDecision::Deny(
                    d.reason
                        .unwrap_or_else(|| "User denied tool execution".to_string()),
                ),
                None => ToolDispatchDecision::Deny("Tool approval timed out or cancelled".into()),
            }
        }
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;
    use rig_agent::agent::{AgentBuilder, MultiTurnStreamItem};
    use rig_agent::streaming::StreamingPrompt;
    use rig_agent::test_utils::{MockCompletionModel, MockStreamEvent, MockToolError};
    use rig_agent::tool::{Tool, ToolContext};
    use serde::Deserialize;
    use std::sync::atomic::AtomicUsize;

    #[derive(Deserialize)]
    struct ContractToolArgs {
        value: String,
    }

    #[derive(Clone)]
    struct ContractTool {
        calls: Arc<AtomicUsize>,
    }

    impl Tool for ContractTool {
        const NAME: &'static str = "shell_exec";
        type Error = MockToolError;
        type Args = ContractToolArgs;
        type Output = serde_json::Value;

        fn description(&self) -> String {
            "Rig migration contract tool".to_string()
        }

        fn parameters(&self) -> serde_json::Value {
            serde_json::json!({
                "type": "object",
                "properties": {
                    "value": { "type": "string" }
                },
                "required": ["value"]
            })
        }

        async fn call(
            &self,
            _context: &mut ToolContext,
            args: Self::Args,
        ) -> Result<Self::Output, Self::Error> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(serde_json::json!({"value": args.value}))
        }
    }

    fn hook(
        auto_approve: bool,
        cancelled: bool,
    ) -> (
        ConHook,
        crossbeam_channel::Receiver<AgentEvent>,
        crossbeam_channel::Sender<ToolApprovalDecision>,
    ) {
        let (event_tx, event_rx) = crossbeam_channel::unbounded();
        let (approval_tx, approval_rx) = crossbeam_channel::unbounded();
        (
            ConHook::new(
                event_tx,
                approval_rx,
                auto_approve,
                Arc::new(AtomicBool::new(cancelled)),
            ),
            event_rx,
            approval_tx,
        )
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn safe_tool_continues_without_approval() {
        let (hook, event_rx, _approval_tx) = hook(false, false);

        let flow = hook.approve_tool_call("read_pane", "call-1", "{}").await;

        assert_eq!(flow, ToolDispatchDecision::Allow);
        assert!(matches!(
            event_rx.try_recv(),
            Ok(AgentEvent::ToolCallStart { call_id, tool_name, .. })
                if call_id == "call-1" && tool_name == "read_pane"
        ));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn dangerous_tool_honors_denial_reason() {
        let (hook, event_rx, approval_tx) = hook(false, false);
        approval_tx
            .send(ToolApprovalDecision {
                call_id: "other-call".into(),
                allowed: true,
                reason: None,
            })
            .unwrap();
        approval_tx
            .send(ToolApprovalDecision {
                call_id: "call-2".into(),
                allowed: false,
                reason: Some("Not approved".into()),
            })
            .unwrap();

        let flow = hook
            .approve_tool_call("terminal_exec", "call-2", "{}")
            .await;

        assert_eq!(flow, ToolDispatchDecision::Deny("Not approved".into()));
        assert!(matches!(
            event_rx.try_recv(),
            Ok(AgentEvent::ToolCallStart { call_id, .. }) if call_id == "call-2"
        ));
        assert!(matches!(
            event_rx.try_recv(),
            Ok(AgentEvent::ToolApprovalNeeded { call_id, .. }) if call_id == "call-2"
        ));
        assert!(matches!(
            event_rx.try_recv(),
            Ok(AgentEvent::ToolApprovalEnded { call_id }) if call_id == "call-2"
        ));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn auto_approved_tool_never_emits_pending_approval() {
        let (hook, event_rx, _approval_tx) = hook(true, false);
        assert_eq!(
            hook.approve_tool_call("terminal_exec", "auto-call", "{}")
                .await,
            ToolDispatchDecision::Allow
        );
        let events = event_rx.try_iter().collect::<Vec<_>>();
        assert!(events.iter().any(|event| matches!(
            event,
            AgentEvent::ToolCallStart { call_id, .. } if call_id == "auto-call"
        )));
        assert!(!events.iter().any(|event| matches!(
            event,
            AgentEvent::ToolApprovalNeeded { .. } | AgentEvent::ToolApprovalEnded { .. }
        )));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cancellation_releases_pending_approval() {
        let (hook, event_rx, _approval_tx) = hook(false, true);

        let flow = hook.approve_tool_call("file_write", "call-3", "{}").await;

        assert_eq!(
            flow,
            ToolDispatchDecision::Deny("Tool approval timed out or cancelled".into())
        );
        let events = event_rx.try_iter().collect::<Vec<_>>();
        assert!(events.iter().any(|event| matches!(
            event,
            AgentEvent::ToolApprovalNeeded { call_id, .. } if call_id == "call-3"
        )));
        assert!(events.iter().any(|event| matches!(
            event,
            AgentEvent::ToolApprovalEnded { call_id } if call_id == "call-3"
        )));
    }

    #[test]
    fn approval_wait_keeps_its_deadline_under_mismatched_decisions() {
        let (approval_tx, approval_rx) = crossbeam_channel::bounded(1);
        let keep_sending = Arc::new(AtomicBool::new(true));
        let sent = Arc::new(AtomicUsize::new(0));
        let sender_keep_sending = keep_sending.clone();
        let sender_sent = sent.clone();
        let sender = std::thread::spawn(move || {
            while sender_keep_sending.load(Ordering::Relaxed) {
                if approval_tx
                    .send_timeout(
                        ToolApprovalDecision {
                            call_id: "other-call".into(),
                            allowed: true,
                            reason: None,
                        },
                        std::time::Duration::from_millis(1),
                    )
                    .is_ok()
                {
                    sender_sent.fetch_add(1, Ordering::Relaxed);
                }
            }
        });
        let cancel_flag = AtomicBool::new(false);
        let timeout = std::time::Duration::from_millis(40);
        let started = std::time::Instant::now();

        let decision = wait_for_tool_approval(
            &approval_rx,
            &cancel_flag,
            "expected-call",
            timeout,
            std::time::Duration::from_millis(10),
        );
        let elapsed = started.elapsed();
        keep_sending.store(false, Ordering::Relaxed);
        sender.join().unwrap();

        assert!(decision.is_none());
        assert!(sent.load(Ordering::Relaxed) > 0);
        assert!(
            elapsed < std::time::Duration::from_millis(500),
            "mismatched approvals extended the deadline: {elapsed:?}"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn rig_streaming_loop_preserves_con_tool_and_text_events() {
        let model = MockCompletionModel::from_stream_turns([
            vec![
                MockStreamEvent::tool_call(
                    "tool-1",
                    ContractTool::NAME,
                    serde_json::json!({"value": "tool output"}),
                ),
                MockStreamEvent::final_response_with_total_tokens(4),
            ],
            vec![
                MockStreamEvent::text("final answer"),
                MockStreamEvent::final_response_with_total_tokens(6),
            ],
        ]);
        let calls = Arc::new(AtomicUsize::new(0));
        let (hook, event_rx, approval_tx) = hook(false, false);
        let approval_events = event_rx.clone();
        let approval = std::thread::spawn(move || {
            let timeout = std::time::Duration::from_secs(5);
            let AgentEvent::ToolCallStart {
                call_id: started, ..
            } = approval_events.recv_timeout(timeout).expect("tool start")
            else {
                panic!("expected tool start");
            };
            let AgentEvent::ToolApprovalNeeded { call_id, .. } = approval_events
                .recv_timeout(timeout)
                .expect("approval request")
            else {
                panic!("expected approval request");
            };
            assert_eq!(started, call_id);
            approval_tx
                .send(ToolApprovalDecision {
                    call_id: call_id.clone(),
                    allowed: true,
                    reason: None,
                })
                .expect("send approval");
            call_id
        });
        let agent = AgentBuilder::new(model)
            .tool(ContractTool {
                calls: calls.clone(),
            })
            .add_hook(hook)
            .default_max_turns(3)
            .build();

        let mut stream = agent.stream_prompt("run the contract tool").await;
        let mut final_output = None;
        while let Some(item) = stream.next().await {
            if let MultiTurnStreamItem::FinalResponse(response) =
                item.expect("Rig streaming loop should complete")
            {
                final_output = Some(response.output);
                break;
            }
        }

        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(final_output.as_deref(), Some("final answer"));

        let events = event_rx.try_iter().collect::<Vec<_>>();
        let start_call_id = approval.join().expect("approval thread should finish");
        assert!(!start_call_id.is_empty());
        assert!(events.iter().any(|event| matches!(
            event,
            AgentEvent::ToolCallComplete {
                call_id,
                tool_name,
                result,
            } if call_id == &start_call_id
                && tool_name == ContractTool::NAME
                && serde_json::from_str::<serde_json::Value>(result).ok()
                    == Some(serde_json::json!({"value": "tool output"}))
        )));
        assert!(
            events
                .iter()
                .any(|event| matches!(event, AgentEvent::Token(text) if text == "final answer"))
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn rig_streaming_loop_does_not_execute_denied_dangerous_tool() {
        let model = MockCompletionModel::from_stream_turns([
            vec![
                MockStreamEvent::tool_call(
                    "tool-2",
                    ContractTool::NAME,
                    serde_json::json!({"value": "must not execute"}),
                ),
                MockStreamEvent::final_response_with_total_tokens(4),
            ],
            vec![
                MockStreamEvent::text("denied"),
                MockStreamEvent::final_response_with_total_tokens(6),
            ],
        ]);
        let calls = Arc::new(AtomicUsize::new(0));
        let (hook, event_rx, approval_tx) = hook(false, false);
        let approval_event_rx = event_rx.clone();
        let approval_thread = std::thread::spawn(move || {
            loop {
                match approval_event_rx.recv_timeout(std::time::Duration::from_secs(5)) {
                    Ok(AgentEvent::ToolCallStart { call_id, .. }) => {
                        approval_tx
                            .send(ToolApprovalDecision {
                                call_id,
                                allowed: false,
                                reason: Some("Denied by test".into()),
                            })
                            .unwrap();
                        return;
                    }
                    Ok(_) => {}
                    Err(error) => panic!("tool approval event should arrive: {error}"),
                }
            }
        });
        let agent = AgentBuilder::new(model)
            .tool(ContractTool {
                calls: calls.clone(),
            })
            .add_hook(hook)
            .default_max_turns(3)
            .build();

        let mut stream = agent.stream_prompt("run the contract tool").await;
        while let Some(item) = stream.next().await {
            if matches!(
                item.expect("Rig streaming loop should recover from denied tool"),
                MultiTurnStreamItem::FinalResponse(_)
            ) {
                break;
            }
        }
        approval_thread
            .join()
            .expect("approval thread should finish");

        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert!(event_rx.try_iter().any(|event| matches!(
            event,
            AgentEvent::ToolCallComplete { result, .. } if result.contains("Denied by test")
        )));
    }
}

#[cfg(test)]
mod file_privacy_tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn file_reads_require_approval_and_disclose_default_scope() {
        for tool in ["file_read", "list_files", "search"] {
            let (event_tx, event_rx) = crossbeam_channel::unbounded();
            let (approval_tx, approval_rx) = crossbeam_channel::unbounded();
            let hook = ConHook::new(
                event_tx,
                approval_rx,
                false,
                Arc::new(AtomicBool::new(false)),
            )
            .with_workspace_root("/selected/project".into());
            approval_tx
                .send(ToolApprovalDecision {
                    call_id: "read-1".into(),
                    allowed: false,
                    reason: Some("Do not read files".into()),
                })
                .unwrap();
            let result = hook.approve_tool_call(tool, "read-1", "{}").await;
            assert!(matches!(result, ToolDispatchDecision::Deny(_)));
            let events: Vec<_> = event_rx.try_iter().collect();
            assert!(events.iter().any(|event| matches!(event,
                AgentEvent::ToolApprovalNeeded { args, .. }
                    if args.contains("/selected/project"))));
        }
    }
}
