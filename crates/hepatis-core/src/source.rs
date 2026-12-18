//! Where a copy came from, for the Corporis apps (HEP-SOURCE-*; not in Maccy).
//!
//! The record is `NewSource` from Cerebri's `spec/api-v1.yaml`, carried as the
//! pasteboard type [`pb::CORPORIS_SOURCE`]. Oculi writes it; Hepatis keeps it
//! and writes it back. For other apps Hepatis makes one from what they put on
//! the pasteboard themselves, and never guesses.

use serde::{Deserialize, Serialize};

use crate::item::Data;
use crate::pasteboard as pb;

#[derive(Debug, Default, Serialize, Deserialize)]
struct Record {
    client: String,
    captured_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    application: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    window_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    document: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    page: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    observed_by: Option<serde_json::Value>,
}

/// What the preview says about a source.
#[derive(Debug, PartialEq, Eq)]
pub struct Shown {
    /// A host name, or a file's name.
    pub place: String,
    /// Counted from 1, for people.
    pub page: Option<u32>,
    /// What opening it opens.
    pub link: String,
}

fn web_address(text: &str) -> Option<String> {
    let text = text.trim();
    let fits = (text.starts_with("https://") || text.starts_with("http://")) && text.len() <= 8000;
    (fits && !text.chars().any(char::is_whitespace)).then(|| text.to_owned())
}

/// A source made from what the copying app said about itself: Chromium's
/// source URL, or the main address of a Safari web archive (read by the
/// platform, as the archive itself is never stored). `None` if the copy
/// carries one already, or says nothing.
pub fn from_pasteboard(data: &[Data], archive_url: Option<&str>, now_ms: i64) -> Option<Data> {
    if data.iter().any(|d| d.kind == pb::CORPORIS_SOURCE) {
        return None;
    }
    let chromium = data
        .iter()
        .find(|d| d.kind == pb::CHROMIUM_SOURCE_URL)
        .and_then(|d| std::str::from_utf8(&d.bytes).ok())
        .and_then(web_address);
    let url = chromium.or_else(|| archive_url.and_then(web_address))?;
    let record = Record {
        client: "hepatis".into(),
        captured_at: rfc3339_utc(now_ms),
        url: Some(url),
        observed_by: Some(serde_json::json!({ "url": "pasteboard" })),
        ..Record::default()
    };
    let bytes = serde_json::to_vec(&record).ok()?;
    Some(Data::new(pb::CORPORIS_SOURCE, bytes))
}

/// For the preview. Only web addresses and PDF files are offered for opening:
/// any app can put a source on the pasteboard, and a file could be an app.
pub fn shown(bytes: &[u8]) -> Option<Shown> {
    let record: Record = serde_json::from_slice(bytes).ok()?;
    let pdf = |d: &String| d.starts_with("file://") && d.to_ascii_lowercase().ends_with(".pdf");
    if let Some(document) = record.document.filter(pdf) {
        let name = document.rsplit('/').next().unwrap_or(&document);
        let name = decode(name);
        return Some(Shown { place: name, page: record.page.map(|p| p + 1), link: document });
    }
    let url = record.url.as_deref().and_then(web_address)?;
    let host = url.split("://").nth(1).unwrap_or("").split(['/', '?', '#']).next().unwrap_or("");
    let place = host.trim_start_matches("www.").to_owned();
    Some(Shown { place, page: None, link: url })
}

/// The kind of app a copy came from. The preview says more about each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Browser,
    Reader,
    Zotero,
    Terminal,
    Other,
}

/// Apps by bundle id and by the name the window list gives them.
const KINDS: [(&str, &str, Kind); 15] = [
    ("com.google.Chrome", "Google Chrome", Kind::Browser),
    ("com.apple.Safari", "Safari", Kind::Browser),
    ("com.microsoft.edgemac", "Microsoft Edge", Kind::Browser),
    ("com.brave.Browser", "Brave Browser", Kind::Browser),
    ("company.thebrowser.Browser", "Arc", Kind::Browser),
    ("com.vivaldi.Vivaldi", "Vivaldi", Kind::Browser),
    ("org.chromium.Chromium", "Chromium", Kind::Browser),
    ("org.mozilla.firefox", "Firefox", Kind::Browser),
    ("net.sourceforge.skim-app.skim", "Skim", Kind::Reader),
    ("com.apple.Preview", "Preview", Kind::Reader),
    ("org.zotero.zotero", "Zotero", Kind::Zotero),
    ("com.apple.Terminal", "Terminal", Kind::Terminal),
    ("com.googlecode.iterm2", "iTerm2", Kind::Terminal),
    ("dev.corporis.nervi", "Nervi", Kind::Terminal),
    ("dev.corporis.cordis", "Cordis", Kind::Terminal),
];

