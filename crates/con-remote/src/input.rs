//! Browser input intentions. The surface owner applies these through its
//! platform key encoder or paste path after authorizing an input lease.
use serde::Deserialize;
use uuid::Uuid;

use crate::control::LeaseId;

pub const MAX_INPUT_JSON_BYTES: usize = 256 * 1024;
const MAX_TEXT_BYTES: usize = 40 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Modifiers {
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub meta: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Function(u8),
    Character(char),
}

impl Key {
    pub fn browser_name(&self) -> std::borrow::Cow<'static, str> {
        match self {
            Self::Enter => "Enter",
            Self::Escape => "Escape",
            Self::Tab => "Tab",
            Self::Backspace => "Backspace",
            Self::Delete => "Delete",
            Self::ArrowUp => "ArrowUp",
            Self::ArrowDown => "ArrowDown",
            Self::ArrowLeft => "ArrowLeft",
            Self::ArrowRight => "ArrowRight",
            Self::Home => "Home",
            Self::End => "End",
            Self::PageUp => "PageUp",
            Self::PageDown => "PageDown",
            Self::Insert => "Insert",
            Self::Function(number) => return format!("F{number}").into(),
            Self::Character(value) => return value.to_string().into(),
        }
        .into()
    }

    fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "Enter" => Self::Enter,
            "Escape" => Self::Escape,
            "Tab" => Self::Tab,
            "Backspace" => Self::Backspace,
            "Delete" => Self::Delete,
            "ArrowUp" => Self::ArrowUp,
            "ArrowDown" => Self::ArrowDown,
            "ArrowLeft" => Self::ArrowLeft,
            "ArrowRight" => Self::ArrowRight,
            "Home" => Self::Home,
            "End" => Self::End,
            "PageUp" => Self::PageUp,
            "PageDown" => Self::PageDown,
            "Insert" => Self::Insert,
            _ => {
                let mut chars = value.chars();
                let first = chars.next()?;
                if chars.next().is_none() && !first.is_control() {
                    return Some(Self::Character(first));
                }
                let number: u8 = value.strip_prefix('F')?.parse().ok()?;
                if !(1..=24).contains(&number) || value != format!("F{number}") {
                    return None;
                }
                Self::Function(number)
            }
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Input {
    Text(String),
    Paste(String),
    Key {
        key: Key,
        modifiers: Modifiers,
    },
    Tap {
        column: u16,
        row: u16,
        columns: u16,
        rows: u16,
    },
    Scroll {
        column: u16,
        row: u16,
        columns: u16,
        rows: u16,
        lines: i8,
    },
    Attachment(Uuid),
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum WireInput {
    Text {
        text: String,
    },
    Paste {
        text: String,
    },
    Key {
        key: String,
        #[serde(default)]
        modifiers: Modifiers,
    },
    Tap {
        column: u16,
        row: u16,
        columns: u16,
        rows: u16,
    },
    Scroll {
        column: u16,
        row: u16,
        columns: u16,
        rows: u16,
        lines: i8,
    },
    Attachment {
        upload_id: String,
    },
}

impl Input {
    /// Parse a length-bounded JSON control message. Never interpret plain
    /// text as key codes or permit caller-provided escape sequences. A
    /// paste intention still goes through the platform's normal paste policy.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > MAX_INPUT_JSON_BYTES {
            return None;
        }
        Self::validate(serde_json::from_slice(bytes).ok()?)
    }

    fn validate(wire: WireInput) -> Option<Self> {
        let valid = |text: &str, paste: bool| {
            !text.is_empty()
                && text.len() <= MAX_TEXT_BYTES
                && text
                    .chars()
                    .all(|ch| !ch.is_control() || (paste && matches!(ch, '\t' | '\n' | '\r')))
        };
        Some(match wire {
            WireInput::Text { text } if valid(&text, false) => Self::Text(text),
            WireInput::Paste { text } if valid(&text, true) => Self::Paste(text),
            WireInput::Key { key, modifiers } => Self::Key {
                key: Key::parse(&key)?,
                modifiers,
            },
            WireInput::Tap {
                column,
                row,
                columns,
                rows,
            } if column < columns && row < rows && columns <= 1024 && rows <= 1024 => Self::Tap {
                column,
                row,
                columns,
                rows,
            },
            WireInput::Scroll {
                column,
                row,
                columns,
                rows,
                lines,
            } if column < columns
                && row < rows
                && columns <= 1024
                && rows <= 1024
                && (1..=8).contains(&lines.unsigned_abs()) =>
            {
                Self::Scroll {
                    column,
                    row,
                    columns,
                    rows,
                    lines,
                }
            }
            WireInput::Attachment { upload_id } if upload_id.len() == 36 => {
                Self::Attachment(Uuid::parse_str(&upload_id).ok()?)
            }
            _ => return None,
        })
    }
}

