//! Whether a change of the pasteboard is recorded, and which of its formats.
//!
//! The platform hands over what the pasteboard lists, without the data; the
//! answer says what to read. Nothing is read from a copy that is skipped.

use regex::Regex;

use crate::pasteboard as pb;
use crate::settings::Settings;

/// The pasteboard as it stands after a change.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    /// Bundle id of the app in front.
    pub source_app: Option<String>,
    /// Every type the pasteboard itself lists. This can be more than its
    /// items list between them.
    pub types: Vec<String>,
    pub items: Vec<SnapshotItem>,
}

#[derive(Clone, Debug, Default)]
pub struct SnapshotItem {
    pub types: Vec<String>,
    /// The item's plain text, when it has any.
    pub string: Option<String>,
    /// Its RTF or HTML has text in it.
    pub has_rich_text: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Skip(Skip),
    /// Read these formats, each as (item index, type), and store them as one
    /// history item.
    Read(Vec<(usize, String)>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    Paused,
    IgnoredType,
    IgnoredApp,
    Nothing,
}

/// Decides one change. Clears "ignore the next copy" once it has been used.
pub fn decide(snapshot: &Snapshot, settings: &mut Settings) -> Decision {
    if settings.ignore_events {
        if settings.ignore_only_next_event {
            settings.ignore_events = false;
            settings.ignore_only_next_event = false;
        }
        return Decision::Skip(Skip::Paused);
    }

    if ignores_types(&snapshot.types, settings) {
        return Decision::Skip(Skip::IgnoredType);
    }

    if let Some(app) = &snapshot.source_app
        && ignores_app(app, settings)
    {
        return Decision::Skip(Skip::IgnoredApp);
    }

    // Some apps (BBEdit, Edge) put two items on the pasteboard for one copy;
    // they are recorded as one.
    let mut read = Vec::new();
    for (index, item) in snapshot.items.iter().enumerate() {
        let has = |kind: &str| item.types.iter().any(|t| t == kind);
        if has(pb::STRING) && is_blank(item.string.as_deref()) && !item.has_rich_text {
            continue;
        }
        if matches_ignored_regexp(item.string.as_deref(), &settings.ignore_regexp) {
            continue;
        }
        // Word puts link formats, and a PDF of them, on the pasteboard for
        // bookmarks and cross-references.
        let word_link = has(pb::MICROSOFT_LINK_SOURCE) && has(pb::MICROSOFT_OBJECT_LINK);
        for kind in &item.types {
            let switched_off =
                pb::SWITCHABLE.contains(&kind.as_str()) && !settings.is_enabled(kind);
            let word = word_link
                && [pb::MICROSOFT_LINK_SOURCE, pb::MICROSOFT_OBJECT_LINK, pb::PDF]
                    .contains(&kind.as_str());
            if !switched_off
                && !word
                && pb::is_persistable(kind)
                && !read.contains(&(index, kind.clone()))
            {
                read.push((index, kind.clone()));
            }
        }
    }

    if read.is_empty() { Decision::Skip(Skip::Nothing) } else { Decision::Read(read) }
}

/// A copy is skipped when none of its types is one the user keeps, or any is
/// one that is ignored.
fn ignores_types(types: &[String], settings: &Settings) -> bool {
    let kept = types.iter().any(|t| settings.is_enabled(t));
    let ignored = types.iter().any(|t| {
        pb::ALWAYS_IGNORED.contains(&t.as_str()) || settings.ignored_types.iter().any(|i| i == t)
    });
    !kept || ignored
}

fn ignores_app(bundle_id: &str, settings: &Settings) -> bool {
    let listed = settings.ignored_apps.iter().any(|a| a == bundle_id);
    if settings.ignore_all_apps_except_listed { !listed } else { listed }
}

fn is_blank(string: Option<&str>) -> bool {
    string.is_none_or(|s| s.trim().is_empty())
}

/// Patterns are tried in order; one that does not compile ends the check.
fn matches_ignored_regexp(string: Option<&str>, patterns: &[String]) -> bool {
    let Some(string) = string else { return false };
    for pattern in patterns {
        match Regex::new(pattern) {
            Ok(regex) if regex.is_match(string) => return true,
            Ok(_) => {}
            Err(_) => return false,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(string: &str) -> Snapshot {
        Snapshot {
            source_app: Some("com.apple.TextEdit".into()),
            types: vec![pb::STRING.into()],
            items: vec![SnapshotItem {
                types: vec![pb::STRING.into()],
                string: Some(string.into()),
                has_rich_text: false,
            }],
        }
    }

    fn with_type(mut snapshot: Snapshot, kind: &str) -> Snapshot {
        snapshot.types.push(kind.into());
        snapshot.items[0].types.push(kind.into());
        snapshot
    }

    fn read(kinds: &[&str]) -> Decision {
        Decision::Read(kinds.iter().map(|k| (0, k.to_string())).collect())
    }

    #[test]
    fn plain_text_is_read() {
        assert_eq!(decide(&text("a"), &mut Settings::default()), read(&[pb::STRING]));
    }

    #[test]
    fn a_concealed_copy_is_skipped_even_with_an_empty_ignore_list() {
        let mut settings = Settings { ignored_types: Vec::new(), ..Settings::default() };
        for kind in pb::ALWAYS_IGNORED {
            let snapshot = with_type(text("secret"), kind);
            assert_eq!(
                decide(&snapshot, &mut settings),
                Decision::Skip(Skip::IgnoredType),
                "{kind}"
            );
        }
    }

    #[test]
    fn a_default_ignored_type_skips_until_the_user_removes_it() {
        let snapshot = with_type(text("secret"), "com.agilebits.onepassword");
        assert_eq!(decide(&snapshot, &mut Settings::default()), Decision::Skip(Skip::IgnoredType));
        let mut settings = Settings { ignored_types: Vec::new(), ..Settings::default() };
        assert_eq!(
            decide(&snapshot, &mut settings),
            read(&[pb::STRING, "com.agilebits.onepassword"])
        );
    }

    #[test]
    fn a_type_only_the_pasteboard_lists_still_skips() {
        let mut snapshot = text("secret");
        snapshot.types.push(pb::CONCEALED.into());
        assert_eq!(decide(&snapshot, &mut Settings::default()), Decision::Skip(Skip::IgnoredType));
    }

    #[test]
    fn a_copy_with_no_type_the_user_keeps_is_skipped() {
        let mut settings = Settings::default();
        settings.enabled_types.retain(|k| !pb::TEXT.contains(&k.as_str()));
        assert_eq!(decide(&text("a"), &mut settings), Decision::Skip(Skip::IgnoredType));
    }

    #[test]
    fn a_type_switched_off_is_left_out_of_a_copy_that_is_kept() {
        let mut settings = Settings::default();
        settings.enabled_types.retain(|k| k != pb::RTF);
        let snapshot = with_type(text("a"), pb::RTF);
        assert_eq!(decide(&snapshot, &mut settings), read(&[pb::STRING]));
    }

    #[test]
    fn unknown_types_ride_along_but_web_archives_do_not() {
        let snapshot =
            with_type(with_type(text("a"), "com.example.custom"), "com.apple.webarchive");
        assert_eq!(
            decide(&snapshot, &mut Settings::default()),
            read(&[pb::STRING, "com.example.custom"])
        );
    }

    #[test]
    fn pause_skips_every_copy() {
        let mut settings = Settings { ignore_events: true, ..Settings::default() };
        assert_eq!(decide(&text("a"), &mut settings), Decision::Skip(Skip::Paused));
        assert_eq!(decide(&text("b"), &mut settings), Decision::Skip(Skip::Paused));
        assert!(settings.ignore_events);
    }

    #[test]
    fn ignore_next_skips_one_copy_and_resumes() {
        let mut settings =
            Settings { ignore_events: true, ignore_only_next_event: true, ..Settings::default() };
        assert_eq!(decide(&text("a"), &mut settings), Decision::Skip(Skip::Paused));
        assert!(!settings.ignore_events && !settings.ignore_only_next_event);
        assert_eq!(decide(&text("b"), &mut settings), read(&[pb::STRING]));
    }

    #[test]
    fn a_listed_app_is_ignored() {
        let mut settings =
            Settings { ignored_apps: vec!["com.apple.TextEdit".into()], ..Settings::default() };
        assert_eq!(decide(&text("a"), &mut settings), Decision::Skip(Skip::IgnoredApp));
    }

    #[test]
    fn the_list_can_be_the_only_apps_recorded() {
        let mut settings = Settings {
            ignored_apps: vec!["com.apple.Safari".into()],
            ignore_all_apps_except_listed: true,
            ..Settings::default()
        };
        assert_eq!(decide(&text("a"), &mut settings), Decision::Skip(Skip::IgnoredApp));
        settings.ignored_apps = vec!["com.apple.TextEdit".into()];
        assert_eq!(decide(&text("a"), &mut settings), read(&[pb::STRING]));
    }

    #[test]
    fn blank_text_is_nothing_unless_its_rich_text_says_more() {
        assert_eq!(decide(&text(" \n "), &mut Settings::default()), Decision::Skip(Skip::Nothing));
        let mut rich = with_type(text(" "), pb::RTF);
        rich.items[0].has_rich_text = true;
        assert_eq!(decide(&rich, &mut Settings::default()), read(&[pb::STRING, pb::RTF]));
    }

    #[test]
    fn text_matching_an_ignored_pattern_is_skipped() {
        let mut settings =
            Settings { ignore_regexp: vec![r"^\d{6}$".into()], ..Settings::default() };
        assert_eq!(decide(&text("123456"), &mut settings), Decision::Skip(Skip::Nothing));
        assert_eq!(decide(&text("1234567"), &mut settings), read(&[pb::STRING]));
    }

    #[test]
    fn a_pattern_that_does_not_compile_ends_the_check() {
        let mut settings =
            Settings { ignore_regexp: vec!["(".into(), "a".into()], ..Settings::default() };
        assert_eq!(decide(&text("a"), &mut settings), read(&[pb::STRING]));
    }

    #[test]
    fn two_pasteboard_items_become_one_copy() {
        let mut snapshot = text("a");
        snapshot.types.push(pb::HTML.into());
        snapshot.items.push(SnapshotItem {
            types: vec![pb::HTML.into()],
            string: None,
            has_rich_text: true,
        });
        assert_eq!(
            decide(&snapshot, &mut Settings::default()),
            Decision::Read(vec![(0, pb::STRING.into()), (1, pb::HTML.into())])
        );
    }

    #[test]
    fn word_bookmark_links_are_left_out() {
        let mut snapshot = text("see page 3");
        for kind in [pb::MICROSOFT_LINK_SOURCE, pb::MICROSOFT_OBJECT_LINK, pb::PDF] {
            snapshot = with_type(snapshot, kind);
        }
        assert_eq!(decide(&snapshot, &mut Settings::default()), read(&[pb::STRING]));
    }
}
