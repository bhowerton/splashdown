//! The project a coding agent or IDE works in, found from the focused window
//! (a terminal's working folder, an editor's open file), and its files,
//! manifest dependencies, active git branch, and code symbols — for `@file`
//! mentions (`splashdown_core::files`) and speech-to-text / cleanup vocabulary
//! hints.

use splashdown_core::sync::Locked;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

pub struct Project {
    /// Paths relative to the project root, with `/` separators.
    pub files: Vec<String>,
    /// File names of the most recently changed files, newest first: the
    /// ones most likely to be mentioned, given to speech-to-text and the
    /// AI as vocabulary.
    pub recent_names: Vec<String>,
    /// Ranked code symbols (`camelCase`, `snake_case`, `PascalCase`,
    /// `UPPER_SNAKE_CASE`, declared types/functions, manifest package names,
    /// and branch tokens) — weighted toward the open file first, then recent
    /// project files.
    pub identifiers: Vec<String>,
}

/// Repository-wide data cached per project root; the currently open file's
/// symbols are always extracted fresh for `document` so switching editor tabs
/// updates vocabulary immediately.
struct CachedRepo {
    at: Instant,
    files: Vec<String>,
    recent_names: Vec<String>,
    repo_identifiers: Vec<String>,
    manifest_terms: Vec<String>,
}

/// A repository listing is reused for this long.
const FRESH: Duration = Duration::from_secs(60);
/// Stop listing after this many files (a huge folder isn't a project).
const MAX_FILES: usize = 20_000;
const MAX_DEPTH: usize = 12;
const RECENT_NAMES: usize = 40;
/// Folders never listed: dependencies, build output, caches.
const SKIP_DIRS: &[&str] = &[
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    "vendor",
    "Pods",
    "DerivedData",
    "__pycache__",
    "venv",
    "coverage",
];

/// The project around `document`, listed (or from the cache). `None` when
/// there's no sensible project folder, e.g. the home folder, or, on a Mac
/// without `allow_protected`, when it's in a folder macOS asks about:
/// listing it (or reading the open file) would show a prompt in the middle
/// of a dictation.
pub fn for_document(document: &Path, allow_protected: bool) -> Option<Arc<Project>> {
    let root = root_for(document)?;
    if cfg!(target_os = "macos")
        && !allow_protected
        && std::env::home_dir().is_some_and(|home| in_protected_place(&root, &home))
    {
        return None;
    }
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Arc<CachedRepo>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Mutex::default);
    let repo = {
        let guard = cache.locked();
        guard.get(&root).filter(|r| r.at.elapsed() < FRESH).cloned()
    };
    let repo = match repo {
        Some(r) => r,
        None => {
            let started = Instant::now();
            let listed = Arc::new(list_repo(&root));
            tracing::debug!(
                "listed {} project files in {:?}",
                listed.files.len(),
                started.elapsed()
            );
            cache.locked().insert(root.clone(), listed.clone());
            listed
        }
    };

    let open_file = document.is_file().then_some(document);
    let open_idents = open_file
        .map(|p| extract_file_identifiers(p, OPEN_FILE_IDENTIFIERS))
        .unwrap_or_default();
    let identifiers = merge_identifiers(
        &open_idents,
        &repo.manifest_terms,
        &repo.repo_identifiers,
        IDENTIFIERS,
    );

    Some(Arc::new(Project {
        files: repo.files.clone(),
        recent_names: repo.recent_names.clone(),
        identifiers,
    }))
}

