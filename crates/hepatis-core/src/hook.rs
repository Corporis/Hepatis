//! Hook phases, payloads and delivery outcomes.

use base64::Engine;
use serde_json::{Value, json};

use crate::item::{Item, Reading, percent_decode};
use crate::pasteboard as pb;
use crate::source::rfc3339_utc;

/// How long a hook may run before Hepatis stops waiting and tries later.
pub const HOOK_TIMEOUT_MS: u64 = 30_000;

/// Executables use a phase prefix, for example post-copy.archive.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    PreCopy,
    PostCopy,
    PrePaste,
    PostPaste,
}
impl Phase {
    pub const ALL: [Self; 4] = [Self::PreCopy, Self::PostCopy, Self::PrePaste, Self::PostPaste];
    pub fn name(self) -> &'static str {
        match self {
            Self::PreCopy => "pre-copy",
            Self::PostCopy => "post-copy",
            Self::PrePaste => "pre-paste",
            Self::PostPaste => "post-paste",
        }
    }
    pub fn matches(self, name: &str) -> bool {
        name == self.name()
            || name
                .strip_prefix(self.name())
                .is_some_and(|rest| rest.starts_with('.') && rest.len() > 1)
    }
}

/// The same for every copy of the same content: the hashes of what is not
/// volatile, in a fixed order.
pub fn key(item: &Item) -> String {
    let mut parts: Vec<String> = item
        .contents
        .iter()
        .filter(|c| !pb::VOLATILE.contains(&c.kind.as_str()))
        .map(|c| format!("{}:{}", c.kind, hex(&c.hash)))
        .collect();
    parts.sort();
    format!("hepatis-{}", hex(&crate::item::hash(parts.join("\n").as_bytes())))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The text is one web address and nothing else.
fn is_link(text: &str) -> bool {
    let text = text.trim();
    (text.starts_with("https://") || text.starts_with("http://"))
        && !text.chars().any(char::is_whitespace)
}

/// What a hook reads on standard input for one action (spec/hooks.md).
/// `reading` holds the item's data, with the text of its rich text when it
/// has no plain text (only the platform can extract that).
pub fn payload(item: &Item, reading: &Reading<'_>, phase: Phase, triggered_at: i64) -> Vec<u8> {
    let files: Vec<String> = reading
        .file_urls()
        .iter()
        .map(|url| percent_decode(url.strip_prefix("file://").unwrap_or(url)))
        .collect();
    let text = [reading.text(), reading.rtf_text, reading.html_text]
        .into_iter()
        .flatten()
        .find(|t| !t.is_empty());
    const IMAGE_ORDER: [&str; 4] = [pb::PNG, pb::JPEG, pb::HEIC, pb::TIFF];
    let image = IMAGE_ORDER.iter().find_map(|uti| {
        let data = reading.data.iter().find(|d| d.kind == *uti)?;
        let base64 = base64::engine::general_purpose::STANDARD.encode(&data.bytes);
        Some(json!({ "uti": uti, "base64": base64 }))
    });
    let kind = if !files.is_empty() {
        "file"
    } else if image.is_some() {
        "image"
    } else if text.is_some_and(is_link) {
        "link"
    } else {
        "text"
    };
    let source = reading
        .data
        .iter()
        .find(|d| d.kind == pb::CORPORIS_SOURCE)
        .and_then(|d| serde_json::from_slice::<Value>(&d.bytes).ok())
        .filter(Value::is_object);
    let body = json!({
        "version": 1,
        "event": phase.name(),
        "intent": "explicit",
        "triggered_at": rfc3339_utc(triggered_at),
        "key": key(item),
        "item": {
            "kind": kind,
            "title": item.title,
            "application": item.application,
            "first_copied_at": rfc3339_utc(item.first_copied_at),
            "last_copied_at": rfc3339_utc(item.last_copied_at),
            "number_of_copies": item.number_of_copies,
            "text": text,
            "image": image,
            "files": files,
            "source": source,
        },
    });
    serde_json::to_vec(&body).expect("a JSON value always writes")
}

/// How a hook run ended, as spec/hooks.md reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// It asked to be tried again later, or took too long.
    Retry,
    /// With the last line of its standard error.
    Failed(String),
}

impl Outcome {
    /// `exited_ok`: the hook exited with status 0.
    pub fn of(exited_ok: bool, stdout: &str, stderr: &str) -> Outcome {
        if exited_ok {
            return Outcome::Done;
        }
        let last = |text: &str| {
            text.lines().map(str::trim).rfind(|line| !line.is_empty()).unwrap_or("").to_string()
        };
        if last(stdout) == "retry" {
            return Outcome::Retry;
        }
        Outcome::Failed(last(stderr))
    }
}