#[derive(Debug)]
pub struct InputCommand {
    pub lease_id: LeaseId,
    pub sequence: u64,
    pub input: Input,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireCommand {
    lease_id: String,
    sequence: String,
    input: WireInput,
}

impl InputCommand {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > MAX_INPUT_JSON_BYTES {
            return None;
        }
        let wire: WireCommand = serde_json::from_slice(bytes).ok()?;
        if wire.lease_id.len() != 36 || wire.sequence.len() > 20 {
            return None;
        }
        let sequence: u64 = wire.sequence.parse().ok()?;
        if sequence == 0 || sequence.to_string() != wire.sequence {
            return None;
        }
        Some(Self {
            lease_id: LeaseId::from_uuid(Uuid::parse_str(&wire.lease_id).ok()?),
            sequence,
            input: Input::validate(wire.input)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_input_bounds_the_delta_and_grid() {
        for (lines, column, accepted) in [
            (-8, 1, true),
            (8, 1, true),
            (0, 1, false),
            (9, 1, false),
            (1, 80, false),
        ] {
            let wire = format!(
                r#"{{"kind":"scroll","column":{column},"row":0,"columns":80,"rows":24,"lines":{lines}}}"#
            );
            assert_eq!(Input::parse(wire.as_bytes()).is_some(), accepted);
        }
    }

    #[test]
    fn typed_input_keeps_text_paste_and_keys_distinct() {
        assert_eq!(
            Input::parse(r#"{"kind":"text","text":"你好 🧑🏽‍💻"}"#.as_bytes()),
            Some(Input::Text("你好 🧑🏽‍💻".into())),
        );
        assert_eq!(
            Input::parse(br#"{"kind":"paste","text":"line one\n\tline two"}"#),
            Some(Input::Paste("line one\n\tline two".into())),
        );
        assert_eq!(
            Input::parse(br#"{"kind":"key","key":"c","modifiers":{"ctrl":true}}"#),
            Some(Input::Key {
                key: Key::Character('c'),
                modifiers: Modifiers {
                    ctrl: true,
                    ..Default::default()
                },
            }),
        );
        assert_eq!(Key::parse("F24"), Some(Key::Function(24)));
    }

    #[test]
    fn tap_must_target_an_existing_cell_in_a_bounded_grid() {
        assert_eq!(
            Input::parse(br#"{ "kind":"tap", "column":7, "row":3, "columns":80, "rows":24 }"#),
            Some(Input::Tap {
                column: 7,
                row: 3,
                columns: 80,
                rows: 24
            }),
        );
        for invalid in [
            br#"{ "kind":"tap", "column":80, "row":3, "columns":80, "rows":24 }"#.as_slice(),
            br#"{ "kind":"tap", "column":0, "row":0, "columns":0, "rows":24 }"#,
            br#"{ "kind":"tap", "column":0, "row":0, "columns":1025, "rows":24 }"#,
        ] {
            assert!(Input::parse(invalid).is_none());
        }
    }

    #[test]
    fn input_command_keeps_the_full_u64_sequence() {
        let bytes = br#"{"lease_id":"d573f158-c53c-43b5-820f-edc6536a7022","sequence":"18446744073709551615","input":{"kind":"key","key":"Enter"}}"#;
        let command = InputCommand::parse(bytes).unwrap();
        assert_eq!(command.sequence, u64::MAX);
        assert_eq!(
            command.input,
            Input::Key {
                key: Key::Enter,
                modifiers: Modifiers::default()
            }
        );
        let zero = std::str::from_utf8(bytes)
            .unwrap()
            .replace("18446744073709551615", "00");
        assert!(InputCommand::parse(zero.as_bytes()).is_none());
    }

    #[test]
    fn escape_bytes_and_ambiguous_or_oversized_messages_are_rejected() {
        for input in [
            br#"{"kind":"text","text":"hello\n"}"#.as_slice(),
            br#"{"kind":"paste","text":"\u001b[201~"}"#,
            br#"{"kind":"key","key":"F01"}"#,
            br#"{"kind":"key","key":"Enter","text":"unrelated"}"#,
            br#"{"kind":"key","key":"Enter","modifiers":{"super":true}}"#,
        ] {
            assert_eq!(Input::parse(input), None);
        }
        assert_eq!(Input::parse(&vec![b' '; MAX_INPUT_JSON_BYTES + 1]), None);
    }
}
