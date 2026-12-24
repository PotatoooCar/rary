//! Pure-Rust backend for the egui application.
//!
//! This is the logic that used to live behind Tauri's `#[tauri::command]` functions. It has
//! no dependency on Tauri, WebView2 or any browser engine — it calls `rid_core` directly.
//! UI events (progress, streaming results) are pushed onto a shared queue the UI drains
//! each frame, replacing Tauri's `app.emit(...)`.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use rid_core::inventory::{self, App, Inventory};
use rid_core::ops::{self, BatchInfo, Report};
use rid_core::procs::{self, Proc};
use rid_core::safety::Roots;
use rid_core::scan::{self, Leftover, Target};
use rid_core::{ai, facts, icons, installer, paths, rules, shell, startup, traced, uninstall};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type CmdResult<T = ()> = Result<T, String>;

fn err(e: impl ToString) -> String {
    e.to_string()
}

/// Events streamed from long-running backend jobs to the UI.
#[derive(Clone, Debug)]
pub enum Event {
    DirSize(String, u64),
    /// A toast / status message.
    Status(String),
}

/// Shared queue of events; the UI drains it each frame.
pub type EventQueue = Arc<Mutex<VecDeque<Event>>>;

#[derive(Default)]
pub struct Backend {
    /// The list as last shown. Removal works from this snapshot, because a program that has
    /// just been uninstalled is no longer in the registry but its leftovers still need its details.
    pub apps: Mutex<Vec<App>>,
    pub cancel: AtomicBool,
    /// The newest size-measuring pass; older ones stop when they see a newer number.
    pub sizing: AtomicU64,
    /// Streamed events for the UI.
    pub events: EventQueue,
}

impl Backend {
    pub fn new() -> Self {
        Self::default()
    }

    fn known(&self, ids: &[String]) -> CmdResult<Vec<App>> {
        let found: CmdResult<Vec<App>> = {
            let apps = self.apps.lock().map_err(err)?;
            ids.iter()
                .map(|id| apps.iter().find(|a| &a.id == id).cloned().ok_or_else(|| format!("unknown program: {id}")))
                .collect()
        };
        let mut found = found?;
        inventory::complete(&mut found);
        Ok(found)
    }

    /// Loads the installed-program list, merging in install recordings.
    pub fn list_apps(&self) -> CmdResult<Inventory> {
        inventory::warm_up();
        let mut inv = inventory::list();
        for record in traced::list() {
            match inv.apps.iter_mut().find(|a| a.id == record.app_id) {
                Some(app) => app.traced = true,
                None if record.app_id.starts_with("TRACE:") => {
                    inv.apps.push(App { id: record.app_id, name: record.name, traced: true, ..App::default() });
                }
                None => {}
            }
        }
        inv.apps.sort_by_cached_key(|a| a.name.to_lowercase());
        *self.apps.lock().map_err(err)? = inv.apps.clone();
        Ok(inv)
    }

    /// Install locations only Windows Installer's component table knows.
    pub fn msi_locations(&self) -> CmdResult<Vec<(String, String)>> {
        let mut apps: Vec<App> =
            self.apps.lock().map_err(err)?.iter().filter(|a| a.is_msi && a.install_location.is_empty()).cloned().collect();
        inventory::complete(&mut apps);
        let found: Vec<(String, String)> =
            apps.into_iter().filter(|a| !a.install_location.is_empty()).map(|a| (a.id, a.install_location)).collect();
        let mut shown = self.apps.lock().map_err(err)?;
        for (id, folder) in &found {
            if let Some(app) = shown.iter_mut().find(|a| &a.id == id && a.install_location.is_empty()) {
                app.install_location = folder.clone();
            }
        }
        Ok(found)
    }

