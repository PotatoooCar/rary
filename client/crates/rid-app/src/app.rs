//! The main egui application: navigation shell + view routing + event handling.
//! Layout mirrors the original Vue app: sidebar (brand / program categories / tools),
//! a header row with the current title and search, and a status bar.

use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use eframe::egui;
use egui::{ColorImage, Context, TextureHandle, Ui};
use rid_core::inventory::Category;

use crate::backend::{Backend, CmdResult, Event};
use crate::i18n::{self, Lang};
use crate::views::{history, prefs, programs, startup, wizard, View};

/// Messages sent from background worker threads back to the UI thread.
pub enum JobMsg {
    ListApps(CmdResult<rid_core::inventory::Inventory>),
    MsiLocations,
    Scan(rid_core::inventory::Inventory, CmdResult<Vec<crate::backend::Found>>),
    Uninstall(CmdResult<crate::backend::RunResult>),
    StartupList(CmdResult<Vec<rid_core::startup::Item>>),
    AiAsk(CmdResult<rid_core::ai::Answer>),
    QuarantineList(Vec<rid_core::ops::BatchInfo>),
    /// 向导的残留删除完成。
    RemoveDone(CmdResult<rid_core::ops::Report>),
}

/// One icon source's decode progress: still working, loaded, or failed (the decoder
/// found nothing usable — shown as a placeholder instead of a spinner forever).
pub enum IconState {
    Loading,
    Ok(TextureHandle),
    Failed,
}

pub struct RidApp {
    /// Shared with the worker threads: the snapshot of the shown list lives here, so
    /// jobs like "ask AI" or "uninstall" can resolve the programs they act on.
    pub backend: Arc<Backend>,
    pub view: View,
    /// The program-list category currently shown (Apps / System / Hidden / Store / Packages).
    pub category: Category,
    pub lang: Lang,
    pub dark: bool,
    pub search: String,
    pub status: String,
    pub sidebar_open: bool,
    pub details_open: bool,
    pub job_rx: Receiver<JobMsg>,
    pub job_tx: Sender<JobMsg>,
    /// Loaded icon textures, keyed by icon source.
    pub icons: HashMap<String, IconState>,
    /// Results of icon decodes done on the worker thread: (source, png bytes or none).
    icon_done_rx: Receiver<(String, Option<Vec<u8>>)>,
    icon_work_tx: Sender<String>,
    pub maximized: bool,
    /// True before the user answered the first-run questions (language, theme).
    pub first_run: bool,

    // Shared UI state for views.
    pub programs: programs::ProgramsView,
    pub startup: startup::StartupView,
    pub history: history::HistoryView,
    pub prefs: prefs::PrefsView,
    pub wizard: wizard::WizardView,

    /// 卸载器线程仍在运行（此时禁止关掉向导，避免清理残留流程丢失）。
    pub uninstall_in_flight: bool,
    pub show_ai: bool,
    pub show_prefs: bool,
    pub show_history: bool,
    pub show_about: bool,
    pub ai_answer: Option<rid_core::ai::Answer>,
    pub ai_error: Option<String>,
    /// The Rary mark, shown in the sidebar brand row.
    pub logo: Option<TextureHandle>,
}

