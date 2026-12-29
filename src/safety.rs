use crate::{
    language::Language,
    scan::{Entry, Kind},
};
use std::{
    env,
    io::{self, Read},
    path::Path,
    process::{Command, Stdio},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Risk {
    Low,
    Medium,
    High,
}

impl Risk {
    pub fn label(self, l: Language) -> &'static str {
        match self {
            Self::Low => l.t("Low", "Niedrig"),
            Self::Medium => l.t("Medium", "Mittel"),
            Self::High => l.t("High", "Hoch"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitStatus {
    Outside,
    Untracked,
    Tracked,
    Unknown,
}

impl GitStatus {
    pub fn blocked(self) -> bool {
        matches!(self, Self::Tracked | Self::Unknown)
    }

    pub fn label(self, l: Language) -> &'static str {
        match self {
            Self::Outside => l.t("Outside Git", "Außerhalb von Git"),
            Self::Untracked => l.t("Untracked", "Nicht versioniert"),
            Self::Tracked => l.t("Git tracked", "Versioniert"),
            Self::Unknown => l.t("Git check failed", "Git-Prüfung fehlgeschlagen"),
        }
    }
}

fn git(root: &Path) -> Command {
    let mut cmd = Command::new("git");
    // In particular, never inherit an unrelated GIT_DIR, GIT_INDEX_FILE or
    // GIT_WORK_TREE from the shell that launched the app.
    cmd.env_clear()
        .env(
            "PATH",
            env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()),
        )
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_NO_LAZY_FETCH", "1")
        .arg("-C")
        .arg(root)
        .args([
            "--no-optional-locks",
            "--literal-pathspecs",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .stdin(Stdio::null());
    if let Some(parent) = root.parent() {
        cmd.env("GIT_CEILING_DIRECTORIES", parent);
    }
    cmd
}

fn index_contains(root: &Path, relative: &Path) -> io::Result<bool> {
    let mut child = git(root)
        .args(["ls-files", "--cached", "-z", "--"])
        .arg(relative)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    // One byte proves a match. Close the pipe before waiting so a large
    // tracked dependency tree cannot fill the pipe or our memory.
    let read = child.stdout.take().unwrap().read(&mut [0]);
    let status = child.wait()?;
    match read? {
        0 if status.success() => Ok(false),
        0 => Err(io::Error::other("Git index unavailable")),
        _ => Ok(true),
    }
}

/// Check every enclosing index, including worktrees with a .git file.
/// A nested repository may still have files tracked in the outer one.
pub fn git_status(path: &Path) -> GitStatus {
    let mut state = GitStatus::Outside;
    for root in path.ancestors() {
        let dot_git = root.join(".git");
        match dot_git.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            // A completely empty placeholder has neither repository data nor an index.
            // Treat unreadable or damaged metadata as an unknown status instead.
            Ok(m) if root != path && m.is_dir() => {
                match std::fs::read_dir(dot_git).map(|mut entries| entries.next()) {
                    Ok(None) => continue,
                    Ok(Some(Ok(_))) => {}
                    _ => return GitStatus::Unknown,
                }
            }
            Ok(m) if root != path && m.is_file() => {}
            _ => return GitStatus::Unknown,
        }
        match index_contains(root, path.strip_prefix(root).unwrap()) {
            Ok(true) => return GitStatus::Tracked,
            Ok(false) => state = GitStatus::Untracked,
            Err(_) => return GitStatus::Unknown,
        }
    }
    state
}

impl Entry {
    pub fn risk(&self) -> Risk {
        assess(self.git, self.kind, &self.path, Language::English).0
    }

    pub fn risk_reason(&self, l: Language) -> &'static str {
        assess(self.git, self.kind, &self.path, l).1
    }
}

// Keep the level and its explanation together. These are recovery estimates,
// never a substitute for checking Git again immediately before cleanup.
fn assess(git: GitStatus, kind: Kind, path: &Path, l: Language) -> (Risk, &'static str) {
    match git {
        GitStatus::Tracked => return (Risk::High, l.t(
            "Git tracks files here. Cleanup is blocked to protect your work.",
            "Git verwaltet hier Dateien. Zum Schutz deiner Arbeit ist die Bereinigung gesperrt.",
        )),
        GitStatus::Unknown => return (Risk::High, l.t(
            "Cleanup is blocked because the Git index could not be checked. Check Git and repository access, then rescan.",
            "Die Bereinigung ist gesperrt, weil der Git-Index nicht geprüft werden konnte. Prüfe Git und die Zugriffsrechte und scanne erneut.",
        )),
        _ => {}
    }

    match kind {
        Kind::Package => (Risk::Low, l.t(
            "This is a shared cache. Future installs or builds may need to download or regenerate files.",
            "Mehrere Projekte nutzen diesen Cache. Spätere Installationen oder Builds müssen eventuell Dateien neu laden oder erzeugen.",
        )),
        Kind::Node => (Risk::Medium, l.t(
            "Dependencies need to be reinstalled. Check for local edits inside node_modules.",
            "Abhängigkeiten müssen neu installiert werden. Prüfe node_modules auf lokale Änderungen.",
        )),
        Kind::Rust => (Risk::Medium, l.t(
            "Cargo will rebuild this output. Save any binaries you still need.",
            "Cargo erstellt die Build-Ergebnisse neu. Sichere benötigte Programme vorher.",
        )),
        Kind::Python => (Risk::High, l.t(
            "This environment may contain packages or local edits that are missing from your dependency files.",
            "Diese Umgebung kann Pakete oder lokale Änderungen enthalten, die in deinen Abhängigkeitsdateien fehlen.",
        )),
        Kind::Build => match path.file_name().and_then(|n| n.to_str()) {
            Some("__pycache__" | ".pytest_cache" | ".mypy_cache" | ".ruff_cache" | ".parcel-cache" | ".turbo") => (Risk::Low, l.t(
                "The tool normally regenerates this cache on the next run.",
                "Das Werkzeug erzeugt diesen Cache beim nächsten Lauf in der Regel neu.",
            )),
            Some(".next" | ".nuxt" | ".svelte-kit" | "target") => (Risk::Medium, l.t(
                "You may need to rebuild the project before running it again.",
                "Vor dem nächsten Start musst du das Projekt eventuell neu bauen.",
            )),
            _ => (Risk::High, l.t(
                "This folder may include hand-written files or release builds. Check its contents before cleanup.",
                "Dieser Ordner kann eigene Dateien oder fertige Releases enthalten. Prüfe den Inhalt vor der Bereinigung.",
            )),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn run(root: &Path, args: &[&str]) {
        let out = git(root).args(args).output().unwrap();
        assert!(
            out.status.success(),
            "Git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn distinguishes_tracked_ignored_and_literal_pathspecs() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let ignored = root.join("dist");
        let literal = root.join(":[cache]*");
        fs::create_dir(&ignored).unwrap();
        fs::create_dir(&literal).unwrap();
        fs::write(root.join(".gitignore"), b"/dist/\n").unwrap();
        fs::write(ignored.join("app.js"), b"").unwrap();
        fs::write(literal.join("a\nb"), b"").unwrap();
        assert_eq!(git_status(&ignored), GitStatus::Outside);
        run(root, &["init", "-q"]);
        run(root, &["add", "--", ":[cache]*"]);
        assert_eq!(git_status(&ignored), GitStatus::Untracked);
        assert_eq!(git_status(&literal), GitStatus::Tracked);
        run(root, &["add", "--force", "--", "dist/app.js"]);
        assert_eq!(git_status(&ignored), GitStatus::Tracked);
    }

    #[test]
    fn an_inner_repository_does_not_hide_an_outer_tracked_file() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let path = root.join("nested/build");
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("config.json"), b"{}").unwrap();
        run(root, &["init", "-q"]);
        run(root, &["add", "--", "nested/build"]);
        run(&root.join("nested"), &["init", "-q"]);
        assert_eq!(git_status(&path), GitStatus::Tracked);
    }

    #[test]
    fn linked_worktrees_have_their_own_index() {
        let dir = tempdir().unwrap();
        let repo = dir.path().join("repo");
        let worktree = dir.path().join("review");
        fs::create_dir(&repo).unwrap();
        run(&repo, &["init", "-q"]);
        run(
            &repo,
            &[
                "-c",
                "user.name=Tester",
                "-c",
                "user.email=test@example.com",
                "commit",
                "-qm",
                "Initial",
                "--allow-empty",
            ],
        );
        run(&repo, &["worktree", "add", "--detach", "../review", "HEAD"]);
        assert!(worktree.join(".git").is_file());
        fs::create_dir(worktree.join("build")).unwrap();
        fs::write(worktree.join("build/manual"), b"text").unwrap();
        run(&worktree, &["add", "--", "build"]);
        assert_eq!(git_status(&worktree.join("build")), GitStatus::Tracked);
    }

    #[test]
    fn empty_ancestor_placeholder_is_not_a_repository() {
        let dir = tempdir().unwrap();
        let cache = dir.path().join("build");
        let meta = dir.path().join(".git");
        fs::create_dir(&cache).unwrap();
        fs::create_dir(&meta).unwrap();
        assert_eq!(git_status(&cache), GitStatus::Outside);
        fs::write(meta.join("index"), b"damaged").unwrap();
        assert_eq!(git_status(&cache), GitStatus::Unknown);
    }

    #[test]
    fn corrupt_index_blocks_cleanup() {
        let dir = tempdir().unwrap();
        run(dir.path(), &["init", "-q"]);
        let cache = dir.path().join("dist");
        fs::create_dir(&cache).unwrap();
        fs::write(dir.path().join(".git/index"), b"invalid").unwrap();
        let status = git_status(&cache);
        assert_eq!(status, GitStatus::Unknown);
        assert!(status.blocked());
        assert!(GitStatus::Tracked.blocked());
        assert!(!GitStatus::Untracked.blocked());
        assert!(!GitStatus::Outside.blocked());
    }

    #[test]
    fn risk_depends_on_recoverability_and_git_takes_precedence() {
        for (kind, name, expected) in [
            (Kind::Build, "__pycache__", Risk::Low),
            (Kind::Package, "pip", Risk::Low),
            (Kind::Node, "node_modules", Risk::Medium),
            (Kind::Rust, "target", Risk::Medium),
            (Kind::Build, ".next", Risk::Medium),
            (Kind::Build, "dist", Risk::High),
            (Kind::Build, "build", Risk::High),
            (Kind::Python, ".venv", Risk::High),
        ] {
            let path = Path::new(name);
            let (risk, en) = assess(GitStatus::Untracked, kind, path, Language::English);
            assert_eq!(risk, expected);
            assert_ne!(
                en,
                assess(GitStatus::Untracked, kind, path, Language::German).1
            );
            for status in [GitStatus::Tracked, GitStatus::Unknown] {
                assert_eq!(assess(status, kind, path, Language::English).0, Risk::High);
            }
        }
    }
}
