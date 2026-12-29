use crate::{
    language::Language,
    safety::{GitStatus, git_status},
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs::{self, Metadata},
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Kind {
    Node,
    Rust,
    Python,
    Build,
    Package,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Self::Node,
        Self::Rust,
        Self::Python,
        Self::Build,
        Self::Package,
    ];
}

#[derive(Default)]
pub struct Progress {
    pub language: Language,
    pub stop: AtomicBool,
    pub dirs: AtomicUsize,
}

impl Progress {
    fn visit(&self) -> io::Result<()> {
        if self.stop.load(Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        self.dirs.fetch_add(1, Relaxed);
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Measurement {
    id: (u64, u64),
    bytes: u64,
    modified: SystemTime,
    changed: (i64, i64),
    files: usize,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub project: PathBuf,
    pub title: String,
    pub kind: Kind,
    pub git: GitStatus,
    pub active: SystemTime,
    pub tmpfs: Option<bool>,
    size: Measurement,
}

impl Entry {
    pub fn bytes(&self) -> u64 {
        self.size.bytes
    }
    pub fn days(&self) -> u64 {
        self.active.elapsed().unwrap_or_default().as_secs() / 86400
    }
    fn validate(&self, language: Language) -> io::Result<()> {
        if self.path.canonicalize()? != self.path
            || self.size
                != measure(
                    &self.path,
                    &Progress {
                        language,
                        ..Default::default()
                    },
                )?
        {
            return Err(io::Error::other(language.t(
                "Changed since the last scan. Please rescan.",
                "Seit dem Scan geändert. Bitte erneut scannen.",
            )));
        }
        Ok(())
    }

    fn validate_cleanup(&self, language: Language, protected: &[PathBuf]) -> io::Result<()> {
        if protected_path(&self.path, &protection_paths(protected)) {
            return Err(io::Error::other(language.t(
                "This folder overlaps a protected project.",
                "Dieser Ordner überschneidet sich mit einem geschützten Projekt.",
            )));
        }
        self.validate(language)?;
        // Staging files can change Git's index without changing this directory.
        if self.git.blocked() || git_status(&self.path).blocked() {
            return Err(io::Error::other(language.t(
                "Git protection blocked cleanup. Check tracked files and scan again.",
                "Git-Schutz verhindert die Bereinigung. Versionierte Dateien prüfen und erneut scannen.",
            )));
        }
        Ok(())
    }

    pub fn trash(&self, language: Language, protected: &[PathBuf]) -> io::Result<()> {
        self.validate_cleanup(language, protected)?;
        let output = Command::new("gio")
            .arg("trash")
            .arg(&self.path)
            .output()
            .map_err(|e| {
                io::Error::other(format!(
                    "{} ({e})",
                    language.t(
                        "Could not start gio trash",
                        "gio trash konnte nicht starten"
                    )
                ))
            })?;
        if !output.status.success() {
            return Err(io::Error::other(
                String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            ));
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Report {
    pub entries: Vec<Entry>,
    pub skipped: usize,
    pub errors: Vec<String>,
}

impl Report {
    fn skip(&mut self, path: &Path, error: impl std::fmt::Display) {
        self.skipped += 1;
        if self.errors.len() < 15 {
            self.errors.push(format!("{} — {error}", path.display()));
        }
    }
}

fn identity(m: &Metadata) -> (u64, u64) {
    (m.dev(), m.ino())
}

// Count allocated blocks. A hard-linked file is only reclaimable when every
// link to it is inside this one entry. Different entries never share its cost.
fn measure(root: &Path, progress: &Progress) -> io::Result<Measurement> {
    let m = root.symlink_metadata()?;
    if !m.is_dir() {
        return Err(io::Error::other(
            progress
                .language
                .t("Not a regular directory", "Kein reguläres Verzeichnis"),
        ));
    }
    let mut result = Measurement {
        id: identity(&m),
        bytes: 0,
        modified: UNIX_EPOCH,
        changed: (0, 0),
        files: 0,
    };
    let mut linked = HashMap::new();
    let mut seen = HashSet::new();
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        progress.visit()?;
        let m = dir.symlink_metadata()?;
        if !m.is_dir() || m.dev() != result.id.0 || !seen.insert(identity(&m)) {
            return Err(io::Error::other(progress.language.t(
                "Mount point or changed directory",
                "Einhängepunkt oder geändertes Verzeichnis",
            )));
        }
        result.include(&m);
        for item in fs::read_dir(dir)? {
            if progress.stop.load(Relaxed) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let item = item?;
            if item.file_name() == ".git" {
                return Err(io::Error::other(
                    progress
                        .language
                        .t("Contains a Git repository", "Enthält ein Git-Repository"),
                ));
            }
            let meta = item.metadata()?; // DirEntry::metadata does not follow symlinks.
            if meta.is_dir() {
                pending.push(item.path());
            } else {
                result.include(&meta);
                if meta.nlink() > 1 {
                    let count = linked.entry(identity(&meta)).or_insert(0_u64);
                    *count += 1;
                    if *count != meta.nlink() {
                        result.bytes -= meta.blocks() * 512;
                    }
                }
            }
        }
    }
    Ok(result)
}

impl Measurement {
    fn include(&mut self, m: &Metadata) {
        self.files += 1;
        self.bytes += m.blocks() * 512;
        self.modified = self.modified.max(m.modified().unwrap_or(UNIX_EPOCH));
        self.changed = self.changed.max((m.ctime(), m.ctime_nsec()));
    }
}

const MARKERS: &[&str] = &[
    ".git",
    "Cargo.toml",
    "package.json",
    "pyproject.toml",
    "requirements.txt",
    "setup.py",
    "Pipfile",
    "go.mod",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "CMakeLists.txt",
    "meson.build",
    "Makefile",
    "composer.json",
];

fn classify(path: &Path, markers: &HashSet<String>) -> Option<Kind> {
    let name = path.file_name()?.to_str()?;
    match name {
        "node_modules" => Some(Kind::Node),
        "target" if markers.contains("Cargo.toml") || path.join(".rustc_info.json").is_file() => {
            Some(Kind::Rust)
        }
        "target" if markers.contains("pom.xml") => Some(Kind::Build),
        "dist" | "build" | ".next" | ".nuxt" | ".svelte-kit" | ".turbo" | ".parcel-cache"
            if markers.iter().any(|m| m != ".git") || path.join("CMakeCache.txt").is_file() =>
        {
            Some(Kind::Build)
        }
        "__pycache__" | ".pytest_cache" | ".mypy_cache" | ".ruff_cache" => Some(Kind::Build),
        _ if path.join("pyvenv.cfg").is_file() => Some(Kind::Python),
        _ => None,
    }
}

const CACHES: &[(&str, &str)] = &[
    (".npm/_cacache", "npm"),
    (".cache/yarn", "Yarn"),
    (".cache/pip", "pip"),
    (".cache/uv", "uv"),
    (".cache/pypoetry/artifacts", "Poetry"),
    (".cache/go-build", "Go"),
    (".cache/composer/files", "Composer"),
    (".cargo/registry/cache", "Cargo"),
    (".gradle/caches", "Gradle"),
    (".local/share/pnpm/store", "pnpm"),
];

fn title(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

// Linux TMPFS_MAGIC from linux/magic.h. Check each entry, as /tmp may
// contain separate mounts. /var/tmp is intentionally excluded.
fn temp_storage(path: &Path) -> Option<bool> {
    path.starts_with("/tmp")
        .then(|| rustix::fs::statfs(path).is_ok_and(|s| s.f_type == 0x0102_1994))
}

// A candidate cannot be removed if it is in a protected project or if moving
// the whole candidate would also move a protected subdirectory.
pub fn protected_path(path: &Path, protected: &[PathBuf]) -> bool {
    protected
        .iter()
        .any(|p| path.starts_with(p) || p.starts_with(path))
}

fn protection_paths(protected: &[PathBuf]) -> Vec<PathBuf> {
    let mut paths = protected.to_vec();
    for p in protected {
        if let Ok(actual) = p.canonicalize()
            && actual != *p
        {
            paths.push(actual);
        }
    }
    paths
}

#[derive(Default)]
struct Discovery {
    report: Report,
    protected: Vec<PathBuf>,
    seen: HashSet<(u64, u64)>,
    projects: HashMap<PathBuf, SystemTime>,
    candidates: BTreeMap<PathBuf, (PathBuf, String, Kind)>,
}

impl Discovery {
    fn discover(&mut self, root: PathBuf, progress: &Progress) {
        if self.protected.iter().any(|p| root.starts_with(p)) || self.candidates.contains_key(&root)
        {
            return;
        }
        let metadata = match root.symlink_metadata() {
            Ok(m) => m,
            Err(e) => {
                self.report.skip(&root, e);
                return;
            }
        };
        if !self.seen.insert(identity(&metadata)) {
            return;
        }
        let device = metadata.dev();
        let mut pending = vec![(root, None::<PathBuf>)];
        while let Some((dir, parent_project)) = pending.pop() {
            if progress.visit().is_err() {
                return;
            }
            let items = match fs::read_dir(&dir) {
                Ok(items) => items,
                Err(e) => {
                    self.report.skip(&dir, e);
                    continue;
                }
            };
            let mut children = Vec::new();
            let mut markers = HashSet::new();
            let mut modified = UNIX_EPOCH;
            for item in items {
                if progress.stop.load(Relaxed) {
                    return;
                }
                let result = item.and_then(|item| item.metadata().map(|m| (item, m)));
                let (item, m) = match result {
                    Ok(pair) => pair,
                    Err(e) => {
                        self.report.skip(&dir, e);
                        continue;
                    }
                };
                if m.is_symlink() {
                    continue;
                }
                let name = item.file_name().to_string_lossy().into_owned();
                if MARKERS.contains(&name.as_str()) {
                    markers.insert(name.clone());
                }
                if m.is_dir() {
                    if m.dev() == device {
                        let child = item.path();
                        if !self.protected.iter().any(|p| child.starts_with(p)) {
                            children.push((child, identity(&m)));
                        }
                    }
                } else if m.is_file() {
                    modified = modified.max(m.modified().unwrap_or(UNIX_EPOCH));
                }
            }
            let project = if markers.is_empty() {
                parent_project
            } else {
                Some(dir.clone())
            };
            let key = project.as_ref().unwrap_or(&dir);
            if project.is_some() || !children.is_empty() {
                let last = self.projects.entry(key.clone()).or_insert(UNIX_EPOCH);
                *last = (*last).max(modified);
            }
            for (child, id) in children {
                if progress.stop.load(Relaxed) {
                    return;
                }
                if let Some(kind) = classify(&child, &markers) {
                    if !protected_path(&child, &self.protected) {
                        self.candidates
                            .insert(child, (key.clone(), title(key), kind));
                    }
                } else if !title(&child).starts_with('.') && self.seen.insert(id) {
                    pending.push((child, project.clone()));
                }
            }
        }
    }
}

pub fn scan_many(
    roots: &[PathBuf],
    cache_home: Option<&Path>,
    protected: &[PathBuf],
    progress: &Progress,
) -> Report {
    let mut scan = Discovery {
        protected: protection_paths(protected),
        ..Default::default()
    };
    // Visit ancestors first, retaining project context for nested roots. An
    // explicitly requested hidden folder or mount is still discoverable.
    let mut canonical = BTreeSet::new();
    for root in roots {
        if progress.stop.load(Relaxed) {
            return Report::default();
        }
        if scan.protected.iter().any(|p| root.starts_with(p)) {
            continue;
        }
        match root.canonicalize() {
            Ok(path) => {
                canonical.insert(path);
            }
            Err(e) => scan.report.skip(root, e),
        }
    }
    for root in canonical {
        if progress.stop.load(Relaxed) {
            return Report::default();
        }
        scan.discover(root, progress);
    }

    let Discovery {
        mut report,
        mut projects,
        mut candidates,
        protected,
        ..
    } = scan;
    if let Some(home) = cache_home {
        for &(rel, name) in CACHES {
            let path = home.join(rel);
            if !protected_path(&path, &protected) && path.is_dir() {
                candidates.insert(path.clone(), (path, name.into(), Kind::Package));
            }
        }
    }

    // Path order groups descendants immediately after an ancestor. This also
    // covers explicit roots inside a discovered cache or global package store.
    let mut measured = HashSet::new();
    for (path, (project, title, kind)) in candidates {
        if report
            .entries
            .last()
            .is_some_and(|e| path.starts_with(&e.path))
        {
            continue;
        }
        if progress.stop.load(Relaxed) {
            return Report::default();
        }
        if path.canonicalize().as_ref().ok() != Some(&path) {
            report.skip(
                &path,
                progress.language.t(
                    "Symlink or invalid path",
                    "Verknüpfung oder ungültiger Pfad",
                ),
            );
            continue;
        }
        match measure(&path, progress) {
            Ok(size) => {
                if !measured.insert(size.id) {
                    continue;
                }
                let active = projects.entry(project.clone()).or_insert(UNIX_EPOCH);
                *active = (*active).max(size.modified);
                report.entries.push(Entry {
                    tmpfs: temp_storage(&path),
                    git: git_status(&path),
                    path,
                    project,
                    title,
                    kind,
                    active: *active,
                    size,
                });
            }
            Err(_) if progress.stop.load(Relaxed) => return Report::default(),
            Err(e) => report.skip(&path, e),
        }
    }
    for entry in &mut report.entries {
        entry.active = projects[&entry.project];
    }
    report
}

#[cfg(test)]
pub fn scan(root: &Path, cache_home: Option<&Path>, progress: &Progress) -> Report {
    scan_many(&[root.to_owned()], cache_home, &[], progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::unix::fs::symlink, time::Duration};
    use tempfile::tempdir;

    fn file(root: &Path, rel: &str) -> PathBuf {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, [42; 8192]).unwrap();
        path
    }

    #[test]
    fn temp_hint_is_specific_to_tmp() {
        assert_eq!(temp_storage(Path::new("/var/tmp")), None);
        assert_eq!(temp_storage(Path::new("/tmp2")), None);
        assert!(temp_storage(Path::new("/tmp")).is_some());
    }

    fn local(root: &Path) -> Vec<Entry> {
        scan(root, None, &Progress::default()).entries
    }

    #[test]
    fn overlapping_roots_and_global_caches_count_once() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        file(root, "a/web/node_modules/lib/node_modules/inner");
        file(root, "a/.hidden/project/node_modules/example");
        file(root, "b/api/Cargo.toml");
        file(root, "b/api/target/debug/foo");
        file(root, ".cache/pip/package/__pycache__/file");
        symlink(root.join("a"), root.join("alias")).unwrap();
        let roots = [
            "a/web/node_modules/lib",
            "a/web",
            "a/.hidden",
            "a",
            "alias",
            "a",
            "b",
            ".cache/pip",
        ]
        .map(|p| root.join(p));
        let report = scan_many(&roots, Some(root), &[], &Progress::default());
        assert_eq!(report.skipped, 0);
        assert_eq!(report.entries.len(), 4);
        let paths: HashSet<_> = report.entries.iter().map(|e| e.path.clone()).collect();
        for expected in [
            "a/web/node_modules",
            "a/.hidden/project/node_modules",
            "b/api/target",
            ".cache/pip",
        ] {
            assert!(paths.contains(&root.join(expected)));
        }
    }

    #[test]
    fn protection_applies_to_scan_roots_global_caches_and_nested_content() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        file(root, "app/node_modules/file");
        file(root, "app-copy/node_modules/file");
        file(root, "web/node_modules/local/file");
        file(root, ".cache/pip/entry");
        symlink(root.join("app"), root.join("alias")).unwrap();
        let protected = ["alias", "web/node_modules/local", ".cache"].map(|p| root.join(p));
        let report = scan_many(
            &[root.to_owned(), root.join("app")],
            Some(root),
            &protected,
            &Progress::default(),
        );
        assert_eq!(report.entries.len(), 1);
        assert_eq!(report.entries[0].path, root.join("app-copy/node_modules"));
        assert_eq!(report.skipped, 0);
    }

    #[test]
    fn protection_changes_are_enforced_before_trashing() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        file(root, "web/node_modules/local/file");
        let entry = local(root).pop().unwrap();
        for path in ["web", "web/node_modules", "web/node_modules/local"] {
            assert!(
                entry
                    .validate_cleanup(Language::English, &[root.join(path)])
                    .is_err()
            );
        }
    }

    #[test]
    fn newly_staged_files_are_blocked_even_if_measurement_has_not_changed() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let git = |args: &[&str]| {
            assert!(
                Command::new("git")
                    .current_dir(root)
                    .env_clear()
                    .env("PATH", std::env::var_os("PATH").unwrap())
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        };
        git(&["init", "-q"]);
        file(root, "node_modules/local/file");
        let entry = local(root).pop().unwrap();
        assert_eq!(entry.git, GitStatus::Untracked);
        git(&["add", "-f", "--", "node_modules/local/file"]);
        assert!(entry.validate(Language::English).is_ok());
        assert!(entry.validate_cleanup(Language::English, &[]).is_err());
        let tracked = local(root).pop().unwrap();
        assert_eq!(tracked.git, GitStatus::Tracked);
        git(&["rm", "-q", "--cached", "--", "node_modules/local/file"]);
        assert!(tracked.validate_cleanup(Language::English, &[]).is_err());
    }

    #[test]
    fn recognizes_all_categories_and_only_counts_outermost_folders() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        for path in [
            "web/package.json",
            "web/node_modules/x/node_modules/lib/index.js",
            "web/dist/index.js",
            "core/Cargo.toml",
            "core/target/debug/foo",
            "ml/pyproject.toml",
            "ml/env-custom/pyvenv.cfg",
            "ml/env-custom/lib/__pycache__/x.pyc",
            ".cache/pip/http/wheel",
            "misc/target/important",
            "misc/build/file",
            "misc/venv/file",
        ] {
            file(root, path);
        }
        let mut kinds: Vec<_> = scan(root, Some(root), &Progress::default())
            .entries
            .iter()
            .map(|e| e.kind)
            .collect();
        kinds.sort();
        assert_eq!(kinds, Kind::ALL);
        assert_eq!(local(root).len(), 4);
    }

    #[test]
    fn updates_activity_for_the_whole_project_but_isolates_nested_projects() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let old = SystemTime::now() - Duration::from_secs(86400 * 120);
        for path in [
            "web/package.json",
            "web/node_modules/test",
            "web/dist/index.js",
            "web/src/a.ts",
        ] {
            let path = file(root, path);
            for p in [&path, path.parent().unwrap()] {
                fs::File::open(p).unwrap().set_modified(old).unwrap();
            }
        }
        file(root, "web/nested/Cargo.toml");
        file(root, "web/nested/target/build/app");
        let entries = local(root);
        assert_eq!(entries.len(), 3);
        assert_eq!(
            entries
                .iter()
                .filter(|e| e.days() >= 120 && e.title == "web")
                .count(),
            2
        );
        file(root, "web/src/b.ts");
        assert!(local(root).iter().all(|e| e.days() == 0));
    }