impl RidApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let prefs = crate::backend::load_prefs();
        let lang = i18n::lang_from_prefs(&prefs);
        let dark = match prefs.get("theme").and_then(serde_json::Value::as_str) {
            Some("dark") => true,
            Some("light") => false,
            _ => true,
        };
        let (job_tx, job_rx) = channel();
        let (icon_work_tx, icon_work_rx) = channel::<String>();
        let (icon_done_tx, icon_done_rx) = channel();

        configure_fonts(&cc.egui_ctx);

        // One persistent worker decodes icons off the UI thread: extracting an exe icon
        // walks folders and reads files, which must never block a frame.
        std::thread::spawn(move || {
            while let Ok(source) = icon_work_rx.recv() {
                let png = Backend::icon_png(&source);
                if icon_done_tx.send((source, png)).is_err() {
                    break;
                }
            }
        });

        let mut app = Self {
            backend: Arc::new(Backend::new()),
            view: View::Programs,
            category: Category::default(),
            lang,
            dark,
            search: String::new(),
            status: i18n::tr(lang, "Loading"),
            sidebar_open: true,
            details_open: true,
            job_rx,
            job_tx,
            icons: HashMap::new(),
            icon_done_rx,
            icon_work_tx,
            maximized: false,
            first_run: !crate::backend::prefs_file_exists(),
            programs: programs::ProgramsView::default(),
            startup: startup::StartupView::default(),
            history: history::HistoryView::default(),
            prefs: prefs::PrefsView::new(&prefs),
            wizard: wizard::WizardView::default(),
            uninstall_in_flight: false,
            show_ai: false,
            show_prefs: false,
            show_history: false,
            show_about: false,
            ai_answer: None,
            ai_error: None,
            logo: None,
        };
        app.logo = load_logo(&cc.egui_ctx);
        app.load_list();
        app
    }

    /// Translate a key into the active language.
    pub fn t(&self, key: &str) -> String {
        i18n::tr(self.lang, key)
    }

    pub fn load_list(&mut self) {
        self.status = self.t("Loading");
        // The list saved at the last run shows right away; the fresh load replaces it.
        if let Some(cached) = crate::backend::cached_list() {
            // 同步后端快照：缓存里的程序必须能立刻被卸载/AI 等操作找到。
            if let Ok(mut apps) = self.backend.apps.lock() {
                *apps = cached.apps.clone();
            }
            self.programs.set_apps(cached);
            self.status = self.t("Programs loaded (cached)");
        }
        let tx = self.job_tx.clone();
        let backend = self.backend.clone();
        std::thread::spawn(move || {
            let result = backend.list_apps();
            let _ = tx.send(JobMsg::ListApps(result));
        });
    }

    fn on_list_apps(&mut self, result: CmdResult<rid_core::inventory::Inventory>) {
        match result {
            Ok(inv) => {
                crate::backend::save_cache(&inv);
                self.programs.set_apps(inv);
                self.status = self.t("Programs loaded");
                let tx = self.job_tx.clone();
                let backend = self.backend.clone();
                std::thread::spawn(move || {
                    let _ = backend.msi_locations();
                    let _ = tx.send(JobMsg::MsiLocations);
                });
            }
            Err(e) => self.status = format!("{}: {}", self.t("Failed"), e),
        }
    }

    /// Drain backend events and job messages each frame.
    pub fn pump(&mut self) {
        let events: Vec<Event> = {
            let mut q = self.backend.events.lock().unwrap();
            q.drain(..).collect()
        };
        for ev in events {
            match ev {
                Event::DirSize(id, size) => self.programs.set_size(&id, size),
                Event::Status(s) => self.status = s,
            }
        }

        while let Ok(msg) = self.job_rx.try_recv() {
            match msg {
                JobMsg::ListApps(r) => self.on_list_apps(r),
                JobMsg::MsiLocations => {
                    if let Ok(apps) = self.backend.apps.lock() {
                        self.programs.refresh_from(&apps);
                    }
                }
                JobMsg::Scan(inv, r) => {
                    self.wizard.on_scan(inv, r);
                    // 扫描结果回来：若向导被误关，自动弹回让用户审查/删除残留。
                    self.wizard.active = true;
                }
                JobMsg::Uninstall(r) => {
                    self.uninstall_in_flight = false;
                    let ok = r.is_ok();
                    self.wizard.on_uninstall(r);
                    // 卸载改变了已装程序列表：刷新一次。
                    self.load_list();
                    // 卸载器结束：把向导弹回（防止误关后无法继续清理残留）。
                    self.wizard.active = true;
                    // 只有卸载器真的运行成功，才扫描残留；失败时留在向导里显示错误。
                    if ok {
                        let ids = self.wizard.ids.clone();
                        self.start_scan(&ids);
                    }
                }
                JobMsg::StartupList(r) => self.startup.on_list(r),
                JobMsg::AiAsk(r) => match r {
                    Ok(a) => self.ai_answer = Some(a),
                    Err(e) => self.ai_error = Some(e),
                },
                JobMsg::QuarantineList(list) => self.history.set_batches(list),
                JobMsg::RemoveDone(r) => {
                    let ok = r.is_ok();
                    self.wizard.on_remove_done(r);
                    self.wizard.active = true; // 显示删除结果 / 错误
                    if ok { self.status = self.t("Done"); }
                },
            }
        }
    }

    /// Collect icon decodes finished on the worker thread and upload them as textures.
    pub fn pump_icons(&mut self, ctx: &Context) {
        while let Ok((source, png)) = self.icon_done_rx.try_recv() {
            let state = png.and_then(|bytes| {
                let image = image::load_from_memory(&bytes).ok()?.to_rgba8();
                let (w, h) = image.dimensions();
                let pixels: Vec<u8> = image.into_raw();
                Some(ctx.load_texture(
                    source.clone(),
                    ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &pixels),
                    egui::TextureOptions::LINEAR,
                ))
            });
            self.icons.insert(source, state.map_or(IconState::Failed, IconState::Ok));
        }
    }

    pub fn icon(&self, source: &str) -> Option<&TextureHandle> {
        match self.icons.get(source) {
            Some(IconState::Ok(tex)) => Some(tex),
            _ => None,
        }
    }

    /// Whether the icon is still being decoded (a spinner, briefly).
    pub fn icon_loading(&self, source: &str) -> bool {
        matches!(self.icons.get(source), Some(IconState::Loading))
    }

    /// Whether decoding already failed (show a placeholder, not a spinner).
    pub fn icon_failed(&self, source: &str) -> bool {
        matches!(self.icons.get(source), Some(IconState::Failed))
    }

    /// Queue an icon source for decoding on the worker thread.
    pub fn request_icon(&mut self, source: &str) {
        if source.is_empty() || self.icons.contains_key(source) {
            return;
        }
        // A placeholder marks the source as requested; the worker fills it in later.
        self.icons.insert(source.to_string(), IconState::Loading);
        let _ = self.icon_work_tx.send(source.to_string());
    }

    /// The title shown in the header, like the original `title` computed property.
    fn title(&self) -> String {
        match self.view {
            View::Startup => self.t("Startup"),
            View::Programs => self.t(match self.category {
                Category::Apps => "Programs",
                Category::Hidden => "Hidden",
                _ => "Store apps",
            }),
        }
    }

    /// Count of programs in one category, shown as the sidebar badge.
    fn count(&self, category: Category) -> usize {
        self.programs.inv.apps.iter().filter(|a| a.category == category).count()
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let lang = self.lang;
        let t = move |key: &str| i18n::tr(lang, key);
        let expanded = self.sidebar_open;

        ui.add_space(8.0);

        // Program categories.
        if expanded {
            ui.label(egui::RichText::new(t("Programs")).small().weak());
        }
        let categories: [(Category, crate::icons::Icon, &str); 3] = [
            (Category::Apps, crate::icons::Icon::Apps, "Programs"),
            (Category::Hidden, crate::icons::Icon::Hidden, "Hidden"),
            (Category::Store, crate::icons::Icon::Store, "Store apps"),
        ];
        for (category, glyph, label) in categories {
            let selected = self.view == View::Programs && self.category == category;
            let count = self.count(category);
            if crate::icons::nav_row(ui, glyph, &t(label), count, selected, expanded).clicked() {
                self.view = View::Programs;
                self.category = category;
            }
        }
        ui.add_space(8.0);

        // Tools.
        if expanded {
            ui.label(egui::RichText::new(t("Tools")).small().weak());
        }
        if crate::icons::nav_row(ui, crate::icons::Icon::Startup, &t("Startup"), 0, self.view == View::Startup, expanded).clicked() {
            self.view = View::Startup;
            self.on_view_enter(View::Startup);
        }
        // Quarantine opens as a dialog.
        if crate::icons::nav_row(ui, crate::icons::Icon::Quarantine, &t("Quarantine"), 0, self.show_history, expanded).clicked() {
            self.show_history = true;
            let backend = self.backend.clone();
            let tx = self.job_tx.clone();
            std::thread::spawn(move || {
                let list = backend.quarantine_list();
                let _ = tx.send(JobMsg::QuarantineList(list));
            });
        }

        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
            ui.add_space(4.0);
            if crate::icons::nav_row(ui, crate::icons::Icon::Prefs, &t("Settings"), 0, self.show_prefs, expanded).clicked() {
                self.show_prefs = true;
            }
        });
    }

    fn on_view_enter(&mut self, view: View) {
        let tx = self.job_tx.clone();
        let backend = self.backend.clone();
        match view {
            // The list is loaded once at startup. The header refresh button re-scans it;
            // switching tabs must not trigger a slow full-system scan.
            View::Programs => {
                if self.programs.inv.apps.is_empty() {
                    self.load_list();
                }
            }
            View::Startup => {
                std::thread::spawn(move || {
                    let r = backend.startup_list();
                    let _ = tx.send(JobMsg::StartupList(r));
                });
            }
        }
    }

    /// Trigger leftover scan for the selected programs (used by the wizard).
    pub fn start_scan(&mut self, ids: &[String]) {
        let (inv, apps): (rid_core::inventory::Inventory, Vec<rid_core::inventory::App>) = {
            let pv = &self.programs;
            (
                rid_core::inventory::Inventory { apps: pv.inv.apps.clone(), warnings: pv.inv.warnings.clone() },
                pv.inv.apps.iter().filter(|a| ids.contains(&a.id)).cloned().collect(),
            )
        };
        let tx = self.job_tx.clone();
        let backend = self.backend.clone();
        std::thread::spawn(move || {
            let result = backend.scan_apps(&apps);
            let _ = tx.send(JobMsg::Scan(inv, result));
        });
    }
}

