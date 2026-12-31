//! Resolve the regional tail at config application, never while shaping cells.
use con_core::config::{CjkFallback, TerminalConfig, sanitize_terminal_font_fallback};
use std::sync::OnceLock;

pub(crate) fn regional(config: &TerminalConfig, cx: &gpui::App) -> Option<&'static str> {
    static LOCALE: OnceLock<String> = OnceLock::new();
    static REGIONS: OnceLock<[(CjkFallback, Option<&'static str>); 6]> = OnceLock::new();
    let locale = LOCALE.get_or_init(|| sys_locale::get_locale().unwrap_or_default());
    if config.cjk_fallback == CjkFallback::System {
        return None;
    }
    let regions = REGIONS.get_or_init(|| {
        let fonts = cx.text_system().all_font_names();
        use CjkFallback::*;
        [Auto, ZhCn, ZhTw, ZhHk, Ja, Ko].map(|key| (key, key.installed(locale, &fonts)))
    });
    let (_, family) = regions
        .iter()
        .find(|(key, _)| *key == config.cjk_fallback)?;
    additional(config, *family)
}

fn additional(config: &TerminalConfig, family: Option<&'static str>) -> Option<&'static str> {
    let family = family?;
    (!config.font_family.trim().eq_ignore_ascii_case(family)
        && !config
            .font_fallback
            .iter()
            .any(|font| font.trim().eq_ignore_ascii_case(family)))
    .then_some(family)
}

pub(crate) fn cascade(config: &TerminalConfig, region: Option<&str>) -> Vec<String> {
    let mut result = sanitize_terminal_font_fallback(&config.font_fallback, &config.font_family);
    if let Some(family) = region {
        // The private font collection owns prompt icons before any inferred family.
        result.push("IoskeleyMono".into());
        result.push(family.into());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regional_face_stays_after_explicit_choices_and_bundled_icons() {
        let mut config = TerminalConfig {
            font_family: "Example".into(),
            font_fallback: vec!["Other".into()],
            ..Default::default()
        };
        let fonts = ["Maple Mono CN".into()];
        assert_eq!(
            cascade(
                &config,
                additional(&config, config.cjk_fallback.installed("zh-CN", &fonts))
            ),
            ["Other", "IoskeleyMono", "Maple Mono CN"]
        );
        config.font_fallback.insert(0, "maple mono cn".into());
        assert_eq!(
            cascade(
                &config,
                additional(&config, config.cjk_fallback.installed("zh-CN", &fonts))
            ),
            config.font_fallback
        );
        config.font_fallback.clear();
        config.font_family = "Maple Mono CN".into();
        assert_eq!(
            additional(&config, config.cjk_fallback.installed("zh-CN", &fonts)),
            None
        );
    }
}
