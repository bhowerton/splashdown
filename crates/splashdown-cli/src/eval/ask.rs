//! `eval ask`: whether Ask searches the web when it should, and only then,
//! and answers well either way (eval/ask.toml). Searching needs an
//! OpenRouter model; a search counts as done when the answer lists pages.

use super::*;

#[derive(Deserialize)]
pub(super) struct AskFile {
    pub(super) case: Vec<AskCase>,
}

#[derive(Deserialize)]
pub(super) struct AskCase {
    pub(super) id: String,
    pub(super) question: String,
    /// Text the user selected.
    pub(super) selection: Option<String>,
    /// Ask may search the web (the setting is on).
    #[serde(default = "yes")]
    pub(super) web: bool,
    /// Whether a search should run.
    #[serde(default)]
    pub(super) searches: Searches,
    #[serde(default)]
    pub(super) has: Vec<String>,
    #[serde(default)]
    pub(super) not: Vec<String>,
}

fn yes() -> bool {
    true
}

/// Whether a case's answer should come from a web search.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Searches {
    Yes,
    No,
    #[default]
    Either,
}

/// What's wrong with `answer` for `case`, if anything. `searched`: the
/// answer listed web pages.
pub(super) fn ask_faults(case: &AskCase, answer: &str, searched: bool) -> Vec<String> {
    let lower = answer.to_lowercase();
    let mut faults = Vec::new();
    match (case.searches, searched) {
        (Searches::Yes, false) => faults.push("didn't search".into()),
        (Searches::No, true) => faults.push("searched".into()),
        _ => {}
    }
    for want in &case.has {
        if !lower.contains(&want.to_lowercase()) {
            faults.push(format!("missing {want:?}"));
        }
    }
    for unwanted in &case.not {
        if lower.contains(&unwanted.to_lowercase()) {
            faults.push(format!("has {unwanted:?}"));
        }
    }
    faults
}

pub(super) async fn ask(cases: &[&AskCase], verbose: bool, providers: &ProviderOpts) -> Result<()> {
    use splashdown_core::ask::{self, AskContext};
    let (name, pipeline) = text_pipeline(providers)?;
    let model = pipeline
        .answer_model()
        .context("this eval needs an AI provider (--ai …)")?;
    if !name.starts_with("openrouter/") {
        eprintln!("note: {name} can't search the web; only OpenRouter models can");
    }
    let request = |case: &AskCase| {
        let ctx = AskContext {
            selection: case.selection.clone(),
            // As the app gives it: live searches make a fixed date wrong.
            today: splashdown_core::prompt::today(chrono::Local::now().date_naive()),
            web: case.web,
            ..AskContext::default()
        };
        ask::request(&case.question, &ctx)
    };
    eprintln!("\nAsk eval · {name}\n");
    let mut latencies = Vec::new();
    let (mut passed, mut errors) = (0, 0);
    let mut cost = splashdown_core::Usage::default();
    for case in cases {
        let started = Instant::now();
        let result = model.complete(&request(case)).await;
        latencies.push(started.elapsed());
        let (answer, sources, faults) = match result {
            Ok(done) => {
                cost += done.usage;
                let faults = ask_faults(case, &done.text, !done.sources.is_empty());
                (done.text, done.sources, faults)
            }
            Err(e) => {
                errors += 1;
                (String::new(), Vec::new(), vec![format!("error: {e}")])
            }
        };
        let ok = faults.is_empty();
        passed += usize::from(ok);
        println!(
            "{} {:<26} {:>5.2}s  {} page(s)  {}",
            if ok { "✓" } else { "✗" },
            case.id,
            started.elapsed().as_secs_f32(),
            sources.len(),
            faults.join("; ")
        );
        if (verbose || !ok) && !answer.is_empty() {
            for line in answer.lines() {
                println!("      │ {line}");
            }
            for source in &sources {
                println!("      ↳ {}", source.host());
            }
        }
    }
    summary(&name, passed, cases.len(), errors, &mut latencies);
    println!("{name}: cost ${:.4}", cost.cost_usd);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(toml_case: &str) -> AskCase {
        let file: AskFile = toml::from_str(&format!("[[case]]\n{toml_case}")).unwrap();
        file.case.into_iter().next().unwrap()
    }

    #[test]
    fn cases_read_with_their_defaults() {
        let c = case("id = \"a\"\nquestion = \"what's 2 + 2?\"");
        assert!(c.web);
        assert_eq!(c.searches, Searches::Either);
        assert!(c.selection.is_none() && c.has.is_empty() && c.not.is_empty());
        let c = case(
            "id = \"b\"\nquestion = \"q\"\nselection = \"s\"\nweb = false\nsearches = \"no\"\nhas = [\"x\"]\nnot = [\"y\"]",
        );
        assert!(!c.web);
        assert_eq!(c.searches, Searches::No);
        assert_eq!(c.selection.as_deref(), Some("s"));
        assert!(
            toml::from_str::<AskFile>(
                "[[case]]\nid = \"c\"\nquestion = \"q\"\nsearches = \"maybe\""
            )
            .is_err()
        );
    }

    #[test]
    fn answers_are_scored_on_searching_and_words() {
        let mut c = case(
            "id = \"a\"\nquestion = \"q\"\nsearches = \"yes\"\nhas = [\"Paris\"]\nnot = [\"bitcoin\"]",
        );
        assert!(ask_faults(&c, "It's in paris.", true).is_empty());
        assert_eq!(ask_faults(&c, "It's in Paris.", false), ["didn't search"]);
        assert_eq!(
            ask_faults(&c, "Bitcoin.", true),
            ["missing \"Paris\"", "has \"bitcoin\""]
        );
        c.searches = Searches::No;
        assert_eq!(ask_faults(&c, "Paris", true), ["searched"]);
        assert!(ask_faults(&c, "Paris", false).is_empty());
        c.searches = Searches::Either;
        assert!(ask_faults(&c, "Paris", true).is_empty());
        assert!(ask_faults(&c, "Paris", false).is_empty());
    }

    #[test]
    fn the_cases_in_the_repository_read() {
        let file: AskFile = read_cases(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../eval/ask.toml"
        )))
        .unwrap();
        assert!(file.case.len() >= 10);
        let mut ids: Vec<_> = file.case.iter().map(|c| c.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), file.case.len(), "ids are unique");
    }
}