/// Whether `path` is in, or is, a place macOS asks before an app may look
/// inside: Desktop, Documents and Downloads in the home folder, iCloud
/// Drive and other apps' iCloud folders (`Library/Mobile Documents`), sync
/// services' folders (`Library/CloudStorage`), and anything under
/// `/Volumes`. The startup disk can also appear as `/Volumes/<name>`, but
/// telling it apart needs the disk, so all of `/Volumes` counts. Compares
/// path parts, and doesn't touch the file system.
pub fn in_protected_place(path: &Path, home: &Path) -> bool {
    const IN_HOME: &[&[&str]] = &[
        &["Desktop"],
        &["Documents"],
        &["Downloads"],
        &["Library", "Mobile Documents"],
        &["Library", "CloudStorage"],
    ];
    if path.starts_with("/Volumes") && path != Path::new("/Volumes") {
        return true;
    }
    let Ok(inside) = path.strip_prefix(home) else {
        return false;
    };
    IN_HOME
        .iter()
        .any(|place| inside.starts_with(place.iter().collect::<PathBuf>()))
}

/// The enclosing git repository, else the folder itself — but never the
/// home folder or anything above it.
fn root_for(document: &Path) -> Option<PathBuf> {
    let start = if document.is_dir() {
        document
    } else {
        document.parent()?
    };
    let home = std::env::home_dir();
    let too_broad =
        |p: &Path| home.as_deref().is_some_and(|h| h.starts_with(p)) || p.parent().is_none();
    let mut dir = start;
    loop {
        if too_broad(dir) {
            break;
        }
        if dir.join(".git").exists() {
            return Some(dir.to_path_buf());
        }
        dir = dir.parent()?;
    }
    (!too_broad(start)).then(|| start.to_path_buf())
}

fn list_repo(root: &Path) -> CachedRepo {
    let mut files = Vec::new();
    let mut recent: Vec<(SystemTime, String, PathBuf)> = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    'walk: while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                if depth < MAX_DEPTH && !SKIP_DIRS.contains(&name.as_str()) {
                    stack.push((path, depth + 1));
                }
            } else if kind.is_file() {
                let Ok(rel) = path.strip_prefix(root) else {
                    continue;
                };
                files.push(rel.to_string_lossy().replace('\\', "/"));
                if let Ok(modified) = entry.metadata().and_then(|m| m.modified()) {
                    recent.push((modified, name, path));
                }
                if files.len() >= MAX_FILES {
                    break 'walk;
                }
            }
        }
    }
    recent.sort_by_key(|(modified, _, _)| std::cmp::Reverse(*modified));
    let mut recent_names: Vec<String> = Vec::new();
    for (_, name, _) in &recent {
        if !recent_names.contains(name) {
            recent_names.push(name.clone());
        }
        if recent_names.len() >= RECENT_NAMES {
            break;
        }
    }
    let sources = recent
        .into_iter()
        .map(|(_, _, path)| path)
        .filter(|p| is_source(p))
        .take(SOURCE_FILES);
    let repo_identifiers = identifiers(sources, IDENTIFIERS);
    let manifest_terms = manifest_and_git_terms(root);
    CachedRepo {
        at: Instant::now(),
        files,
        recent_names,
        repo_identifiers,
        manifest_terms,
    }
}

/// Source files read for code names, the most recently changed first.
const SOURCE_FILES: usize = 8;
/// Larger files are skipped (generated code, data).
const MAX_SOURCE_BYTES: u64 = 256 * 1024;
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const IDENTIFIERS: usize = 50;
const OPEN_FILE_IDENTIFIERS: usize = 25;
const MANIFEST_TERMS: usize = 16;
const SOURCE_EXTENSIONS: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "mjs", "py", "go", "java", "kt", "swift", "rb", "c", "cc",
    "cpp", "h", "hpp", "cs", "php", "scala", "m", "mm", "vue", "svelte", "dart", "lua", "zig",
    "ex", "exs",
];