    #[test]
    fn does_not_follow_links_or_offer_repositories() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let external = file(root, "private/file");
        symlink(root.join("private"), root.join("node_modules")).unwrap();
        file(root, "py/.venv/pyvenv.cfg");
        symlink(root, root.join("py/.venv/loop")).unwrap();
        file(root, "js/package.json");
        file(root, "js/build/.git/HEAD");
        let report = scan(root, None, &Progress::default());
        assert_eq!(report.entries.len(), 1);
        assert_eq!(report.entries[0].kind, Kind::Python);
        assert_eq!(report.entries[0].size.files, 3);
        assert_eq!(report.skipped, 1);
        assert!(external.is_file());
    }

    #[test]
    fn counts_physical_blocks_once_and_excludes_external_hardlinks() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let data = file(root, "node_modules/one");
        let cache = data.parent().unwrap();
        fs::hard_link(&data, cache.join("two")).unwrap();
        let expected =
            (cache.metadata().unwrap().blocks() + data.metadata().unwrap().blocks()) * 512;
        assert_eq!(local(root)[0].bytes(), expected);
        fs::hard_link(&data, root.join("outside")).unwrap();
        assert_eq!(
            local(root)[0].bytes(),
            cache.metadata().unwrap().blocks() * 512
        );
    }

    #[test]
    fn rejects_changed_and_replaced_directories_before_trashing() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        file(root, "node_modules/original");
        let entry = local(root).pop().unwrap();
        assert!(entry.validate(Language::English).is_ok());
        file(root, "node_modules/new");
        assert!(entry.validate(Language::English).is_err());
        let next = local(root).pop().unwrap();
        let other = root.join("other");
        fs::rename(&next.path, &other).unwrap();
        symlink(&other, &next.path).unwrap();
        assert!(next.validate(Language::English).is_err());
    }

    #[test]
    fn cancelled_scans_produce_no_candidates_and_missing_paths_are_reported() {
        let dir = tempdir().unwrap();
        file(dir.path(), "node_modules/data");
        let p = Progress::default();
        p.stop.store(true, Relaxed);
        assert!(scan(dir.path(), None, &p).entries.is_empty());
        assert_eq!(
            scan(&dir.path().join("missing"), None, &Progress::default()).skipped,
            1
        );
    }
}
