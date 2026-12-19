//! A history item: one copy, in every format the pasteboard offered.

use sha2::{Digest, Sha256};

use crate::pasteboard as pb;

pub type Hash = [u8; 32];

pub fn hash(data: &[u8]) -> Hash {
    Sha256::digest(data).into()
}

/// One format of a copy as it comes off the pasteboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Data {
    pub kind: String,
    pub bytes: Vec<u8>,
}

impl Data {
    pub fn new(kind: &str, bytes: impl Into<Vec<u8>>) -> Self {
        Self { kind: kind.to_string(), bytes: bytes.into() }
    }
}

/// One format of a stored item. The bytes stay in the store; the hash is
/// enough to tell whether two copies are the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Content {
    pub kind: String,
    pub hash: Hash,
    pub len: u64,
}

impl From<&Data> for Content {
    fn from(data: &Data) -> Self {
        Self { kind: data.kind.clone(), hash: hash(&data.bytes), len: data.bytes.len() as u64 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: i64,
    /// Bundle id of the app that was in front at the time of the copy.
    pub application: Option<String>,
    /// Unix milliseconds.
    pub first_copied_at: i64,
    pub last_copied_at: i64,
    pub number_of_copies: u32,
    /// The key that selects this item while pinned.
    pub pin: Option<String>,
    pub title: String,
    pub contents: Vec<Content>,
    /// When the user kept it (HEP-KEEP-*), Unix milliseconds.
    pub kept_at: Option<i64>,
}

impl Item {
    pub fn has(&self, kind: &str) -> bool {
        self.contents.iter().any(|c| c.kind == kind)
    }

    pub fn kinds(&self) -> Vec<&str> {
        self.contents.iter().map(|c| c.kind.as_str()).collect()
    }

    pub fn is_pinned(&self) -> bool {
        self.pin.is_some()
    }

    /// The first image format the item holds, if any.
    pub fn image_kind(&self) -> Option<&str> {
        self.contents.iter().map(|c| c.kind.as_str()).find(|k| pb::IMAGES.contains(k))
    }

    pub fn has_image(&self) -> bool {
        self.image_kind().is_some()
    }

    pub fn from_universal_clipboard(&self) -> bool {
        self.has(pb::UNIVERSAL_CLIPBOARD)
    }

    /// Whose icon stands beside the item: the app it was copied in, or
    /// iCloud's for a copy from another device. None: the unknown-app icon.
    pub fn icon_app(&self) -> Option<&str> {
        if self.from_universal_clipboard() {
            return Some("com.apple.finder.Open-iCloudDrive");
        }
        self.application.as_deref()
    }

    /// Whether a copy with `contents` is this item again: everything in it
    /// that is not volatile is already here, byte for byte.
    pub fn supersedes(&self, contents: &[Content]) -> bool {
        contents
            .iter()
            .filter(|c| !pb::VOLATILE.contains(&c.kind.as_str()))
            .all(|c| self.contents.iter().any(|mine| mine.kind == c.kind && mine.hash == c.hash))
    }
}

/// What a fresh copy says about itself, read from its data before it is stored.
pub struct Reading<'a> {
    pub data: &'a [Data],
    /// The plain text of the RTF and HTML formats, which only the platform
    /// can extract.
    pub rtf_text: Option<&'a str>,
    pub html_text: Option<&'a str>,
}

impl<'a> Reading<'a> {
    pub fn plain(data: &'a [Data]) -> Self {
        Self { data, rtf_text: None, html_text: None }
    }

    fn first(&self, kinds: &[&str]) -> Option<&'a [u8]> {
        self.data.iter().find(|d| kinds.contains(&d.kind.as_str())).map(|d| d.bytes.as_slice())
    }

    fn has(&self, kinds: &[&str]) -> bool {
        self.first(kinds).is_some()
    }

