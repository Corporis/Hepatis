//! Keeping a copy that matters, and what is handed to the hooks the user
//! installed (spec/hooks.md, HEP-KEEP-*; not in Maccy). Hepatis knows no
//! receiver: it says what was kept, and a hook decides what that means.

use base64::Engine;
use serde_json::{Value, json};

use crate::item::{Item, Reading, percent_decode};
use crate::pasteboard as pb;
use crate::source::rfc3339_utc;

/// Two ⌘C presses this close together keep the copy.
pub const DOUBLE_COPY_MS: i64 = 400;
/// How long the "Kept" note shows, and ⌘Z can take a keep back.
pub const UNDO_MS: u64 = 3000;
/// How long a hook may run before Hepatis stops waiting and tries later.
pub const HOOK_TIMEOUT_MS: u64 = 30_000;

/// Whether the user chose to keep it, or a rule did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Explicit,
    Automatic,
}

impl Intent {
    fn as_str(self) -> &'static str {
        match self {
            Intent::Explicit => "explicit",
            Intent::Automatic => "automatic",
        }
    }
}

/// Tells a second ⌘C from a first.
#[derive(Clone, Copy, Debug, Default)]
pub struct DoubleCopy {
    last: Option<i64>,
}

impl DoubleCopy {
    /// ⌘C went down at `at` (ms). Returns when the first of a pair went down,
    /// if this press is the second; a third press starts a new pair.
    pub fn pressed(&mut self, at: i64) -> Option<i64> {
        match self.last.take() {
            Some(first) if (0..=DOUBLE_COPY_MS).contains(&(at - first)) => Some(first),
            _ => {
                self.last = Some(at);
                None
            }
        }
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

/// What a hook reads on standard input for a kept item (spec/hooks.md).
/// `reading` holds the item's data, with the text of its rich text when it
/// has no plain text (only the platform can extract that).
pub fn payload(item: &Item, reading: &Reading<'_>, intent: Intent, kept_at: i64) -> Vec<u8> {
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
        "event": "keep",
        "intent": intent.as_str(),
        "kept_at": rfc3339_utc(kept_at),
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
            kept_at: None,
        }
    }

    fn sent(data: &[Data]) -> Value {
        let item = item_of(data);
        serde_json::from_slice(&payload(&item, &Reading::plain(data), Intent::Explicit, 2_000))
            .unwrap()
    }

    #[test]
    fn a_second_press_soon_after_the_first_is_a_double_copy() {
        let mut double = DoubleCopy::default();
        assert_eq!(double.pressed(1_000), None);
        assert_eq!(double.pressed(1_300), Some(1_000));
        // A third press starts again.
        assert_eq!(double.pressed(1_500), None);
        assert_eq!(double.pressed(2_500), None);
        assert_eq!(double.pressed(2_900), Some(2_500));
    }

    #[test]
    fn presses_far_apart_are_two_copies() {
        let mut double = DoubleCopy::default();
        assert_eq!(double.pressed(1_000), None);
        assert_eq!(double.pressed(1_401), None);
        assert_eq!(double.pressed(1_700), Some(1_401));
    }

    #[test]
    fn text_is_sent_with_what_is_known_of_it() {
        let body = sent(&[Data::new(pb::STRING, "hello")]);
        assert_eq!(body["version"], 1);
        assert_eq!(body["event"], "keep");
        assert_eq!(body["intent"], "explicit");
        assert_eq!(body["kept_at"], "1970-01-01T00:00:02Z");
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
            serde_json::from_slice(&payload(&item, &reading, Intent::Automatic, 0)).unwrap();
        assert_eq!(body["item"]["text"], "hi");
        assert_eq!(body["intent"], "automatic");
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