/// The kind of the app named `app`: a bundle id or a name.
pub fn kind_of(app: Option<&str>) -> Kind {
    let Some(app) = app else { return Kind::Other };
    KINDS.iter().find(|(id, name, _)| *id == app || *name == app).map_or(Kind::Other, |k| k.2)
}

impl Kind {
    /// In the preview, translated by the caller.
    pub fn name(self) -> Option<&'static str> {
        match self {
            Kind::Browser => Some("Browser"),
            Kind::Reader => Some("PDF reader"),
            Kind::Zotero => Some("Zotero"),
            Kind::Terminal => Some("Terminal"),
            Kind::Other => None,
        }
    }
}

/// One line of the opened Source: a label to translate, its value, and what
/// clicking it opens.
#[derive(Debug, PartialEq, Eq)]
pub struct Row {
    pub label: &'static str,
    pub value: String,
    pub link: Option<String>,
}

/// The Source of the preview: one line closed, the rows for its kind open.
#[derive(Debug, PartialEq, Eq)]
pub struct View {
    /// A host, a file's name, or else the app's name.
    pub place: Option<String>,
    pub kind: Kind,
    pub rows: Vec<Row>,
}

/// What the preview says about where a copy came from. `record` is the
/// item's `dev.corporis.source`, `app` the app in front at the copy (a bundle
/// id) and `app_name` its name. The record's own app, which Oculi gives for
/// the window it captured, comes first.
pub fn view(record: Option<&[u8]>, app: Option<&str>, app_name: Option<String>) -> View {
    let record: Record = record.and_then(|b| serde_json::from_slice(b).ok()).unwrap_or_default();
    let shown = shown_record(&record);
    let kind = match kind_of(record.application.as_deref()) {
        Kind::Other => kind_of(app),
        kind => kind,
    };
    let name = record.application.clone().or(app_name);
    let mut rows = Vec::new();
    let mut row = |label, value: Option<String>, link: Option<String>| {
        if let Some(value) = value.filter(|v| !v.trim().is_empty()) {
            rows.push(Row { label, value, link });
        }
    };
    row("Kind:", kind.name().map(str::to_owned), None);
    let url = record.url.as_deref().and_then(web_address);
    let file = shown.as_ref().filter(|s| s.link.starts_with("file://"));
    match kind {
        Kind::Browser => {
            row("Title:", record.window_title.clone(), None);
            row("Address:", url.clone(), url.clone());
        }
        Kind::Reader | Kind::Zotero => {
            row("File:", file.map(|f| f.place.clone()), file.map(|f| f.link.clone()));
            row("Page:", file.and_then(|f| f.page).map(|p| p.to_string()), None);
            row("Folder:", file.and_then(|f| folder(&f.link)), None);
            row("Address:", url.clone(), url.clone());
        }
        Kind::Terminal => row("Window:", record.window_title.clone(), None),
        Kind::Other => {
            row("App:", name.clone(), None);
            row("Window:", record.window_title.clone(), None);
            row("Address:", url.clone(), url.clone());
            row("File:", file.map(|f| f.place.clone()), file.map(|f| f.link.clone()));
        }
    }
    View { place: shown.map(|s| s.place).or(name), kind, rows }
}

fn shown_record(record: &Record) -> Option<Shown> {
    shown(&serde_json::to_vec(record).ok()?)
}

