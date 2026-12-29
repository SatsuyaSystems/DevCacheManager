mod art;
mod language;
mod preferences;
mod safety;
mod scan;
mod treemap;
mod view;
mod window;

use eframe::egui::{self, Context};
use language::Language;
use preferences::Preferences;
use safety::Risk;
use scan::{Entry, Kind, Progress, Report};
use std::{
    collections::HashSet,
    env,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::Ordering::Relaxed,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
    time::Duration,
};

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1160., 830.])
            .with_decorations(false)
            .with_transparent(true)
            .with_min_inner_size([940., 620.])
            .with_icon(art::app_icon())
            .with_app_id("devcache-manager"),
        ..Default::default()
    };
    eframe::run_native(
        "DevCache Manager",
        options,
        Box::new(|cc| {
            art::setup(&cc.egui_ctx);
            Ok(Box::new(App::new(&cc.egui_ctx)))
        }),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Project,
    Category,
    Activity,
    Risk,
    Size,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialog {
    Settings,
    Folders,
    Protected,
    Review,
    Problems,
    Detail(usize),
    Help,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pick {
    Add,
    Replace(usize),
    Protect,
}

enum Event {
    Scanned(Report),
    Picked(Pick, Vec<PathBuf>),
    Trashed(Vec<PathBuf>, Vec<String>),
}
enum Task {
    Scan(Arc<Progress>),
    Pick,
    Trash,
}

#[derive(Default)]
struct Filters {
    search: String,
    category: Option<Kind>,
    age: u64,
    risk: Option<Risk>,
}

struct App {
    logo: egui::TextureHandle,
    language: Language,
    roots: Vec<PathBuf>,
    protected: Vec<PathBuf>,
    saved_protection: Vec<PathBuf>,
    config_error: Option<String>,
    show_map: bool,
    home: PathBuf,
    config: PathBuf,
    caches: bool,
    has_results: bool,
    report: Report,
    selected: HashSet<usize>,
    filters: Filters,
    sort: Sort,
    desc: bool,
    task: Option<(Task, Receiver<Event>)>,
    dialog: Option<Dialog>,
    notice: String,
    errors: Vec<String>,
    reset_scroll: bool,
}

impl App {
    fn new(ctx: &Context) -> Self {
        let home = env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let config = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
            .join("devcache-manager/settings.json");
        let given = env::args_os().skip(1).map(PathBuf::from).collect();
        Self::with_paths(ctx, home, config, given)
    }
    fn with_paths(ctx: &Context, home: PathBuf, config: PathBuf, given: Vec<PathBuf>) -> Self {
        let (settings, config_error) = match Preferences::load(&config, &home, given) {
            Ok(p) => (p, None),
            Err(e) => (
                Preferences {
                    language: Language::English,
                    roots: vec![home.clone()],
                    protected: vec![],
                    caches: false,
                },
                Some(format!(
                    "Cannot read {} ({e}). Cleanup and saving are disabled.",
                    config.display()
                )),
            ),
        };
        Self {
            logo: art::logo_texture(ctx),
            has_results: false,
            language: settings.language,
            roots: settings.roots,
            saved_protection: settings.protected.clone(),
            protected: settings.protected,
            config_error,
            show_map: false,
            home,
            config,
            caches: settings.caches,
            report: Report::default(),
            selected: HashSet::new(),
            filters: Filters::default(),
            sort: Sort::Size,
            desc: true,
            task: None,
            dialog: None,
            notice: String::new(),
            errors: vec![],
            reset_scroll: true,
        }
    }
    fn save_settings(&mut self) {
        if self.config_error.is_some() {
            return;
        }
        let prefs = Preferences {
            language: self.language,
            roots: self.roots.clone(),
            protected: self.protected.clone(),
            caches: self.caches,
        };
        if let Err(e) = prefs.save(&self.config, &self.saved_protection) {
            self.notice.clear();
            self.errors.push(format!(
                "{} ({e})",
                self.language.t(
                    "Could not save settings",
                    "Einstellungen konnten nicht gespeichert werden"
                )
            ));
        } else {
            self.saved_protection = prefs.protected;
        }
    }
    fn run(&mut self, task: Task, work: impl FnOnce() -> Event + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.task = Some((task, rx));
        thread::spawn(move || {
            let _ = tx.send(work());
        });
    }
    fn start_scan(&mut self) {
        if self.task.is_some() {
            return;
        }
        self.errors.clear();
        self.notice.clear();
        let progress = Arc::new(Progress {
            language: self.language,
            ..Progress::default()
        });
        let roots = self.roots.clone();
        let protected = self.protected.clone();
        let home = self.caches.then(|| self.home.clone());
        self.selected.clear();
        self.reset_scroll = true;
        self.run(Task::Scan(progress.clone()), move || {
            Event::Scanned(scan::scan_many(
                &roots,
                home.as_deref(),
                &protected,
                &progress,
            ))
        });
    }
    fn cancel_scan(&mut self) {
        if let Some((Task::Scan(progress), _)) = &self.task {
            progress.stop.store(true, Relaxed);
            // Dropping the receiver also discards a result already queued by the old worker.
            self.task = None;
            self.notice = self.language.t("Scan cancelled", "Scan abgebrochen").into();
        }
    }

    fn reset_scope(&mut self) {
        self.cancel_scan();
        self.has_results = false;
        self.report = Report::default();
        self.selected.clear();
        self.filters = Filters::default();
        self.notice.clear();
        self.errors.clear();
        self.save_settings();
    }

    fn pick(&mut self, mode: Pick) {
        self.cancel_scan();
        if self.task.is_some() {
            return;
        }
        let current = match mode {
            Pick::Replace(i) => &self.roots[i],
            _ => &self.roots[0],
        }
        .clone();
        let language = self.language;
        self.run(Task::Pick, move || {
            let title = match mode {
                Pick::Protect => language.t("Protect folders", "Ordner schützen"),
                Pick::Add => language.t("Add project folders", "Projektordner hinzufügen"),
                Pick::Replace(_) => language.t("Select project folder", "Projektordner auswählen"),
            };
            let picker = rfd::FileDialog::new()
                .set_title(title)
                .set_directory(current);
            let paths = match mode {
                Pick::Replace(_) => picker.pick_folder().into_iter().collect(),
                _ => picker.pick_folders().unwrap_or_default(),
            };
            Event::Picked(mode, paths)
        });
    }

    fn remove_root(&mut self, index: usize) {
        if self.roots.len() > 1 && index < self.roots.len() {
            self.roots.remove(index);
            self.reset_scope();
        }
    }

    fn protect(&mut self, paths: Vec<PathBuf>) {
        self.cancel_scan();
        for path in preferences::normalize(paths) {
            if !self.protected.contains(&path) {
                self.protected.push(path);
            }
        }
        self.selected.clear();
        self.reset_scroll = true;
        self.report
            .entries
            .retain(|e| !scan::protected_path(&e.path, &self.protected));
        self.notice = self
            .language
            .t("Protection updated", "Schutz aktualisiert")
            .into();
        self.save_settings();
    }

    fn picked(&mut self, mode: Pick, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        match mode {
            Pick::Protect => {
                self.protect(paths);
                self.dialog = Some(Dialog::Protected);
                return;
            }
            Pick::Replace(i) => self.roots[i] = paths.into_iter().next().unwrap(),
            Pick::Add => self.roots.extend(paths),
        }
        self.roots = preferences::normalize(std::mem::take(&mut self.roots));
        self.reset_scope();
    }

    fn can_select(&self, index: usize) -> bool {
        self.config_error.is_none()
            && self.report.entries.get(index).is_some_and(|e| {
                !e.git.blocked() && !scan::protected_path(&e.path, &self.protected)
            })
    }
    fn clean(&mut self) {
        if self.task.is_some()
            || self.selected.is_empty()
            || self.selected.iter().any(|&i| !self.can_select(i))
        {
            return;
        }
        let mut protected = self.protected.clone();
        let config = self.config.clone();
        let entries: Vec<_> = self.selected_entries().cloned().collect();
        self.selected.clear();
        let language = self.language;
        self.run(Task::Trash, move || {
            let mut errors = Vec::new();
            let mut moved = Vec::new();
            // A second instance may have protected a folder after this scan.
            match preferences::saved_protection(&config) {
                Ok(extra) => protected.extend(extra),
                Err(err) => {
                    return Event::Trashed(
                        moved,
                        vec![format!(
                            "{} ({err})",
                            language.t(
                                "Cannot verify protected folders",
                                "Geschützte Ordner konnten nicht geprüft werden"
                            )
                        )],
                    );
                }
            }
            for e in entries {
                match e.trash(language, &protected) {
                    Ok(()) => moved.push(e.path),
                    Err(err) => errors.push(format!("{} — {err}", e.path.display())),
                }
            }
            Event::Trashed(moved, errors)
        });
    }
    fn poll(&mut self, ctx: &Context) {
        let Some((_, rx)) = &self.task else { return };
        ctx.request_repaint_after(Duration::from_millis(80));
        let event = match rx.try_recv() {
            Ok(event) => event,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.task = None;
                self.errors.push(
                    self.language
                        .t("Operation interrupted.", "Vorgang wurde unterbrochen.")
                        .into(),
                );
                self.dialog = Some(Dialog::Problems);
                return;
            }
        };
        self.task = None;
        self.handle(event);
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Scanned(report) => {
                self.has_results = true;
                self.report = report;
            }
            Event::Picked(mode, paths) => self.picked(mode, paths),
            Event::Trashed(moved, errors) => {
                let count = moved.len();
                let moved: HashSet<_> = moved.into_iter().collect();
                self.report
                    .entries
                    .retain(|entry| !moved.contains(&entry.path));
                self.errors = errors;
                self.notice = format!(
                    "{count} {}",
                    self.language
                        .t("moved to trash", "in den Papierkorb verschoben")
                );
                if !self.errors.is_empty() {
                    self.dialog = Some(Dialog::Problems);
                }
            }
        }
    }

    fn path_label(&self, path: &Path) -> String {
        match path.strip_prefix(&self.home) {
            Ok(rest) => Path::new("~").join(rest).to_string_lossy().into_owned(),
            Err(_) => path.to_string_lossy().into_owned(),
        }
    }
    fn visible(&self) -> Vec<usize> {
        let search = self.filters.search.trim().to_lowercase();
        let entries = &self.report.entries;
        let mut ids: Vec<_> = entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                self.filters.category.is_none_or(|k| e.kind == k)
                    && self.filters.risk.is_none_or(|risk| e.risk() == risk)
                    && e.days() >= self.filters.age
                    && (search.is_empty()
                        || e.path.to_string_lossy().to_lowercase().contains(&search)
                        || self
                            .language
                            .category(e.kind)
                            .to_lowercase()
                            .contains(&search)
                        || e.title.to_lowercase().contains(&search))
            })
            .map(|(i, _)| i)
            .collect();
        ids.sort_unstable_by(|&a, &b| {
            let (a, b) = (&entries[a], &entries[b]);
            let order = match self.sort {
                Sort::Risk => a.risk().cmp(&b.risk()),
                Sort::Size => a.bytes().cmp(&b.bytes()),
                Sort::Project => a.title.cmp(&b.title),
                Sort::Activity => a.active.cmp(&b.active),
                Sort::Category => a.kind.cmp(&b.kind),
            };
            (if self.desc { order.reverse() } else { order }).then_with(|| a.path.cmp(&b.path))
        });
        ids
    }
    fn selected_entries(&self) -> impl Iterator<Item = &Entry> {
        self.report
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| self.selected.contains(&i).then_some(e))
    }
}
impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.; 4]
    }

    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.poll(ctx);
        self.ui(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn app(dir: &Path) -> App {
        App::with_paths(
            &Context::default(),
            dir.to_owned(),
            dir.join("settings.json"),
            vec![dir.to_owned()],
        )
    }

    #[test]
    fn startup_and_scope_changes_wait_for_start() {
        let dir = tempdir().unwrap();
        let mut app = app(dir.path());
        assert!(app.task.is_none() && !app.has_results);
        app.handle(Event::Picked(Pick::Replace(0), vec![dir.path().to_owned()]));
        assert_eq!(app.roots, vec![dir.path()]);
        assert!(app.task.is_none() && !app.has_results);
        app.caches = false;
        app.reset_scope();
        assert!(app.task.is_none());
        app.start_scan();
        let (task, rx) = app.task.take().unwrap();
        assert!(matches!(task, Task::Scan(_)));
        app.handle(rx.recv_timeout(Duration::from_secs(3)).unwrap());
        assert!(app.has_results);
        assert!(app.report.entries.is_empty());
    }

    #[test]
    fn multi_folder_selection_and_protection_survive_restart_without_scanning() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        let dev = home.join("dev");
        let work = home.join("work");
        let config = home.join("settings.json");
        fs::create_dir_all(dev.join("example/node_modules")).unwrap();
        fs::create_dir_all(work.join("other/__pycache__")).unwrap();
        let mut app = app(home);
        app.handle(Event::Picked(Pick::Replace(0), vec![dev.clone()]));
        app.handle(Event::Picked(Pick::Add, vec![work.clone(), dev.clone()]));
        assert_eq!(app.roots, [dev.clone(), work.clone()]);
        assert!(app.task.is_none());
        app.start_scan();
        let (_, rx) = app.task.take().unwrap();
        app.handle(rx.recv_timeout(Duration::from_secs(3)).unwrap());
        assert_eq!(app.report.entries.len(), 2);
        app.selected.extend([0, 1]);
        app.protect(vec![dev.join("example")]);
        assert!(app.selected.is_empty());
        assert_eq!(app.report.entries.len(), 1);
        assert_eq!(app.report.entries[0].path, work.join("other/__pycache__"));
        let mut next = App::with_paths(&Context::default(), home.to_owned(), config, vec![]);
        assert!(next.task.is_none() && !next.has_results);
        assert_eq!(next.protected, [dev.join("example")]);
        assert_eq!(next.roots, [dev, work.clone()]);
        next.remove_root(0);
        next.remove_root(0);
        assert_eq!(next.roots, [work]);
        assert!(next.task.is_none());
    }

    #[test]
    fn a_git_lock_applies_even_when_selection_bypasses_the_ui() {
        let dir = tempdir().unwrap();
        let mut app = app(dir.path());
        fs::create_dir(dir.path().join("node_modules")).unwrap();
        fs::create_dir(dir.path().join("__pycache__")).unwrap();
        let mut report = scan::scan(dir.path(), None, &Progress::default());
        report.entries[0].git = safety::GitStatus::Tracked;
        app.handle(Event::Scanned(report));
        app.filters.risk = Some(Risk::High);
        assert_eq!(app.visible(), [0]);
        assert!(!app.can_select(0));
        assert!(app.can_select(1));
        app.selected.extend([0, 1]);
        app.clean();
        assert!(app.task.is_none());
    }

    #[test]
    fn stale_results_are_discarded_when_switching_folders() {
        let dir = tempdir().unwrap();
        let mut app = app(dir.path());
        let p = Arc::new(Progress::default());
        let (tx, rx) = mpsc::channel();
        app.task = Some((Task::Scan(p.clone()), rx));
        tx.send(Event::Scanned(Report::default())).unwrap();
        app.cancel_scan();
        assert!(p.stop.load(Relaxed));
        assert!(tx.send(Event::Scanned(Report::default())).is_err());
        app.handle(Event::Picked(Pick::Replace(0), vec![dir.path().to_owned()]));
        app.poll(&Context::default());
        assert!(app.task.is_none() && !app.has_results);
        assert_eq!(app.roots, vec![dir.path()]);
    }

    #[test]
    fn trash_updates_only_confirmed_paths_without_starting_a_scan() {
        let dir = tempdir().unwrap();
        let mut app = app(dir.path());
        let node = dir.path().join("node_modules");
        fs::create_dir(&node).unwrap();
        fs::create_dir(dir.path().join("__pycache__")).unwrap();
        let report = scan::scan(dir.path(), None, &Progress::default());
        assert_eq!(report.entries.len(), 2);
        app.handle(Event::Scanned(report));
        app.handle(Event::Trashed(vec![node], vec![]));
        assert!(app.task.is_none());
        assert_eq!(app.report.entries.len(), 1);
        assert_eq!(app.report.entries[0].kind, Kind::Build);
    }
}