    pub fn text(&self) -> Option<&'a str> {
        self.first(&[pb::STRING]).and_then(|b| std::str::from_utf8(b).ok())
    }

    pub fn has_image(&self) -> bool {
        self.has(&pb::IMAGES)
    }

    fn universal_clipboard(&self) -> bool {
        self.has(&[pb::UNIVERSAL_CLIPBOARD])
    }

    /// A copy from another device that carries its own content lists a file
    /// URL too; that URL is a temporary file, not what was copied.
    fn universal_clipboard_text(&self) -> bool {
        self.universal_clipboard()
            && self.has(&[pb::HTML, pb::TIFF, pb::PNG, pb::JPEG, pb::RTF, pb::STRING, pb::HEIC])
    }

    pub fn file_urls(&self) -> Vec<&'a str> {
        if self.universal_clipboard_text() {
            return Vec::new();
        }
        self.data
            .iter()
            .filter(|d| d.kind == pb::FILE_URL)
            .filter_map(|d| std::str::from_utf8(&d.bytes).ok())
            .filter(|url| !url.is_empty())
            .collect()
    }

    /// An image copied on another device arrives as a file URL to a JPEG.
    pub fn universal_clipboard_image_url(&self) -> Option<&'a str> {
        let first = *self.file_urls().first()?;
        (self.universal_clipboard() && first.ends_with(".jpeg")).then_some(first)
    }

    /// The copy of the change count this one says it is an edit of.
    pub fn modified(&self) -> Option<i64> {
        std::str::from_utf8(self.first(&[pb::MODIFIED])?).ok()?.trim().parse().ok()
    }

    pub fn from_hepatis(&self) -> bool {
        self.has(&[pb::FROM_HEPATIS])
    }

    /// The text shown for the item: its files, else its plain text, else the
    /// text of its rich formats.
    pub fn previewable_text(&self) -> String {
        let urls = self.file_urls();
        if !urls.is_empty() {
            return urls.iter().map(|u| percent_decode(u)).collect::<Vec<_>>().join("\n");
        }
        [self.text(), self.rtf_text, self.html_text]
            .into_iter()
            .flatten()
            .find(|t| !t.is_empty())
            .unwrap_or_default()
            .to_string()
    }

    /// The row title. An image has none until its text has been recognised.
    pub fn title(&self, show_special_symbols: bool) -> String {
        if self.has_image() || self.universal_clipboard_image_url().is_some() {
            return String::new();
        }
        title_of(&self.previewable_text(), show_special_symbols)
    }
}

/// A title from text: the first thousand characters, with leading and
/// trailing spaces, line breaks and tabs either shown as symbols or trimmed.
pub fn title_of(text: &str, show_special_symbols: bool) -> String {
    // U+FFFC, the object replacement character, hangs text layout on macOS 26.
    let title: String = text.chars().take(1_000).filter(|c| *c != '\u{FFFC}').collect();
    if !show_special_symbols {
        return title.trim().to_string();
    }
    let lead = title.len() - title.trim_start_matches(' ').len();
    let trail = title.len() - title.trim_end_matches(' ').len();
    let mut out = String::with_capacity(title.len());
    if lead == title.len() {
        out.push_str(&"·".repeat(lead));
    } else {
        out.push_str(&"·".repeat(lead));
        out.push_str(&title[lead..title.len() - trail]);
        out.push_str(&"·".repeat(trail));
    }
    out.replace('\n', "⏎").replace('\t', "⇥")
}

/// `%41` → `A`. Bytes that do not decode to UTF-8 leave the text as it was.
pub(crate) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push((hi * 16 + lo) as u8);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
}

/// The text beside the menu bar icon: the latest copy on one line, twenty
/// characters at most.
pub fn menu_bar_text(text: &str) -> String {
    let head: String = text.chars().take(100).collect();
    head.trim().chars().filter(|c| !is_newline(*c)).take(20).collect()
}