impl eframe::App for RidApp {
    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.pump();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.set_theme(if self.dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
        self.pump_icons(&ctx);

        let lang = self.lang;
        let t = move |key: &str| i18n::tr(lang, key);

        let panel_fill = if self.dark {
            egui::Color32::from_rgb(0x1f, 0x21, 0x26)
        } else {
            egui::Color32::from_rgb(0xee, 0xef, 0xf2)
        };

        // ── 左侧边栏：根 ui 上的 Panel ──
        {
            let panel = if self.sidebar_open {
                egui::Panel::left("sidebar")
                    .resizable(true)
                    .default_size(170.0)
                    .frame(egui::Frame::new().fill(panel_fill))
            } else {
                egui::Panel::left("sidebar")
                    .exact_size(52.0)
                    .frame(egui::Frame::new().fill(panel_fill))
            };
            panel.show(ui, |ui| {
                ui.painter().rect_filled(ui.max_rect(), 0.0, panel_fill);
                self.sidebar(ui);
            });
        }

        // ── 右侧详情：同样在根 ui 上（与左侧平级，这才是实心的关键） ──
        // 空间不足（表格要留出显示路径等长文本的宽度）时自动隐藏，窗口变宽自动回来。
        if self.view == View::Programs && self.details_open && ui.available_rect_before_wrap().width() >= 640.0 {
            let detail_fill = if self.dark {
                egui::Color32::from_rgb(0x28, 0x2a, 0x30)
            } else {
                egui::Color32::from_rgb(0xf7, 0xf8, 0xfa)
            };
            egui::Panel::right("programs_detail")
                .resizable(true)
                .default_size(240.0)
                .min_size(80.0)
                .frame(egui::Frame::new().fill(detail_fill))
                .show(ui, |ui| {
                    ui.painter().rect_filled(ui.max_rect(), 0.0, detail_fill);
                    crate::views::programs::detail_ui(self, ui);
                });
        }

        // ── 状态栏 ──
        {
            egui::Panel::bottom("statusbar")
                .frame(egui::Frame::new().fill(panel_fill))
                .show(ui, |ui| {
                    ui.painter().rect_filled(ui.max_rect(), 0.0, panel_fill);
                    ui.horizontal(|ui| {
                        match self.view {
                            View::Programs => {
                                let total = self.programs.inv.apps.len();
                                let total_kb: u64 = self.programs.sizes.values().sum::<u64>()
                                    + self.programs.inv.apps.iter().map(|a| a.size_kb.unwrap_or(0)).sum::<u64>();
                                ui.label(format!("{} · {}", total, fmt_total(total_kb)));
                                let warnings = self.programs.inv.warnings.len();
                                if warnings > 0 {
                                    ui.label(egui::RichText::new(format!("⚠ {warnings}")).weak());
                                }
                            }
                            View::Startup => {
                                let total = self.startup.items.len();
                                ui.label(format!("{total}"));
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            // 卸载流程被误关时，右下角提供“恢复”按钮重新打开向导。
                            if !self.wizard.active && (self.uninstall_in_flight || self.wizard.has_work()) {
                                if ui.button(t("Resume")).clicked() {
                                    self.wizard.active = true;
                                }
                            }
                            ui.label(egui::RichText::new(&self.status).weak());
                        });
                    });
                });
        }

        // ── 中央区域：header + 主内容（没有任何淡入动画） ──
        let central_fill = if self.dark {
            egui::Color32::from_rgb(0x1b, 0x1d, 0x21)
        } else {
            egui::Color32::from_rgb(0xfa, 0xfb, 0xfc)
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(central_fill))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // 标题旁边：左侧边栏开关
                    let left_tip = if self.sidebar_open { "Collapse sidebar" } else { "Expand sidebar" };
                    if crate::icons::icon_button(ui, crate::icons::Icon::Details, left_tip).clicked() {
                        self.sidebar_open = !self.sidebar_open;
                    }
                    ui.heading(self.title());

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // 刷新按钮旁边：右侧详情开关（只有一个，不要在详情面板里再加）
                        if self.view == View::Programs {
                            let right_tip = if self.details_open { "Hide details" } else { "Show details" };
                            if crate::icons::icon_button(ui, crate::icons::Icon::Details, right_tip).clicked() {
                                self.details_open = !self.details_open;
                            }
                            ui.add(
                                egui::TextEdit::singleline(&mut self.search)
                                    .hint_text(t("Search programs"))
                                    .desired_width(200.0),
                            );
                        }
                        if crate::icons::icon_button(ui, crate::icons::Icon::Refresh, "Refresh (F5)").clicked() {
                            match self.view {
                                View::Programs => self.load_list(),
                                View::Startup => {
                                    let backend = self.backend.clone();
                                    let tx = self.job_tx.clone();
                                    std::thread::spawn(move || {
                                        let r = backend.startup_list();
                                        let _ = tx.send(JobMsg::StartupList(r));
                                    });
                                }
                            }
                        }
                    });
                });
                ui.separator();

                match self.view {
                    View::Programs => programs::ui(self, ui),
                    View::Startup => startup::ui(self, ui),
                }
            });

        // Dialog overlays — all centred.
        if self.show_ai {
            self.ai_dialog(&ctx);
        }
        if self.wizard.active {
            let locked = self.uninstall_in_flight || self.wizard.is_busy();
            let resp = crate::app::modal("wizard", true).show(&ctx, |ui| {
                ui.heading(self.t("Uninstall"));
                if locked {
                    // 正在卸载/扫描/删除：提示勿关闭，避免中断清理。
                    ui.label(egui::RichText::new(self.t("Do not close while uninstalling")).weak().small());
                }
                crate::views::wizard::ui(self, ui);
            });
            // 卸载进行中不允许点遮罩 / Esc 关闭向导。
            if resp.should_close() && !locked {
                self.wizard.active = false;
                self.load_list();
            }
        }
        if self.show_prefs {
            let resp = crate::app::modal("prefs", true).show(&ctx, |ui| {
                crate::views::prefs::ui(self, ui);
            });
            if resp.should_close() { self.show_prefs = false; }
        }
        if self.show_history {
            let resp = crate::app::modal("history", true).show(&ctx, |ui| {
                crate::views::history::ui(self, ui);
            });
            if resp.should_close() { self.show_history = false; }
        }
        if self.show_about {
            let resp = crate::app::modal("about", true).show(&ctx, |ui| {
                ui.heading(self.t("About"));
                ui.label(format!("Rary {}", self.backend.app_version()));
                ui.label("A pure-Rust program manager — no WebView2, no browser engine.");
                ui.label("MIT licensed. https://github.com/PotatoooCar/rary");
            });
            if resp.should_close() { self.show_about = false; }
        }
        if self.first_run {
            self.first_run_dialog(&ctx);
        }
    }
}

