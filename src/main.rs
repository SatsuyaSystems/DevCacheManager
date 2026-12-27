mod art;
mod language;
use language::Language;
mod scan;
mod view;
mod window;

use eframe::egui::{self, Context};
use scan::{Entry, Kind, Progress, Report};
use std::{
    collections::HashSet,
    env, fs,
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
    Size,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialog {
    Settings,
    Review,
    Problems,
    Detail(usize),
    Help,
}

enum Event {
    Scanned(Report),
    Picked(Option<PathBuf>),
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
}

struct App {
    logo: egui::TextureHandle,
    language: Language,
    root: PathBuf,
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
        let settings: serde_json::Value = fs::read(&config)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let given = env::args_os().nth(1).map(PathBuf::from);
        let caches = given.is_none() && settings["caches"].as_bool().unwrap_or(true);
        let root = given
            .or_else(|| {
                settings["root"]
                    .as_str()
                    .map(PathBuf::from)
                    .filter(|p| p.is_dir())
            })
            .or_else(|| {
                ["dev", "Projects", "Projekte", "Code", "src"]
                    .iter()
                    .map(|d| home.join(d))
                    .find(|p| p.is_dir())
            })
            .unwrap_or_else(|| home.clone());
        Self {
            logo: art::logo_texture(ctx),
            has_results: false,
            language: Language::from_code(settings["language"].as_str()),
            root: root.canonicalize().unwrap_or(root),
            home,
            config,
            caches,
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
        let data = serde_json::json!({"language": self.language.code(), "root": self.root.to_str(), "caches": self.caches});
        if let Err(e) = fs::create_dir_all(self.config.parent().unwrap())
            .and_then(|_| fs::write(&self.config, data.to_string()))
        {
            self.errors.push(format!(
                "{} ({e})",
                self.language.t(
                    "Could not save settings",
                    "Einstellungen konnten nicht gespeichert werden"
                )
            ));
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
        let root = self.root.clone();
        let home = self.caches.then(|| self.home.clone());
        self.selected.clear();
        self.reset_scroll = true;
        self.run(Task::Scan(progress.clone()), move || {
            Event::Scanned(scan::scan(&root, home.as_deref(), &progress))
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

    fn choose_root(&mut self) {
        self.cancel_scan();
        if self.task.is_some() {
            return;
        }
        let current = self.root.clone();
        let language = self.language;
        self.run(Task::Pick, move || {
            Event::Picked(
                rfd::FileDialog::new()
                    .set_title(language.t("Select project folder", "Projektordner auswählen"))
                    .set_directory(current)
                    .pick_folder(),
            )
        });
    }
    fn clean(&mut self) {
        let entries: Vec<_> = self.selected_entries().cloned().collect();
        self.selected.clear();
        let language = self.language;
        self.run(Task::Trash, move || {
            let mut errors = Vec::new();
            let mut moved = Vec::new();
            for e in entries {
                match e.trash(language) {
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
            Event::Picked(Some(path)) => {
                self.root = path.canonicalize().unwrap_or(path);
                self.reset_scope();
            }
            Event::Picked(None) => {}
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
    use tempfile::tempdir;

    #[test]
    fn startup_and_scope_changes_wait_for_start() {
        let dir = tempdir().unwrap();
        let mut app = App::new(&Context::default());
        assert!(app.task.is_none() && !app.has_results);
        app.config = dir.path().join("settings.json");
        app.handle(Event::Picked(Some(dir.path().to_owned())));
        assert_eq!(app.root, dir.path());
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
    fn stale_results_are_discarded_when_switching_folders() {
        let dir = tempdir().unwrap();
        let mut app = App::new(&Context::default());
        app.config = dir.path().join("settings.json");
        let p = Arc::new(Progress::default());
        let (tx, rx) = mpsc::channel();
        app.task = Some((Task::Scan(p.clone()), rx));
        tx.send(Event::Scanned(Report::default())).unwrap();
        app.cancel_scan();
        assert!(p.stop.load(Relaxed));
        assert!(tx.send(Event::Scanned(Report::default())).is_err());
        app.handle(Event::Picked(Some(dir.path().to_owned())));
        app.poll(&Context::default());
        assert!(app.task.is_none() && !app.has_results);
        assert_eq!(app.root, dir.path());
    }

    #[test]
    fn trash_updates_only_confirmed_paths_without_starting_a_scan() {
        let dir = tempdir().unwrap();
        let mut app = App::new(&Context::default());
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