/// The folder a `file://` link is in, as a path.
fn folder(link: &str) -> Option<String> {
    let path = decode(link.strip_prefix("file://")?);
    let (parent, _) = path.rsplit_once('/')?;
    (!parent.is_empty()).then(|| parent.to_owned())
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(hi), Some(lo)) =
                (bytes.get(i + 1).and_then(|b| hex(*b)), bytes.get(i + 2).and_then(|b| hex(*b)))
        {
            out.push((hi * 16 + lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

/// Unix milliseconds as RFC 3339 in UTC, to the second.
pub fn rfc3339_utc(unix_ms: i64) -> String {
    let seconds = unix_ms.div_euclid(1000);
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(kind: &str, bytes: &[u8]) -> Data {
        Data::new(kind, bytes)
    }

    #[test]
    fn times_are_utc() {
        assert_eq!(rfc3339_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339_utc(1_797_597_414_000), "2026-12-18T12:36:54Z");
        assert_eq!(rfc3339_utc(951_782_400_000), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn a_browser_says_where_a_copy_came_from() {
        let copy = [
            data(pb::STRING, b"words"),
            data(pb::CHROMIUM_SOURCE_URL, b"https://pubs.acs.org/doi/10.1021/x"),
        ];
        let made = from_pasteboard(&copy, None, 0).unwrap();
        assert_eq!(made.kind, pb::CORPORIS_SOURCE);
        let json: serde_json::Value = serde_json::from_slice(&made.bytes).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "client": "hepatis", "captured_at": "1970-01-01T00:00:00Z",
                "url": "https://pubs.acs.org/doi/10.1021/x", "observed_by": { "url": "pasteboard" } })
        );
        let safari =
            from_pasteboard(&[data(pb::STRING, b"w")], Some("https://example.org/a"), 0).unwrap();
        assert!(String::from_utf8(safari.bytes).unwrap().contains("https://example.org/a"));
    }

    #[test]
    fn a_source_already_there_is_kept_and_nothing_is_guessed() {
        let from_oculi = [
            data(pb::PNG, b"x"),
            data(pb::CORPORIS_SOURCE, b"{}"),
            data(pb::CHROMIUM_SOURCE_URL, b"https://a.org"),
        ];
        assert_eq!(from_pasteboard(&from_oculi, None, 0), None);
        assert_eq!(from_pasteboard(&[data(pb::STRING, b"w")], None, 0), None);
        let odd = [data(pb::CHROMIUM_SOURCE_URL, b"chrome://settings")];
        assert_eq!(from_pasteboard(&odd, Some("javascript:alert(1)"), 0), None);
    }

    #[test]
    fn each_kind_of_app_says_what_it_knows() {
        let chrome = br#"{"client":"oculi","captured_at":"x","application":"Google Chrome",
            "window_title":"Zwitterionic Polymers | Chem. Rev.","url":"https://pubs.acs.org/doi/10.1021/x"}"#;
        let browser = view(Some(chrome), Some("dev.corporis.oculi"), Some("Oculi".into()));
        assert_eq!((browser.place.as_deref(), browser.kind), (Some("pubs.acs.org"), Kind::Browser));
        let labels: Vec<_> = browser.rows.iter().map(|r| r.label).collect();
        assert_eq!(labels, ["Kind:", "Title:", "Address:"]);
        assert_eq!(browser.rows[2].link.as_deref(), Some("https://pubs.acs.org/doi/10.1021/x"));

        let skim = br#"{"client":"oculi","captured_at":"x","application":"Skim",
            "document":"file:///Users/a/Papers/My%20Paper.pdf","page":3}"#;
        let reader = view(Some(skim), None, None);
        assert_eq!((reader.place.as_deref(), reader.kind), (Some("My Paper.pdf"), Kind::Reader));
        let rows: Vec<_> = reader.rows.iter().map(|r| (r.label, r.value.as_str())).collect();
        assert_eq!(
            rows,
            [
                ("Kind:", "PDF reader"),
                ("File:", "My Paper.pdf"),
                ("Page:", "4"),
                ("Folder:", "/Users/a/Papers")
            ]
        );

        // A copy in a terminal, with nothing on the pasteboard but the text.
        let terminal = view(None, Some("com.apple.Terminal"), Some("Terminal".into()));
        assert_eq!((terminal.place.as_deref(), terminal.kind), (Some("Terminal"), Kind::Terminal));
        assert_eq!(terminal.rows.len(), 1);

        let other = view(None, Some("com.example.notes"), Some("Notes".into()));
        assert_eq!(other.place.as_deref(), Some("Notes"));
        assert_eq!(other.rows.iter().map(|r| r.label).collect::<Vec<_>>(), ["App:"]);
    }

    #[test]
    fn the_preview_names_the_place() {
        let page = br#"{"client":"oculi","captured_at":"2026-12-18T12:00:00+01:00","url":"https://www.nature.com/articles/x"}"#;
        assert_eq!(
            shown(page),
            Some(Shown {
                place: "nature.com".into(),
                page: None,
                link: "https://www.nature.com/articles/x".into()
            })
        );
        let file = br#"{"client":"oculi","captured_at":"x","document":"file:///Users/a/My%20Paper.pdf","page":3}"#;
        assert_eq!(
            shown(file),
            Some(Shown {
                place: "My Paper.pdf".into(),
                page: Some(4),
                link: "file:///Users/a/My%20Paper.pdf".into()
            })
        );
        assert_eq!(shown(br#"{"client":"x","captured_at":"x","url":"javascript:alert(1)"}"#), None);
        assert_eq!(shown(br#"{"client":"x","captured_at":"x","document":"file:///Applications/Calculator.app"}"#), None);
        assert_eq!(shown(b"not json"), None);
    }
}