/// 居中普通窗口（用于弹窗内部的二次确认框）。
pub fn centered_window(title: impl Into<egui::WidgetText>) -> egui::Window<'static> {
    egui::Window::new(title)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
}

/// 带遮罩的模态框：背景变暗、不接受点击、Esc 关闭。
pub fn modal(id: &str, dim: bool) -> egui::Modal {
    let mut m = egui::Modal::new(egui::Id::new(id));
    if dim {
        m = m.backdrop_color(egui::Color32::from_black_alpha(120));
    } else {
        m = m.backdrop_color(egui::Color32::TRANSPARENT);
    }
    m
}

/// 带初始宽度的模态框，避免内容把弹窗撑得过窄或超出屏幕。
pub fn modal_sized(id: &str, dim: bool, width: f32) -> egui::Modal {
    let mut m = modal(id, dim);
    let area = egui::Area::new(egui::Id::new(id))
        .kind(egui::UiKind::Modal)
        .sense(egui::Sense::hover())
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .order(egui::Order::Foreground)
        .interactable(true)
        .default_width(width)
        .constrain(true);
    m = m.area(area);
    m
}

/// The last-normal window placement (kept for reference; unused).

impl RidApp {
    fn ai_dialog(&mut self, ctx: &Context) {
        let mut close_requested = false;
        let fill = if self.dark {
            egui::Color32::from_rgb(0x28, 0x2a, 0x30)
        } else {
            egui::Color32::from_rgb(0xf7, 0xf8, 0xfa)
        };
        let viewport = ctx.viewport_rect();
        // 内容按视口宽度自适应，既不会太窄也不会超出屏幕。
        let width = (viewport.width() - 80.0).clamp(360.0, 680.0);
        let max_h = (viewport.height() - 80.0).max(200.0);
        let resp = crate::app::modal_sized("ai", true, width).show(ctx, |ui| {
            // Area 每帧按内容收缩，必须给内容设最小宽度才能真正撑开弹窗。
            ui.set_min_width(width);
            ui.heading(self.t("Ask AI"));
            ui.separator();
            let mut close = false;
            egui::ScrollArea::vertical()
                .max_height(max_h)
                .show(ui, |ui| {
                    if let Some(answer) = &self.ai_answer {
                        ui.horizontal(|ui| {
                            ui.label(&answer.verdict);
                            ui.label(&answer.confidence);
                        });
                        ui.label(&answer.summary);
                        ui.separator();
                        for point in &answer.points {
                            ui.label(format!("• {point}"));
                        }
                    } else if let Some(e) = &self.ai_error {
                        ui.colored_label(egui::Color32::RED, e);
                    } else {
                        ui.label(self.t("Loading"));
                    }
                });
            ui.separator();
            if ui.button(self.t("Close")).clicked() {
                close = true;
            }
            close_requested = close;
        });
        self.show_ai = !close_requested && !resp.should_close();
    }
}