fn is_source(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| SOURCE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

fn merge_identifiers(
    open: &[String],
    manifest: &[String],
    repo: &[String],
    limit: usize,
) -> Vec<String> {
    let mut out = Vec::with_capacity(limit);
    let mut seen: HashSet<String> = HashSet::new();
    for term in open
        .iter()
        .chain(manifest.iter().take(MANIFEST_TERMS))
        .chain(repo.iter())
    {
        if out.len() >= limit {
            break;
        }
        if seen.insert(term.to_ascii_lowercase()) {
            out.push(term.clone());
        }
    }
    out
}

fn extract_file_identifiers(path: &Path, limit: usize) -> Vec<String> {
    identifiers(std::iter::once(path.to_path_buf()), limit)
}

/// Keywords that immediately introduce a declared symbol name in common
/// programming languages.
const DECL_KEYWORDS: &[&str] = &[
    "fn",
    "struct",
    "enum",
    "trait",
    "type",
    "const",
    "static",
    "mod",
    "class",
    "interface",
    "function",
    "def",
    "func",
    "protocol",
    "actor",
    "record",
    "namespace",
];

/// Generic or noise single-word names never promoted from declarations.
const SKIP_DECL_NAMES: &[&str] = &[
    "self", "super", "crate", "pub", "async", "mut", "let", "var", "new", "init", "main", "test",
    "tests", "default", "from", "into", "get", "set", "run", "build", "error", "result", "value",
    "item", "data", "name", "type", "index", "props", "state",
];

/// Extracts code symbols from `text` into `counts`, weighting declared symbols
/// (types, functions, constants) 3x higher than incidental references.
fn count_identifiers(text: &str, counts: &mut HashMap<String, usize>) {
    let mut prev_was_decl = false;
    for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
        if word.is_empty() {
            continue;
        }
        if DECL_KEYWORDS.contains(&word) {
            prev_was_decl = true;
            continue;
        }
        if prev_was_decl {
            prev_was_decl = false;
            if looks_like_declared_symbol(word) {
                *counts.entry(word.to_string()).or_default() += 3;
                continue;
            }
        }
        if looks_like_code_name(word) {
            *counts.entry(word.to_string()).or_default() += 1;
        }
    }
}

/// The most frequent code names in `sources`: words with an underscore,
/// mixed case, `UPPER_SNAKE_CASE` constants, or declared symbol names.
fn identifiers(sources: impl Iterator<Item = PathBuf>, limit: usize) -> Vec<String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for path in sources {
        let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= MAX_SOURCE_BYTES);
        let Some(text) = small.then(|| std::fs::read_to_string(&path).ok()).flatten() else {
            continue;
        };
        count_identifiers(&text, &mut counts);
    }
    let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked
        .into_iter()
        .take(limit)
        .map(|(word, _)| word)
        .collect()
}

fn looks_like_declared_symbol(word: &str) -> bool {
    let trimmed = word.trim_matches('_');
    if trimmed.len() < 4 || !trimmed.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return false;
    }
    if SKIP_DECL_NAMES.contains(&trimmed.to_ascii_lowercase().as_str()) {
        return false;
    }
    looks_like_code_name(word)
        || (trimmed.starts_with(|c: char| c.is_ascii_uppercase())
            && trimmed.chars().any(|c| c.is_ascii_lowercase()))
}

fn looks_like_code_name(word: &str) -> bool {
    let trimmed = word.trim_matches('_');
    if trimmed.len() < 4 || !trimmed.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return false;
    }
    let snake = trimmed.contains('_') && trimmed.chars().any(|c| c.is_ascii_lowercase());
    let upper_snake = trimmed.contains('_')
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        && trimmed.bytes().filter(|&b| b.is_ascii_uppercase()).count() >= 3;
    let camel = trimmed
        .chars()
        .skip(1)
        .zip(trimmed.chars())
        .any(|(c, prev)| c.is_ascii_uppercase() && prev.is_ascii_lowercase());
    snake || upper_snake || camel
}