    /// Measures folder sizes on several threads, streaming each result as a `DirSize` event.
    pub fn dir_sizes(&self, pass: u64, items: Vec<(String, String)>) {
        self.sizing.fetch_max(pass, Ordering::Relaxed);
        let next = AtomicUsize::new(0);
        let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
        let events = self.events.clone();
        let newest = &self.sizing;
        let next = &next;
        let items = &items;
        std::thread::scope(|s| {
            for _ in 0..workers {
                let events = events.clone();
                s.spawn(move || {
                    while let Some((id, folder)) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if newest.load(Ordering::Relaxed) > pass {
                            break;
                        }
                        let size = paths::dir_size_kb(Path::new(folder));
                        events.lock().unwrap().push_back(Event::DirSize(id.clone(), size));
                    }
                });
            }
        });
    }

    /// What this process was started for (Explorer context menu integration).
    pub fn launch_request(&self, args: &[String]) -> CmdResult<Option<Launch>> {
        Ok(match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            ["--uninstall-shortcut", shortcut] => {
                let apps = self.apps.lock().map_err(err)?;
                let owner = scan::owner_of_shortcut(Path::new(shortcut), &apps, &Roots::from_system());
                Some(Launch::Uninstall { app_id: owner.map(|a| a.id.clone()), shortcut: shortcut.into() })
            }
            ["--startup"] => Some(Launch::Startup),
            ["--store-apps"] => Some(Launch::StoreApps),
            _ => None,
        })
    }

    pub fn context_menu_enabled(&self) -> bool {
        shell::context_menu_enabled()
    }

    pub fn set_context_menu(&self, enabled: bool, trace_label: &str, uninstall_label: &str) -> CmdResult {
        let app = std::env::current_exe().map_err(err)?;
        shell::set_context_menu(enabled, &app, trace_label, uninstall_label).map_err(err)
    }

    pub fn open_folder(&self, path: &str) -> CmdResult {
        shell::open_folder(path).map_err(err)
    }

    /// 安装文件夹：优先注册表记录，缺失时从卸载命令里的 exe 路径推断。
    pub fn folder_of(&self, id: &str) -> CmdResult<Option<String>> {
        let app = self.known(&[id.to_owned()])?.remove(0);
        let mut path = app.install_location.clone();
        if path.is_empty() {
            let exe = rid_core::cmdline::exe_of(&app.uninstall_string).unwrap_or_default();
            if !exe.is_empty() {
                if let Some(parent) = std::path::Path::new(&exe).parent() {
                    path = parent.to_string_lossy().to_string();
                }
            }
        }
        Ok(if path.is_empty() { None } else { Some(path) })
    }

    pub fn open_url(&self, url: &str) -> CmdResult {
        shell::open_url(url).map_err(err)
    }

    pub fn open_registry(&self, key_path: &str) -> CmdResult {
        shell::open_registry(key_path).map_err(err)
    }

    pub fn system_tool(&self, name: &str) -> CmdResult {
        shell::system_tool(name).map_err(err)
    }

    pub fn clipboard_text(&self) -> String {
        shell::clipboard_text()
    }

    pub fn app_version(&self) -> &'static str {
        env!("CARGO_PKG_VERSION")
    }

    /// Asks the server's (or the user's own) model about a program / startup / leftover.
    pub fn ai_ask(&self, question: Question, lang: &str) -> CmdResult<ai::Answer> {
        let (feature, facts) = match &question {
            Question::Program { id } => ("program", facts::program(&self.known(std::slice::from_ref(id))?[0])),
            Question::Startup { title, command, exe, company, source, status } => {
                ("startup", facts::startup(title, command, exe, company, source, status))
            }
            Question::Leftover { app_id, target, evidence, size_kb, documents } => {
                let name = self.known(std::slice::from_ref(app_id))?.remove(0).name;
                let (item, kind) = match target {
                    Target::Dir { path } => (path.clone(), "dir"),
                    Target::File { path } => (path.clone(), "file"),
                    Target::RegKey { key } => (key.clone(), "registry key"),
                    Target::RegValue { key, name } => (format!("{key} -> {name}"), "registry value"),
                    Target::Service { name } => (name.clone(), "service"),
                };
                ("leftover", facts::leftover(&name, &item, kind, evidence, *size_kb, *documents))
            }
        };
        // The key is not in the preferences file (it lives in Credential Manager): fill it in here.
        let mut ai = load_prefs().get("ai").cloned().unwrap_or(Value::Null);
        if let Some(obj) = ai.as_object_mut() {
            obj.insert("key".into(), Value::String(rid_core::credentials::read_ai_key()));
        }
        let provider = serde_json::from_value::<ai::Provider>(ai).ok();
        ai::ask(rid_core::SERVER, provider.as_ref(), feature, lang, facts)
    }

    pub fn load_prefs(&self) -> Value {
        load_prefs()
    }

    pub fn save_prefs(&self, prefs: Value) -> CmdResult {
        save_prefs(prefs)
    }

    pub fn save_text_file(&self, path: &str, contents: &str) -> CmdResult {
        fs::write(path, contents).map_err(err)
    }

    /// 直接对给定的 App 运行卸载器（不依赖后端快照，避免 id 不一致导致 unknown program）。
    /// 当注册表卸载串为空时，尝试从安装目录里找一个 uninstall.exe 作为兜底。
    pub fn uninstall_app(&self, app: &App, modify: bool, quiet: bool) -> CmdResult<RunResult> {
        self.cancel.store(false, Ordering::Relaxed);
        let mut effective = app.clone();
        if effective.uninstall_string.trim().is_empty() {
            if let Some(dir) = self.folder_for(&effective) {
                let candidate = std::path::Path::new(&dir).join("uninstall.exe");
                if candidate.is_file() {
                    effective.uninstall_string = format!("\"{}\"", candidate.to_string_lossy());
                }
            }
        }
        if effective.uninstall_string.trim().is_empty() && !effective.id.starts_with("APPX:") {
            return Err(format!("{} has no uninstaller", effective.name));
        }
        let outcome = if modify { uninstall::modify(&effective, &self.cancel) } else { uninstall::uninstall(&effective, quiet, &self.cancel) }
            .map_err(|e| match e.raw_os_error() {
                Some(740) => "This uninstaller needs administrator rights. Start Rary as administrator.".into(),
                _ => err(e),
            })?;
        let still_installed = inventory::list().apps.iter().any(|a| a.id == app.id);
        Ok(RunResult { exit_code: outcome.exit_code, cancelled: outcome.cancelled, still_installed })
    }

    /// 从 App 推断安装目录（install_location 为空时看卸载串的 exe 父目录）。
    fn folder_for(&self, app: &App) -> Option<String> {
        if !app.install_location.is_empty() {
            return Some(app.install_location.clone());
        }
        let exe = rid_core::cmdline::exe_of(&app.uninstall_string)?;
        std::path::Path::new(exe).parent().map(|p| p.to_string_lossy().to_string())
    }

    pub fn uninstall_cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn quiet_support(&self, ids: &[String]) -> CmdResult<Vec<bool>> {
        Ok(self.known(ids)?.iter().map(|a| uninstall::quiet_command(a).is_some()).collect())
    }

    pub fn installer_of(&self, id: &str) -> CmdResult<Option<installer::Description>> {
        let app = self.known(&[id.to_owned()])?.remove(0);
        Ok(installer::of_program(&app.uninstall_string, app.is_msi))
    }

    pub fn installer_hint(&self, path: &str) -> installer::Description {
        installer::describe_file(path)
    }

    /// Scans the leftovers the removal of `ids` would clean (App 列表直接传入，不查快照)。
    pub fn scan_apps(&self, app_list: &[App]) -> CmdResult<Vec<Found>> {
        let apps = app_list.to_vec();
        let installed = inventory::list_full().apps;
        let roots = Roots::from_system();
        let removing: Vec<&str> = apps.iter().map(|a| a.id.as_str()).collect();
        let others = scan::other_program_dirs(&removing, &installed);
        let mut found: Vec<Found> = Vec::new();
        for app in &apps {
            let recorded = traced::load(&app.id).map(|r| scan::traced(&r.items, &roots, &others)).unwrap_or_default();
            let searched = if app.id.starts_with("TRACE:") { Vec::new() } else { scan::scan(app, &installed, &roots) };
            let ordinary = !["TRACE:", "SCOOP:", "CHOCO:"].iter().any(|p| app.id.starts_with(p));
            let nominated = if ordinary { rules::leftovers(&rules::fetch(rid_core::SERVER, app), &roots, &others) } else { Vec::new() };
            for leftover in recorded.into_iter().chain(searched).chain(nominated) {
                if !found.iter().any(|f| scan::covered_by(&leftover.target, &f.leftover.target)) {
                    found.push(Found { app_id: app.id.clone(), leftover });
                }
            }
        }
        Ok(found)
    }

    pub fn processes(&self, ids: &[String]) -> CmdResult<Vec<Proc>> {
        let installed = inventory::list_full().apps;
        let roots = Roots::from_system();
        Ok(self
            .known(ids)?
            .iter()
            .filter_map(|app| scan::program_folder(app, &installed, &roots))
            .flat_map(|dir| procs::running_in(&dir))
            .collect())
    }

    pub fn kill_processes(&self, ids: &[String], pids: &[u32]) -> CmdResult<Vec<String>> {
        let installed = inventory::list_full().apps;
        let roots = Roots::from_system();
        let dirs: Vec<_> =
            self.known(ids)?.iter().filter_map(|app| scan::program_folder(app, &installed, &roots)).collect();
        Ok(pids
            .iter()
            .filter_map(|&pid| {
                let results: Vec<_> = dirs.iter().map(|dir| procs::kill(pid, dir)).collect();
                if results.iter().any(Result::is_ok) { None } else { Some(format!("{pid}: could not be terminated")) }
            })
            .collect())
    }

    fn recorded_keys(ids: &[String]) -> Vec<String> {
        ids.iter()
            .filter_map(|id| traced::load(id))
            .flat_map(|r| r.items)
            .filter_map(|item| match item {
                Target::RegKey { key } => Some(key),
                _ => None,
            })
            .collect()
    }

    fn remove(&self, label: &str, ids: &[String], apps: &[App], targets: &[Target]) -> CmdResult<Report> {
        let installed = inventory::list_full().apps;
        let removing: Vec<&str> = ids.iter().map(String::as_str).collect();
        let others = scan::other_program_dirs(&removing, &installed);
        let mut keys = Self::recorded_keys(ids);
        keys.extend(apps.iter().flat_map(|a| rules::keys(&rules::cached(a))));
        let report = ops::remove(label, targets, &Roots::from_system(), &others, &keys).map_err(err)?;
        let still_installed = inventory::list().apps;
        for id in ids.iter().filter(|id| !still_installed.iter().any(|a| &a.id == *id)) {
            let _ = traced::forget(id);
        }
        Ok(report)
    }

    /// 删除扫描到的残留目标。App 列表由调用方直接传入（允许部分/全部缺失——
    /// 程序可能已卸载出列表，如已卸载的 APPX，规则键这时会跳过，targets 本身已明确）。
    pub fn remove_leftovers(&self, label: &str, targets: &[Target], permanent: bool, apps: &[App]) -> CmdResult<Report> {
        let ids: Vec<String> = apps.iter().map(|a| a.id.clone()).collect();
        let mut report = self.remove(label, &ids, apps, targets)?;
        if permanent && report.pending_reboot.is_empty() && let Some(batch) = report.batch.take() {
            match ops::purge(&batch) {
                Ok(at_restart) => report.pending_reboot = at_restart,
                Err(_) => report.batch = Some(batch),
            }
        }
        Ok(report)
    }

    pub fn remove_entries(&self, label: &str, ids: &[String]) -> CmdResult<Report> {
        let targets: Vec<Target> = self
            .known(ids)?
            .iter()
            .filter(|a| !a.reg_path.is_empty())
            .map(|a| Target::RegKey { key: a.reg_path.clone() })
            .collect();
        self.remove(label, ids, &[], &targets)
    }

    pub fn quarantine_list(&self) -> Vec<BatchInfo> {
        ops::list()
    }

    pub fn quarantine_restore(&self, id: &str) -> CmdResult<Vec<String>> {
        ops::restore(id).map_err(err)
    }

    pub fn quarantine_purge(&self, id: &str) -> CmdResult<Vec<String>> {
        ops::purge(id).map_err(err)
    }

    pub fn quarantine_purge_old(&self, days: u64) -> usize {
        ops::purge_older_than(days)
    }

    pub fn startup_list(&self) -> CmdResult<Vec<startup::Item>> {
        let mut items = startup::list(&Roots::from_system());
        let apps = self.apps.lock().map_err(err)?;
        for item in items.iter_mut().filter(|i| i.source == startup::Source::StoreApp) {
            let family = item.name.split('\\').next().unwrap_or_default();
            let Some((name, publisher_id)) = family.rsplit_once('_') else { continue };
            let full_name = |a: &App| a.id.strip_prefix("APPX:").map(str::to_owned);
            if let Some(app) = apps.iter().find(|a| {
                full_name(a).is_some_and(|f| f.starts_with(&format!("{name}_")) && f.ends_with(&format!("_{publisher_id}")))
            }) {
                item.title = app.name.clone();
                item.exe = app.icon.clone();
                item.company = app.publisher.clone();
            }
        }
        Ok(items)
    }

    pub fn startup_set_enabled(&self, source: startup::Source, name: &str, enabled: bool) -> CmdResult {
        startup::set_enabled(source, name, enabled, &Roots::from_system()).map_err(err)
    }

    pub fn startup_delete(&self, source: startup::Source, name: &str) -> CmdResult {
        startup::delete(source, name, &Roots::from_system()).map_err(err)
    }

    pub fn startup_add(&self, to: startup::AddTo, name: &str, exe: &str, arguments: &str) -> CmdResult {
        startup::add(to, name, exe, arguments, &Roots::from_system()).map_err(err)
    }

    /// Decodes an icon source into PNG bytes (replaces the `icon://` protocol).
    pub fn icon_png(source: &str) -> Option<Vec<u8>> {
        icons::png(source)
    }
}