impl RidApp {
    /// Asked once, before anything else: the language and the theme, saved immediately.
    fn first_run_dialog(&mut self, ctx: &Context) {
        let fill = if self.dark {
            egui::Color32::from_rgb(0x28, 0x2a, 0x30)
        } else {
            egui::Color32::from_rgb(0xf7, 0xf8, 0xfa)
        };
        crate::app::modal("first_run", true).show(ctx, |ui| {
            ui.heading(self.t("Welcome"));
                let lang = self.lang;
                let t = move |key: &str| i18n::tr(lang, key);

                ui.label(t("Choose your language"));
                egui::ComboBox::from_id_salt("first_run_lang")
                    .selected_text(Lang::from_str(&self.prefs.language).name())
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        for l in [Lang::En, Lang::Zh, Lang::Pt, Lang::Es, Lang::Ru] {
                            if ui.selectable_value(&mut self.prefs.language, l.code().to_string(), l.name()).clicked() {
                                self.lang = l;
                            }
                        }
                    });
                // 兜底：保证界面语言始终与 prefs.language 一致（与设置页行为相同）。
                self.lang = Lang::from_str(&self.prefs.language);
                ui.add_space(8.0);

                ui.label(t("Choose a theme"));
                ui.horizontal(|ui| {
                    if ui.selectable_label(self.prefs.theme == "dark", t("Dark")).clicked() {
                        self.prefs.theme = "dark".into();
                        self.dark = true;
                    }
                    if ui.selectable_label(self.prefs.theme == "light", t("Light")).clicked() {
                        self.prefs.theme = "light".into();
                        self.dark = false;
                    }
                });
                ui.add_space(8.0);

                if ui.button(t("Get started")).clicked() {
                    let _ = crate::backend::save_prefs(self.prefs.to_json());
                    self.first_run = false;
                }
            });
    }
}