/// Package, dependency, script, and active git branch names from `root`.
fn manifest_and_git_terms(root: &Path) -> Vec<String> {
    let mut terms = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push = |raw: &str| {
        let term = raw.trim().trim_matches('"').trim_matches('\'');
        if term.len() < 3 || term.len() > 48 {
            return;
        }
        if !term
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'@' | b'/' | b'.'))
        {
            return;
        }
        if seen.insert(term.to_ascii_lowercase()) {
            terms.push(term.to_string());
        }
    };

    // Active git branch name (zero subprocess overhead: plain .git/HEAD read).
    if let Some(head) = read_small(&root.join(".git/HEAD"))
        && let Some(branch) = head.trim().strip_prefix("ref: refs/heads/")
    {
        for part in branch.split('/') {
            if !matches!(
                part.to_ascii_lowercase().as_str(),
                "main" | "master" | "dev" | "develop" | "feat" | "fix" | "chore" | "wip"
            ) {
                push(part);
            }
        }
    }

    // Cargo.toml: [package] name and dependency keys.
    if let Some(cargo) = read_small(&root.join("Cargo.toml")) {
        let mut section = String::new();
        for line in cargo.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('#') || trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                section = trimmed[1..trimmed.len() - 1].trim().to_string();
                continue;
            }
            let Some((key, val)) = trimmed.split_once('=') else {
                continue;
            };
            let key = key.trim();
            if section == "package" && key == "name" {
                push(val);
            } else if section.ends_with("dependencies") {
                push(key);
            }
        }
    }

    // package.json: name, dependencies, devDependencies.
    if let Some(pkg) = read_small(&root.join("package.json"))
        && let Ok(json) = serde_json::from_str::<serde_json::Value>(&pkg)
    {
        if let Some(name) = json.get("name").and_then(|v| v.as_str()) {
            push(name);
        }
        for field in ["dependencies", "devDependencies"] {
            if let Some(obj) = json.get(field).and_then(|v| v.as_object()) {
                for key in obj.keys() {
                    push(key);
                }
            }
        }
    }

    // pyproject.toml: [project] name.
    if let Some(py) = read_small(&root.join("pyproject.toml")) {
        let mut in_project = false;
        for line in py.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                in_project = trimmed == "[project]" || trimmed == "[tool.poetry]";
                continue;
            }
            if in_project
                && let Some((key, val)) = trimmed.split_once('=')
                && key.trim() == "name"
            {
                push(val);
            }
        }
    }

    // go.mod: module path last segment.
    if let Some(gomod) = read_small(&root.join("go.mod"))
        && let Some(line) = gomod
            .lines()
            .find(|l| l.trim_start().starts_with("module "))
        && let Some(module) = line.trim().strip_prefix("module ")
        && let Some(tail) = module.trim().rsplit('/').next()
    {
        push(tail);
    }

    terms.truncate(MANIFEST_TERMS);
    terms
}

