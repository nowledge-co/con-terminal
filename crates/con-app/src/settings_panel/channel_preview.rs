use super::*;
use con_core::release_channel::{ReleaseChannel, host_arch, host_platform};
use con_update::{ChannelPreview, NoteBlock};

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

impl SettingsPanel {
    pub(super) fn channel_row(&self, channel: ReleaseChannel, cx: &Context<Self>) -> Div {
        let theme = cx.theme();
        let (target, name) = match channel {
            ReleaseChannel::Beta => (ReleaseChannel::Stable, "Stable"),
            ReleaseChannel::Stable => (ReleaseChannel::Beta, "Beta"),
            ReleaseChannel::Dev => return div(),
        };
        let (detail, action) = match &self.channel_preview {
            Preview::Closed => (
                format!(
                    "Considering {name}? Check the version and release notes before switching."
                ),
                format!("Preview {name}"),
            ),
            Preview::Loading { .. } => (format!("Checking {name}…"), "Cancel preview".to_owned()),
            Preview::Unpublished => (
                format!("No {name} release is published for this device yet."),
                "Done".to_owned(),
            ),
            Preview::Failed => (
                format!("Couldn’t verify the {name} release. Your channel hasn’t changed."),
                "Done".to_owned(),
            ),
            Preview::Ready(info, _) => {
                let message = if info.macos_dmg.is_some() {
                    "The two apps install separately. Sparkle keeps updating each on its own channel."
                } else if info.newer && !crate::updater::portable::can_select_channel() {
                    "For managed installations, switch through your package manager."
                } else if info.newer {
                    "Switching requires a restart."
                } else {
                    "This release is older than your installed version."
                };
                (
                    format!("{name} {}. {message}", info.version),
                    "Done".to_owned(),
                )
            }
        };
        let mut row = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .px(rems(1.))
            .pb(px(14.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(ui_px(theme, 12.))
                            .line_height(ui_px(theme, 17.))
                            .text_color(theme.muted_foreground)
                            .child(detail),
                    )
                    .child(
                        Button::new("preview-channel")
                            .small()
                            .ghost()
                            .label(action)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if matches!(this.channel_preview, Preview::Closed) {
                                    let runtime = this.oauth_runtime.clone();
                                    let request = runtime.spawn(fetch(target));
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
                                    this.channel_preview = Preview::Loading {
                                        _task: task,
                                        _abort: abort,
                                    };
                                } else {
                                    if let Preview::Loading { _abort, .. } = &this.channel_preview {
                                        _abort.abort();
                                    }
                                    this.channel_preview = Preview::Closed;
                                }
                                cx.notify();
                            })),
                    ),
            );
        if let Preview::Ready(info, selected) = &self.channel_preview {
            let mut notes = div()
                .id("preview-notes")
                .flex()
                .flex_col()
                .gap(px(6.))
                .max_h(px(176.))
                .overflow_y_scroll();
            for block in info.notes.iter().take(60) {
                let (text, weight) = match block {
                    NoteBlock::Heading(s) | NoteBlock::Subheading(s) => (s, FontWeight::SEMIBOLD),
                    NoteBlock::Body(s) => (s, FontWeight::NORMAL),
                    NoteBlock::Credit(_) => continue,
                };
                notes = notes.child(
                    div()
                        .text_size(ui_px(theme, 12.))
                        .line_height(ui_px(theme, 18.))
                        .font_weight(weight)
                        .child(text.clone()),
                );
            }
            row = row.child(notes);
            if let Some(url) = info.macos_dmg.clone() {
                let (app, current) = if target == ReleaseChannel::Stable {
                    ("con", "con Beta")
                } else {
                    ("con Beta", "con")
                };
                row = row.child(div().flex().flex_col().gap(px(6.))
                    .child(div().text_size(ui_px(theme, 12.)).line_height(ui_px(theme, 17.))
                        .text_color(theme.muted_foreground)
                        .child(format!("Drag {app} to Applications. Quit {current} before opening {app}. If you use Homebrew, switch casks instead.")))
                    .child(div().flex().items_center().justify_between()
                        .child(Button::new("homebrew-channel").small().ghost().label("Homebrew instructions")
                            .on_click(|_,_,cx| cx.open_url("https://con.nowledge.co/docs/install/#macos-with-homebrew")))
                        .child(Button::new("download-mac-channel").small().dialog_secondary(cx)
                            .label(format!("Download {name}"))
                            .on_click(move |_,_,cx| cx.open_url(&url)))));
            }
            if let Some(selected) = selected
                .as_ref()
                .filter(|_| crate::updater::portable::can_select_channel())
            {
                let selected = selected.clone();
                let action = Button::new("download-channel")
                    .small()
                    .dialog_secondary(cx)
                    .label(format!("Download {name}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        crate::updater::portable::select_channel(selected.clone());
                        this.channel_preview = Preview::Closed;
                        cx.notify();
                    }));
                let hint = div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_size(ui_px(theme, 12.))
                    .line_height(ui_px(theme, 17.))
                    .text_color(theme.muted_foreground)
                    .child("Your channel changes only after you confirm the restart.");
                row = row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(hint)
                        .child(action),
                );
            }
        }
        row
    }
}
