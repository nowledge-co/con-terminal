//! Runtime-only font selection. Never serialize a machine's font inventory.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CjkFallback {
    #[default]
    Auto,
    System,
    ZhCn,
    ZhTw,
    ZhHk,
    Ja,
    Ko,
}

impl CjkFallback {
    fn regional(self, locale: &str) -> Self {
        if self != Self::Auto {
            return self;
        }
        let tag = locale
            .split(['.', '@'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let mut parts = tag.split(['-', '_']);
        match parts.next() {
            Some("ja") => Self::Ja,
            Some("ko") => Self::Ko,
            Some("zh") => {
                let tags: Vec<_> = parts.take_while(|part| part.len() > 1).collect();
                if tags.contains(&"hans") {
                    Self::ZhCn
                } else if tags.contains(&"hk") || tags.contains(&"mo") {
                    Self::ZhHk
                } else if tags.contains(&"hant") || tags.contains(&"tw") {
                    Self::ZhTw
                } else if tags.contains(&"cn") || tags.contains(&"sg") || tags.contains(&"my") {
                    Self::ZhCn
                } else {
                    Self::System
                }
            }
            _ => Self::System,
        }
    }

    /// Auto only promotes regional coding fonts. For a manual region request
    /// also consider native UI families before the unrestricted OS cascade.
    pub fn installed(self, locale: &str, fonts: &[String]) -> Option<&'static str> {
        let (mono, native): (&[&'static str], &[&'static str]) = match self.regional(locale) {
            Self::ZhCn => (
                &[
                    "Maple Mono CN",
                    "Maple Mono NF CN",
                    "Sarasa Mono SC",
                    "Noto Sans Mono CJK SC",
                ],
                &["PingFang SC", "Microsoft YaHei", "Noto Sans CJK SC"],
            ),
            Self::ZhTw => (
                &["Sarasa Mono TC", "Noto Sans Mono CJK TC"],
                &["PingFang TC", "Microsoft JhengHei", "Noto Sans CJK TC"],
            ),
            Self::ZhHk => (
                &["Sarasa Mono HC", "Noto Sans Mono CJK HK"],
                &["PingFang HK", "Noto Sans CJK HK"],
            ),
            Self::Ja => (
                &["Sarasa Mono J", "Noto Sans Mono CJK JP"],
                &["Hiragino Sans", "Yu Gothic", "Noto Sans CJK JP"],
            ),
            Self::Ko => (
                &["Sarasa Mono K", "Noto Sans Mono CJK KR"],
                &["Apple SD Gothic Neo", "Malgun Gothic", "Noto Sans CJK KR"],
            ),
            _ => return None,
        };
        mono.iter()
            .chain(if self == Self::Auto { &[][..] } else { native })
            .copied()
            .find(|name| fonts.iter().any(|family| family.eq_ignore_ascii_case(name)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn language_and_script_respect_the_primary_locale() {
        let fonts = [
            "Maple Mono CN",
            "Sarasa Mono SC",
            "Sarasa Mono TC",
            "Sarasa Mono HC",
            "Noto Sans Mono CJK JP",
            "Sarasa Mono K",
        ]
        .map(String::from);
        for (locale, expected) in [
            ("zh_CN.UTF-8", 0),
            ("zh-Hans-TW", 0),
            ("zh-SG", 0),
            ("zh-Hant", 2),
            ("zh-Hant-HK", 3),
            ("ja-JP", 4),
            ("ko_KR", 5),
        ] {
            assert_eq!(
                CjkFallback::Auto.installed(locale, &fonts),
                Some(fonts[expected].as_str())
            );
        }
        for locale in ["en-US", "C", "zh", "zh-u-rg-cnzzzz", ""] {
            assert_eq!(CjkFallback::Auto.installed(locale, &fonts), None);
        }
        assert_eq!(CjkFallback::System.installed("zh-CN", &fonts), None);
        assert_eq!(
            CjkFallback::ZhCn.installed("ja", &fonts[1..]),
            Some("Sarasa Mono SC")
        );
        let system = ["PingFang SC".into()];
        assert_eq!(CjkFallback::Auto.installed("zh-CN", &system), None);
        assert_eq!(
            CjkFallback::ZhCn.installed("en", &system),
            Some("PingFang SC")
        );
        assert_eq!(CjkFallback::Ja.installed("zh-CN", &system), None);
    }
    #[test]
    fn preferences_do_not_rewrite_the_authored_cascade() {
        let source = "font-family = OpenMono Nerd\nfont-family = Example\ncon.terminal.cjk_fallback = zh-cn\n";
        let mut config = super::super::ghostty::parse(source, None).unwrap();
        assert_eq!(config.terminal.cjk_fallback, CjkFallback::ZhCn);
        assert_eq!(config.terminal.font_fallback, ["Example"]);
        config.terminal.cjk_fallback = CjkFallback::Ko;
        let saved = super::super::ghostty::render(&config).unwrap();
        assert_eq!(
            super::super::ghostty::parse(&saved, None)
                .unwrap()
                .terminal
                .cjk_fallback,
            CjkFallback::Ko
        );
        assert!(
            !config
                .native_config_text()
                .unwrap()
                .contains("cjk_fallback")
        );
        assert!(!saved.contains("Maple"));
        assert!(super::super::ghostty::parse("con.terminal.cjk_fallback = bogus", None).is_err());
    }
}