fn is_newline(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// The colour a title names, for the swatch: `#RGB` or `#RRGGBB`, the `#`
/// optional.
pub fn hex_color(title: &str) -> Option<(u8, u8, u8)> {
    let hex = title.strip_prefix('#').unwrap_or(title);
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = |s: &str| u8::from_str_radix(s, 16).ok();
    match hex.len() {
        3 => {
            let d = |i: usize| n(&hex[i..=i]).map(|v| v * 17);
            Some((d(0)?, d(1)?, d(2)?))
        }
        6 => Some((n(&hex[0..2])?, n(&hex[2..4])?, n(&hex[4..6])?)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content(kind: &str, bytes: &[u8]) -> Content {
        Content::from(&Data::new(kind, bytes))
    }

    fn item(contents: Vec<Content>) -> Item {
        Item {
            id: 1,
            application: None,
            first_copied_at: 0,
            last_copied_at: 0,
            number_of_copies: 1,
            pin: None,
            title: String::new(),
            contents,
            kept_at: None,
        }
    }

    #[test]
    fn the_same_text_again_is_the_same_item() {
        let stored = item(vec![content(pb::STRING, b"a"), content(pb::RTF, b"{a}")]);
        assert!(stored.supersedes(&[content(pb::STRING, b"a")]));
        assert!(!stored.supersedes(&[content(pb::STRING, b"b")]));
        assert!(!stored.supersedes(&[content(pb::STRING, b"a"), content(pb::HTML, b"<a>")]));
    }

    #[test]
    fn volatile_types_do_not_make_a_copy_new() {
        let stored = item(vec![content(pb::STRING, b"a")]);
        let again = [content(pb::STRING, b"a"), content(pb::SOURCE, b"com.apple.Safari")];
        assert!(stored.supersedes(&again));
    }

    #[test]
    fn titles_show_edge_spaces_breaks_and_tabs() {
        assert_eq!(title_of("  a b\n\tc ", true), "··a b⏎⇥c·");
        assert_eq!(title_of("  a b\n\tc ", false), "a b\n\tc");
        assert_eq!(title_of("   ", true), "···");
    }

    #[test]
    fn titles_stop_at_a_thousand_characters_and_drop_the_object_character() {
        assert_eq!(title_of(&"é".repeat(1_500), true).chars().count(), 1_000);
        assert_eq!(title_of("a\u{FFFC}b", true), "ab");
    }

    #[test]
    fn files_are_titled_by_their_decoded_urls() {
        let data = [
            Data::new(pb::FILE_URL, "file:///tmp/a%20b.txt"),
            Data::new(pb::FILE_URL, "file:///tmp/%E4%B8%AD.txt"),
            Data::new(pb::STRING, "ignored"),
        ];
        let reading = Reading::plain(&data);
        assert_eq!(reading.title(true), "file:///tmp/a b.txt⏎file:///tmp/中.txt");
    }

    #[test]
    fn rich_text_alone_is_titled_by_its_plain_text() {
        let data = [Data::new(pb::RTF, "{\\rtf1 hi}")];
        let reading = Reading { data: &data, rtf_text: Some("hi"), html_text: None };
        assert_eq!(reading.title(true), "hi");
    }

    #[test]
    fn an_image_has_no_title_yet() {
        let data = [Data::new(pb::PNG, [1u8, 2, 3]), Data::new(pb::STRING, "caption")];
        assert_eq!(Reading::plain(&data).title(true), "");
    }

    #[test]
    fn text_from_another_device_ignores_its_temporary_file() {
        let data = [
            Data::new(pb::UNIVERSAL_CLIPBOARD, ""),
            Data::new(pb::FILE_URL, "file:///tmp/x.txt"),
            Data::new(pb::STRING, "hello"),
        ];
        assert_eq!(Reading::plain(&data).title(true), "hello");
    }

    #[test]
    fn an_image_from_another_device_is_a_jpeg_file() {
        let data =
            [Data::new(pb::UNIVERSAL_CLIPBOARD, ""), Data::new(pb::FILE_URL, "file:///tmp/x.jpeg")];
        let reading = Reading::plain(&data);
        assert_eq!(reading.universal_clipboard_image_url(), Some("file:///tmp/x.jpeg"));
        assert_eq!(reading.title(true), "");
    }

    #[test]
    fn the_modified_type_names_a_change_count() {
        let data = [Data::new(pb::MODIFIED, "42"), Data::new(pb::STRING, "a")];
        assert_eq!(Reading::plain(&data).modified(), Some(42));
        assert_eq!(Reading::plain(&data[1..]).modified(), None);
    }

    #[test]
    fn percent_decoding_leaves_broken_escapes_alone() {
        assert_eq!(percent_decode("a%2"), "a%2");
        assert_eq!(percent_decode("a%zz"), "a%zz");
        assert_eq!(percent_decode("%41%42"), "AB");
        assert_eq!(percent_decode("%ff"), "%ff");
    }

    #[test]
    fn the_menu_bar_shows_twenty_characters_on_one_line() {
        assert_eq!(menu_bar_text("  one\ntwo three four five six "), "onetwo three four fi");
        assert_eq!(menu_bar_text(""), "");
    }

    #[test]
    fn hex_colours() {
        assert_eq!(hex_color("#ff8000"), Some((255, 128, 0)));
        assert_eq!(hex_color("FFF"), Some((255, 255, 255)));
        assert_eq!(hex_color("#12345"), None);
        assert_eq!(hex_color("hello"), None);
        assert_eq!(hex_color(""), None);
    }
}
