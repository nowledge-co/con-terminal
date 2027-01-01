use super::*;
use con_core::release_channel::{ReleaseChannel, host_arch, host_platform};
use con_update::ChannelPreview;

#[derive(Default)]
pub(super) enum Preview {
    #[default]
    Closed,
    Loading {
        _abort: tokio::task::AbortHandle,
        _task: gpui::Task<()>,
    },
    Unpublished,
    Failed,
    Ready(ChannelPreview, Option<con_update::Release>),
}

async fn fetch(target: ReleaseChannel) -> anyhow::Result<Preview> {
    let platform = if crate::updater::portable::review_enabled() {
        "linux"
    } else {
        host_platform()
    };
    let url = target.feed_url(platform, host_arch());
    let response = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()?
        .get(url)
        .send()
        .await?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(Preview::Unpublished);
    }
    let xml = crate::updater::feed_text(response).await?;
    let preview = con_update::preview_channel(
        &xml,
        platform,
        host_arch(),
        con_update::BUILD_VERSION,
        target.name(),
    )?;
    let selected = if preview.newer && matches!(platform, "windows" | "linux") {
        Some(con_update::parse_feed(&xml, platform, host_arch())?)
    } else {
        None
    };
    Ok(Preview::Ready(preview, selected))
}

impl Preview {
    // A switch may show a requested channel only while a check or actionable
    // handoff is pending. Never present a rejected change as installed.
    fn requested(&self) -> bool {
        matches!(self, Self::Loading { .. }) || matches!(self, Self::Ready(info, _) if info.newer)
    }
}

impl SettingsPanel {
    fn request_channel(&mut self, target: ReleaseChannel, cx: &mut Context<Self>) {
        if self.channel_preview.requested() {
            if let Preview::Loading { _abort, .. } = &self.channel_preview {
                _abort.abort();
            }
            self.channel_preview = Preview::Closed;
        } else {
            let request = self.oauth_runtime.spawn(fetch(target));
            let abort = request.abort_handle();
            let task = cx.spawn(async move |this, cx| {
                let result = request
                    .await
                    .ok()
                    .and_then(|r| r.ok())
                    .unwrap_or(Preview::Failed);
                let _ = this.update(cx, |panel, cx| {
                    panel.channel_preview = result;
                    cx.notify();
                });
            });
            self.channel_preview = Preview::Loading {
                _task: task,
                _abort: abort,
            };
        }
        cx.notify();
    }

    pub(super) fn channel_row(&self, channel: ReleaseChannel, cx: &Context<Self>) -> Div {
        let theme = cx.theme();
        let (target, name) = match channel {
            ReleaseChannel::Beta => (ReleaseChannel::Stable, "Stable"),
            ReleaseChannel::Stable => (ReleaseChannel::Beta, "Beta"),
            ReleaseChannel::Dev => return div(),
        };
        let managed =
            crate::updater::portable::enabled() && crate::updater::portable::managed().is_some();
        let current_beta = channel == ReleaseChannel::Beta;
        let hint = if managed {
            "Switch channels through your package manager.".to_string()
        } else {
            match &self.channel_preview {
                Preview::Closed if current_beta => "Turn off to switch to Stable.".to_string(),
                Preview::Closed => "Try new features before they reach Stable.".to_string(),
                Preview::Loading { .. } => format!("Checking for {name} releases…"),
                Preview::Failed => format!("Couldn’t check {name}. Toggle again to retry."),
                Preview::Unpublished => format!("No {name} release is available yet."),
                Preview::Ready(info, _) if !info.newer => format!(
                    "{name} {} is older. Your version is unchanged.",
                    info.version
                ),
                Preview::Ready(info, _) if info.macos_dmg.is_some() => format!(
                    "Install {} {} in Applications, then quit {} and open {}.",
                    target.display_name(),
                    info.version,
                    channel.display_name(),
                    target.display_name()
                ),
                Preview::Ready(info, _) => format!(
                    "Download {name} {} and restart to finish switching.",
                    info.version
                ),
            }
        };
        let checked = current_beta ^ (!managed && self.channel_preview.requested());
        let mut row = div().flex().flex_col().child(toggle_row(
            "Beta updates",
            &hint,
            Switch::new("beta-updates")
                .accessibility_label("Beta updates")
                .small()
                .checked(checked)
                .disabled(managed)
                .on_click(cx.listener(move |this, _, _, cx| this.request_channel(target, cx))),
            theme,
            false,
        ));
        if managed {
            return row;
        }
        if let Preview::Ready(info, selected) = &self.channel_preview {
            if !info.newer {
                return row;
            }
            let notes_url = format!(
                "https://github.com/nowledge-co/con-terminal/releases/tag/v{}",
                info.version
            );
            let actions = div()
                .flex()
                .items_center()
                .justify_end()
                .flex_wrap()
                .gap(px(8.))
                .px(rems(1.))
                .pb(px(12.))
                .child(
                    Button::new("channel-notes")
                        .small()
                        .ghost()
                        .label("Release notes")
                        .on_click(move |_, _, cx| cx.open_url(&notes_url)),
                );
            if let Some(url) = info.macos_dmg.clone() {
                row = row.child(
                    actions
                        .child(
                            Button::new("homebrew-channel")
                                .small()
                                .ghost()
                                .label("Using Homebrew?")
                                .on_click(|_, _, cx| {
                                    cx.open_url(
                                        "https://con.nowledge.co/docs/install/#macos-with-homebrew",
                                    )
                                }),
                        )
                        .child(
                            Button::new("download-mac-channel")
                                .small()
                                .dialog_secondary(cx)
                                .label(format!("Download {name}"))
                                .on_click(move |_, _, cx| cx.open_url(&url)),
                        ),
                );
            } else if let Some(selected) = selected
                .as_ref()
                .filter(|_| crate::updater::portable::can_select_channel())
            {
                let selected = selected.clone();
                row = row.child(
                    actions.child(
                        Button::new("download-channel")
                            .small()
                            .dialog_secondary(cx)
                            .label(format!("Download {name}"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                crate::updater::portable::select_channel(selected.clone());
                                this.channel_preview = Preview::Closed;
                                cx.notify();
                            })),
                    ),
                );
            }
        }
        row
    }
}

#[cfg(test)]
mod tests {
    use super::{ChannelPreview, Preview};

    #[test]
    fn only_an_available_upgrade_can_leave_the_switch_pending() {
        for state in [Preview::Closed, Preview::Failed, Preview::Unpublished] {
            assert!(!state.requested());
        }
        for newer in [false, true] {
            let info = ChannelPreview {
                macos_dmg: newer.then(|| "https://example.org/con.dmg".into()),
                version: "1.0.4".into(),
                newer,
                notes: vec![],
            };
            assert_eq!(Preview::Ready(info, None).requested(), newer);
        }
    }
}