/// When to try a hook again after `attempts` tries: 10 s, 30 s, 1 min,
/// 5 min, 15 min, then every hour.
pub fn retry_after_ms(attempts: u32) -> i64 {
    const STEPS: [i64; 5] = [10, 30, 60, 300, 900];
    let seconds = STEPS.get(attempts.saturating_sub(1) as usize).copied().unwrap_or(3600);
    seconds * 1000
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::{Content, Data};

    fn item_of(data: &[Data]) -> Item {
        Item {
            id: 7,
            application: Some("com.apple.Safari".into()),
            first_copied_at: 0,
            last_copied_at: 1_000,
            number_of_copies: 2,
            pin: None,
            title: "title".into(),
            contents: data.iter().map(Content::from).collect(),
        }
    }

    fn sent(data: &[Data]) -> Value {
        let item = item_of(data);
        serde_json::from_slice(&payload(&item, &Reading::plain(data), Phase::PostCopy, 2_000))
            .unwrap()
    }

    #[test]
    fn only_the_exact_phase_matches() {
        for phase in Phase::ALL {
            let file = format!("{}.example", phase.name());
            assert_eq!(
                Phase::ALL.into_iter().filter(|p| p.matches(&file)).collect::<Vec<_>>(),
                [phase]
            );
            assert!(!phase.matches("unrelated"));
            assert!(!phase.matches("post-copy-other"));
        }
    }

    #[test]
    fn text_is_sent_with_what_is_known_of_it() {
        let body = sent(&[Data::new(pb::STRING, "hello")]);
        assert_eq!(body["version"], 1);
        assert_eq!(body["event"], "post-copy");
        assert_eq!(body["intent"], "explicit");
        assert_eq!(body["triggered_at"], "1970-01-01T00:00:02Z");
        let item = &body["item"];
        assert_eq!(item["kind"], "text");
        assert_eq!(item["text"], "hello");
        assert_eq!(item["application"], "com.apple.Safari");
        assert_eq!(item["number_of_copies"], 2);
        assert_eq!(item["last_copied_at"], "1970-01-01T00:00:01Z");
        assert!(item["image"].is_null());
        assert!(item["source"].is_null());
        assert_eq!(item["files"], json!([]));
    }

    #[test]
    fn one_web_address_is_a_link() {
        assert_eq!(
            sent(&[Data::new(pb::STRING, " https://example.com/a ")])["item"]["kind"],
            "link"
        );
        assert_eq!(
            sent(&[Data::new(pb::STRING, "see https://example.com")])["item"]["kind"],
            "text"
        );
    }

    #[test]
    fn an_image_goes_as_base64_preferring_png() {
        let body = sent(&[Data::new(pb::TIFF, vec![1, 2]), Data::new(pb::PNG, vec![0xff])]);
        assert_eq!(body["item"]["kind"], "image");
        assert_eq!(body["item"]["image"], json!({ "uti": pb::PNG, "base64": "/w==" }));
    }

    #[test]
    fn files_go_as_paths() {
        let body = sent(&[
            Data::new(pb::FILE_URL, "file:///Users/me/A%20paper.pdf"),
            Data::new(pb::STRING, "A paper.pdf"),
        ]);
        assert_eq!(body["item"]["kind"], "file");
        assert_eq!(body["item"]["files"], json!(["/Users/me/A paper.pdf"]));
    }

    #[test]
    fn the_source_goes_as_it_came() {
        let record =
            r#"{"client":"oculi","captured_at":"2026-12-18T10:00:00Z","url":"https://a.b"}"#;
        let body = sent(&[Data::new(pb::STRING, "x"), Data::new(pb::CORPORIS_SOURCE, record)]);
        assert_eq!(body["item"]["source"]["client"], "oculi");
        assert_eq!(body["item"]["source"]["url"], "https://a.b");
        let broken = sent(&[Data::new(pb::STRING, "x"), Data::new(pb::CORPORIS_SOURCE, "[1]")]);
        assert!(broken["item"]["source"].is_null());
    }

    #[test]
    fn rich_text_without_plain_text_sends_its_text() {
        let data = [Data::new(pb::RTF, "{\\rtf1 hi}")];
        let item = item_of(&data);
        let reading = Reading { data: &data, rtf_text: Some("hi"), html_text: None };
        let body: Value =
            serde_json::from_slice(&payload(&item, &reading, Phase::PrePaste, 0)).unwrap();
        assert_eq!(body["item"]["text"], "hi");
        assert_eq!(body["event"], "pre-paste");
    }

    #[test]
    fn the_key_ignores_what_changes_from_copy_to_copy() {
        let a = item_of(&[Data::new(pb::STRING, "x"), Data::new(pb::CORPORIS_SOURCE, "{}")]);
        let b = item_of(&[Data::new(pb::CORPORIS_SOURCE, "{\"a\":1}"), Data::new(pb::STRING, "x")]);
        let c = item_of(&[Data::new(pb::STRING, "y")]);
        assert_eq!(key(&a), key(&b));
        assert_ne!(key(&a), key(&c));
        assert!(key(&a).starts_with("hepatis-") && key(&a).len() == 8 + 64);
    }

    #[test]
    fn how_a_run_ended() {
        assert_eq!(Outcome::of(true, "retry", ""), Outcome::Done);
        assert_eq!(Outcome::of(false, "working\nretry\n", ""), Outcome::Retry);
        assert_eq!(
            Outcome::of(false, "", "warning\nno such item\n\n"),
            Outcome::Failed("no such item".into())
        );
        assert_eq!(Outcome::of(false, "", ""), Outcome::Failed(String::new()));
    }

    #[test]
    fn retries_slow_down_to_hourly() {
        let seconds: Vec<i64> = (1..=7).map(|n| retry_after_ms(n) / 1000).collect();
        assert_eq!(seconds, [10, 30, 60, 300, 900, 3600, 3600]);
    }
}