// ---- Free functions for prefs (no state needed) ----

pub fn load_prefs() -> Value {
    fs::read_to_string(paths::data_dir().join("preferences.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null)
}

pub fn save_prefs(prefs: Value) -> CmdResult {
    let dir = paths::data_dir();
    fs::create_dir_all(&dir).map_err(err)?;
    fs::write(dir.join("preferences.json"), serde_json::to_vec_pretty(&prefs).map_err(err)?).map_err(err)
}

/// Whether the preferences file exists: false means this is the first run.
pub fn prefs_file_exists() -> bool {
    paths::data_dir().join("preferences.json").exists()
}

/// The installed-program list as saved at the last successful load, shown while the
/// fresh one is being read (the full list takes seconds).
pub fn cached_list() -> Option<Inventory> {
    let bytes = fs::read(paths::data_dir().join("list-cache.json")).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn save_cache(inv: &Inventory) {
    let dir = paths::data_dir();
    if fs::create_dir_all(&dir).is_ok() && let Ok(json) = serde_json::to_vec(inv) {
        let _ = fs::write(dir.join("list-cache.json"), json);
    }
}

// ---- Data types shared with the UI ----

#[derive(Serialize, Clone)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Launch {
    Uninstall { app_id: Option<String>, shortcut: String },
    Startup,
    StoreApps,
}

#[derive(Deserialize)]
#[serde(tag = "feature", rename_all = "snake_case")]
pub enum Question {
    Program { id: String },
    Startup { title: String, command: String, exe: String, company: String, source: String, status: String },
    Leftover { app_id: String, target: Target, evidence: String, size_kb: u64, documents: u32 },
}

#[derive(Serialize)]
pub struct RunResult {
    pub exit_code: u32,
    pub cancelled: bool,
    pub still_installed: bool,
}

#[derive(Serialize, Clone)]
pub struct Found {
    pub app_id: String,
    #[serde(flatten)]
    pub leftover: Leftover,
}

/// Window placement, persisted across runs (replaces tauri window state).
#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct WindowPlace {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

pub fn saved_place() -> Option<WindowPlace> {
    serde_json::from_slice(&fs::read(paths::data_dir().join("window.json")).ok()?).ok()
}

pub fn save_place(place: WindowPlace) {
    if let Ok(json) = serde_json::to_vec(&place) {
        let _ = fs::create_dir_all(paths::data_dir()).and_then(|()| fs::write(paths::data_dir().join("window.json"), json));
    }
}

/// Path to the data directory (re-exported for the UI).
pub fn data_dir() -> PathBuf {
    paths::data_dir()
}