fn read_small(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_MANIFEST_BYTES {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_a_project_and_finds_its_root() {
        let root = std::env::temp_dir().join(format!("splashdown-project-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in [".git", "src/ui", "node_modules/x", ".hidden"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        for file in [
            "src/main.rs",
            "src/ui/app.tsx",
            "README.md",
            "node_modules/x/i.js",
            ".hidden/s",
        ] {
            std::fs::write(root.join(file), "").unwrap();
        }
        // From a file deep inside, the root is the repository.
        assert_eq!(root_for(&root.join("src/ui/app.tsx")), Some(root.clone()));
        let mut files = list_repo(&root).files;
        files.sort();
        assert_eq!(files, ["README.md", "src/main.rs", "src/ui/app.tsx"]);
        let _ = std::fs::remove_dir_all(&root);
        // The home folder is never a project.
        if let Some(home) = std::env::home_dir() {
            assert_eq!(root_for(&home), None);
        }
    }

    #[test]
    fn protected_places_are_found_by_path_parts() {
        let home = Path::new("/Users/someone");
        let yes = |p: &str| in_protected_place(Path::new(p), home);
        for place in [
            "Desktop",
            "Documents",
            "Downloads",
            "Library/Mobile Documents",
            "Library/CloudStorage",
        ] {
            let place = format!("/Users/someone/{place}");
            assert!(yes(&place), "{place}");
            assert!(yes(&format!("{place}/proj/src")), "{place}/proj/src");
        }
        assert!(yes(
            "/Users/someone/Library/Mobile Documents/com~apple~CloudDocs/x"
        ));
        assert!(yes("/Users/someone/Library/CloudStorage/Dropbox/x"));
        assert!(yes("/Volumes/Some Disk/x"));
        // Look-alikes and other places.
        assert!(!yes("/Users/someone/Documents2"));
        assert!(!yes("/Users/someone/Documents2/x"));
        assert!(!yes("/Users/someone/dev/Documents/x"));
        assert!(!yes("/Users/someone/Library/Caches/x"));
        assert!(!yes("/Users/someone/Library"));
        assert!(!yes("/Users/someone/dev/x"));
        assert!(!yes("/Users/someone"));
        assert!(!yes("/Users/other/Documents/x"));
        assert!(!yes("/opt/Documents/x"));
        assert!(!yes("/VolumesX/x"));
        assert!(!yes("/Volumes"));
    }

    #[test]
    fn code_names_constants_and_declarations_are_ranked() {
        assert!(looks_like_code_name("retranscribe_history"));
        assert!(looks_like_code_name("AudioClip"));
        assert!(looks_like_code_name("presetRow"));
        assert!(looks_like_code_name("TARGET_SAMPLE_RATE"));
        assert!(!looks_like_code_name("hello"));
        assert!(!looks_like_code_name("HTTP"));
        assert!(!looks_like_code_name("MAX"));
        assert!(!looks_like_code_name("a_b"));
        let path =
            std::env::temp_dir().join(format!("splashdown-idents-{}.rs", std::process::id()));
        std::fs::write(
            &path,
            "const TARGET_SAMPLE_RATE: u32 = 16000;\nstruct Engine {}\nfn find_pause() { find_pause(); let clip: AudioClip = x; the word }",
        )
        .unwrap();
        let found = identifiers([path.clone()].into_iter(), IDENTIFIERS);
        assert!(found.contains(&"find_pause".to_string()), "{found:?}");
        assert!(
            found.contains(&"TARGET_SAMPLE_RATE".to_string()),
            "{found:?}"
        );
        assert!(found.contains(&"Engine".to_string()), "{found:?}");
        assert!(found.contains(&"AudioClip".to_string()), "{found:?}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn switching_open_file_refreshes_symbols_and_reads_manifests() {
        let root = std::env::temp_dir().join(format!("splashdown-ide-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join(".git/HEAD"), "ref: refs/heads/feat/warm-mic\n").unwrap();
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"splashdown-demo\"\n\n[dependencies]\ntauri = \"2\"\nreqwest = \"0.13\"\n",
        )
        .unwrap();
        let file_a = root.join("src/alpha.rs");
        let file_b = root.join("src/beta.rs");
        std::fs::write(&file_a, "struct AlphaEngine {}\nfn alpha_dispatch() {}\n").unwrap();
        std::fs::write(&file_b, "struct BetaScheduler {}\nfn beta_render() {}\n").unwrap();

        let first = for_document(&file_a, true).unwrap();
        assert_eq!(first.identifiers[0], "AlphaEngine");
        assert!(first.identifiers.contains(&"splashdown-demo".to_string()));
        assert!(first.identifiers.contains(&"warm-mic".to_string()));
        assert!(first.identifiers.contains(&"reqwest".to_string()));

        // Switching to file_b within the 60 s repo cache immediately surfaces file_b's symbols first.
        let second = for_document(&file_b, true).unwrap();
        assert_eq!(second.identifiers[0], "BetaScheduler");
        assert!(second.identifiers.contains(&"beta_render".to_string()));

        let _ = std::fs::remove_dir_all(&root);
    }
}