fn fmt_total(kb: u64) -> String {
    if kb >= 1024 * 1024 {
        format!("{:.1} GB", kb as f64 / (1024.0 * 1024.0))
    } else if kb >= 1024 {
        format!("{:.1} MB", kb as f64 / 1024.0)
    } else {
        format!("{kb} KB")
    }
}

/// Configure fonts so CJK text renders. The CJK font goes LAST: egui tries fonts in
/// order and picks the first one holding the glyph, so the built-in fonts keep drawing
/// the icon glyphs and Latin text, and the CJK font only fills in what they lack.
fn configure_fonts(ctx: &Context) {
    let mut fonts = egui::FontDefinitions::default();
    let candidates = [
        "C:/Windows/Fonts/msyh.ttc",
        "C:/Windows/Fonts/msyhbd.ttc",
        "C:/Windows/Fonts/simsun.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert("cjk".to_owned(), egui::FontData::from_owned(bytes).into());
            fonts.families.entry(egui::FontFamily::Proportional).or_default().push("cjk".to_owned());
            fonts.families.entry(egui::FontFamily::Monospace).or_default().push("cjk".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

/// Loads the Rary mark for the sidebar brand row.
fn load_logo(ctx: &Context) -> Option<TextureHandle> {
    let bytes = include_bytes!("../icons/128x128.png");
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = image.dimensions();
    let pixels: Vec<u8> = image.into_raw();
    Some(ctx.load_texture(
        "rid_logo",
        ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &pixels),
        egui::TextureOptions::LINEAR,
    ))
}

/// The app icon for the window / taskbar.
pub fn window_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../icons/128x128.png");
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = image.dimensions();
    Some(egui::IconData { width: w, height: h, rgba: image.into_raw() })
}
