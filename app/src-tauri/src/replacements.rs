//! Smarter snippets: fill-ins like `{date}` in snippet text, and
//! find-and-replace rules applied to the final text.

use chrono::{DateTime, Local};
use regex::Regex;
use splashdown_config::Replacement;
use splashdown_core::spoken::Snippet;

/// Replacement rules, compiled once per engine: the pattern, what replaces
/// it, and whether that's a regex template (`$1` is the first group) or
/// plain text.
#[derive(Default, Clone)]
pub struct Replacements(Vec<(Regex, String, bool)>);

impl Replacements {
    /// Compiles the rules. Invalid ones are skipped (Settings refuses to
    /// save them; see `splashdown_config::replacement_problem`).
    pub fn new(rules: &[Replacement]) -> Self {
        Self(
            rules
                .iter()
                .filter_map(|r| match r.compile() {
                    Ok(re) => Some((re, r.replace.clone(), r.regex)),
                    Err(e) => {
                        tracing::warn!("skipping replacement {:?}: {e}", r.find);
                        None
                    }
                })
                .collect(),
        )
    }

    /// Applies every rule in order.
    pub fn apply(&self, text: &str) -> String {
        let mut out = text.to_string();
        for (re, replace, template) in &self.0 {
            out = if *template {
                re.replace_all(&out, replace.as_str()).into_owned()
            } else {
                // A plain rule's text goes in as written: "$5" is a price,
                // not the fifth group.
                re.replace_all(&out, regex::NoExpand(replace)).into_owned()
            };
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Values substituted into snippet fill-in tokens for a dictation.
#[derive(Debug, Clone)]
pub struct SnippetContext<'a> {
    pub now: DateTime<Local>,
    pub clipboard: Option<&'a str>,
    pub app_name: Option<&'a str>,
    pub user_name: Option<&'a str>,
    pub selection: Option<&'a str>,
}

/// Replaces both `{name}` and `{{name}}` forms of a fill-in token.
fn replace_token(text: &str, name: &str, value: &str) -> String {
    let double = format!("{{{{{name}}}}}");
    let single = format!("{{{name}}}");
    text.replace(&double, value).replace(&single, value)
}

fn has_token(text: &str, name: &str) -> bool {
    text.contains(&format!("{{{name}}}")) || text.contains(&format!("{{{{{name}}}}}"))
}

/// Snippets with their fill-ins replaced for a dictation:
/// `{date}`, `{iso-date}`, `{day}`, `{month}`, `{year}`, `{time}`, `{time-24}`,
/// `{datetime}`, `{clipboard}`, `{app}`, `{user}`, and `{selected}` (plus
/// double-brace `{{...}}` aliases).
pub fn fill_in_with(snippets: &[Snippet], ctx: &SnippetContext<'_>) -> Vec<Snippet> {
    snippets
        .iter()
        // With a selection, only explicit templates qualify. Ordinary
        // snippets must not intercept spoken rewrite instructions.
        .filter(|s| ctx.selection.is_none() || has_token(&s.text, "selected"))
        .map(|s| {
            if !s.text.contains('{') {
                return s.clone();
            }
            let now = ctx.now;
            let mut text = s.text.clone();
            for (name, val) in [
                ("date", now.format("%B %-d, %Y").to_string()),
                ("iso-date", now.format("%Y-%m-%d").to_string()),
                ("day", now.format("%A").to_string()),
                ("month", now.format("%B").to_string()),
                ("year", now.format("%Y").to_string()),
                ("time", now.format("%-I:%M %p").to_string()),
                ("time-24", now.format("%H:%M").to_string()),
                ("datetime", now.format("%Y-%m-%d %H:%M").to_string()),
            ] {
                if has_token(&text, name) {
                    text = replace_token(&text, name, &val);
                }
            }
            if has_token(&text, "clipboard") {
                let paste = ctx
                    .clipboard
                    .map(str::to_string)
                    .or_else(splashdown_platform::clipboard_text)
                    .unwrap_or_default();
                text = replace_token(&text, "clipboard", &paste);
            }
            if has_token(&text, "app") {
                text = replace_token(&text, "app", ctx.app_name.unwrap_or_default());
            }
            if has_token(&text, "user") {
                text = replace_token(&text, "user", ctx.user_name.unwrap_or_default());
            }
            if has_token(&text, "selected") {
                text = replace_token(&text, "selected", ctx.selection.unwrap_or_default());
            }
            Snippet {
                trigger: s.trigger.clone(),
                text,
            }
        })
        .collect()
}

/// History and failed recordings keep the timestamp and app, but never
/// persist clipboard contents or the original selection.
pub fn replay(
    snippets: &[Snippet],
    at: u64,
    app_name: Option<&str>,
    user_name: Option<&str>,
) -> Vec<Snippet> {
    use chrono::TimeZone;
    let now = i64::try_from(at)
        .ok()
        .and_then(|ms| Local.timestamp_millis_opt(ms).single())
        .unwrap_or_else(Local::now);
    fill_in_with(
        snippets,
        &SnippetContext {
            now,
            clipboard: None,
            app_name,
            user_name,
            selection: None,
        },
    )
}

#[cfg(test)]
pub fn fill_in(
    snippets: &[Snippet],
    now: DateTime<Local>,
    clipboard: Option<&str>,
) -> Vec<Snippet> {
    fill_in_with(
        snippets,
        &SnippetContext {
            now,
            clipboard,
            app_name: None,
            user_name: None,
            selection: None,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn rule(find: &str, replace: &str, regex: bool) -> Replacement {
        Replacement {
            find: find.into(),
            replace: replace.into(),
            regex,
        }
    }

    #[test]
    fn plain_rules_match_whole_words_ignoring_case() {
        let r = Replacements::new(&[
            rule("teh", "the", false),
            rule("e.g.", "for example", false),
        ]);
        assert_eq!(r.apply("Teh cat ate teh fish"), "the cat ate the fish");
        assert_eq!(r.apply("tehran"), "tehran", "only whole words");
        assert_eq!(r.apply("fruit, e.g. apples"), "fruit, for example apples");
    }

    #[test]
    fn a_plain_rule_keeps_its_dollar_signs() {
        let r = Replacements::new(&[
            rule("five bucks", "$5", false),
            rule("my rate", "$150/hour", false),
            rule("home folder", "$HOME", false),
        ]);
        assert_eq!(r.apply("it costs five bucks"), "it costs $5");
        assert_eq!(r.apply("my rate"), "$150/hour");
        assert_eq!(r.apply("the home folder"), "the $HOME");
    }

    #[test]
    fn regex_rules_are_used_as_written() {
        let r = Replacements::new(&[rule(r"(\d+) percent", "$1%", true)]);
        assert_eq!(r.apply("up 15 percent"), "up 15%");
        assert!(
            splashdown_config::replacement_problem(&[rule("(", "x", true)])
                .unwrap()
                .contains("Replacement 1")
        );
        assert!(
            splashdown_config::replacement_problem(&[rule("(", "x", false)]).is_none(),
            "plain text is escaped"
        );
        // An invalid rule is skipped, not fatal.
        assert!(Replacements::new(&[rule("(", "x", true)]).is_empty());
    }

    #[test]
    fn replay_keeps_time_app_and_user() {
        let now = Local.with_ymd_and_hms(2026, 10, 30, 15, 4, 0).unwrap();
        let template = Snippet {
            trigger: "meta".into(),
            text: "{app} {{user}} {datetime}".into(),
        };
        let result = replay(
            &[template],
            now.timestamp_millis() as u64,
            Some("Mail"),
            Some("Ben"),
        );
        assert_eq!(result[0].text, "Mail Ben 2026-10-30 15:04");
    }

    #[test]
    fn snippets_get_their_fill_ins() {
        let now = Local.with_ymd_and_hms(2026, 10, 30, 15, 4, 0).unwrap();
        let snippets = [
            Snippet {
                trigger: "sign off".into(),
                text: "Thanks — {day}, {date} ({iso-date}) at {time}. {clipboard}".into(),
            },
            Snippet {
                trigger: "meta".into(),
                text: "{{user}} in {{app}} ({{datetime}} / {time-24} / {month} {year}): {selected}"
                    .into(),
            },
        ];
        let filled = fill_in(&snippets[..1], now, Some("Link"));
        assert_eq!(
            filled[0].text,
            "Thanks — Friday, October 30, 2026 (2026-10-30) at 3:04 PM. Link"
        );
        let rich = fill_in_with(
            &snippets,
            &SnippetContext {
                now,
                clipboard: Some("Link"),
                app_name: Some("Slack"),
                user_name: Some("Ben"),
                selection: Some("Q4"),
            },
        );
        assert_eq!(rich.len(), 1);
        assert_eq!(
            rich[0].text,
            "Ben in Slack (2026-10-30 15:04 / 15:04 / October 2026): Q4"
        );
    }
}
