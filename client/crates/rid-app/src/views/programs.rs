//! Installed-programs view: searchable table + detail sidebar + uninstall actions.

use eframe::egui;
use egui::Ui;
use egui_extras::{Column, TableBuilder};
use rid_core::inventory::{App, Inventory};

use crate::app::{JobMsg, RidApp};
use crate::backend::{self, Question};
use crate::i18n;

pub struct ProgramsView {
    pub inv: Inventory,
    pub detail: Option<String>,
    pub sizes: std::collections::HashMap<String, u64>,
    confirm: Option<Confirm>,
    pub err: Option<String>,
    /// The column the list is sorted by, and whether it goes up.
    pub sort: SortKey,
    pub asc: bool,
}

/// The columns whose headers sort the list.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Publisher,
    Version,
    Size,
    Date,
    Location,
}

impl Default for ProgramsView {
    fn default() -> Self {
        Self {
            inv: Inventory::default(),
            detail: None,
            sizes: std::collections::HashMap::new(),
            confirm: None,
            err: None,
            sort: SortKey::Name,
            asc: true,
        }
    }
}

struct Confirm {
    kind: ActionKind,
    ids: Vec<String>,
}

impl Clone for Confirm {
    fn clone(&self) -> Self {
        Self { kind: self.kind, ids: self.ids.clone() }
    }
}

#[derive(Clone, Copy)]
enum ActionKind {
    Uninstall,
    Modify,
    Force,
    Entry,
}

impl ProgramsView {
    pub fn set_apps(&mut self, inv: Inventory) {
        self.inv = inv;
        self.detail = None;
    }

    pub fn refresh_from(&mut self, apps: &[App]) {
        for app in &mut self.inv.apps {
            if let Some(fresh) = apps.iter().find(|a| a.id == app.id) {
                app.install_location = fresh.install_location.clone();
                app.size_kb = fresh.size_kb;
            }
        }
    }

    pub fn set_size(&mut self, id: &str, size: u64) {
        self.sizes.insert(id.to_string(), size);
        if let Some(app) = self.inv.apps.iter_mut().find(|a| a.id == id) {
            app.size_kb = Some(size);
        }
    }
}

fn clone_inventory(inv: &Inventory) -> Inventory {
    Inventory { apps: inv.apps.clone(), warnings: inv.warnings.clone() }
}

/// Starts a confirmed action for the selected (or detailed) programs.
fn start_action(app: &mut RidApp, kind: ActionKind) {
    let pv = &mut app.programs;
    let ids: Vec<String> = pv.detail.clone().into_iter().collect();
    if ids.is_empty() {
        pv.err = Some(i18n::tr(app.lang, "Select a program first"));
        return;
    }
    pv.err = None;
    pv.confirm = Some(Confirm { kind, ids });
}

/// Runs the confirmed action on background threads where needed.
fn run_action(app: &mut RidApp, confirm: Confirm) {
    let ids = confirm.ids.clone();
    let tx = app.job_tx.clone();
    let backend = app.backend.clone();
    match confirm.kind {
        ActionKind::Uninstall | ActionKind::Modify => {
            let modify = matches!(confirm.kind, ActionKind::Modify);
            if let Some(id) = ids.first() {
                let id = id.clone();
                let target = app.programs.inv.apps.iter().find(|a| a.id == id).cloned();
                let inv = clone_inventory(&app.programs.inv);
                app.wizard.begin(ids.clone(), inv);
                app.uninstall_in_flight = true;
                app.status = i18n::tr(app.lang, "Loading");
                std::thread::spawn(move || {
                    let r = match target {
                        Some(a) => backend.uninstall_app(&a, modify, false),
                        None => Err(format!("unknown program: {id}")),
                    };
                    let _ = tx.send(JobMsg::Uninstall(r));
                });
            }
        }
        ActionKind::Force => {
            let inv = clone_inventory(&app.programs.inv);
            app.wizard.begin(ids.clone(), inv);
            app.start_scan(&ids);
        }
        ActionKind::Entry => {
            let label = i18n::tr(app.lang, "Remove entry");
            match backend.remove_entries(&label, &ids) {
                Ok(report) => app.wizard.show_report(report),
                Err(e) => app.programs.err = Some(e),
            }
        }
    }
    app.programs.confirm = None;
}

pub fn ui(app: &mut RidApp, ui: &mut Ui) {
    let lang = app.lang;
    let t = move |key: &str| i18n::tr(lang, key);

    if let Some(err) = &app.programs.err {
        ui.colored_label(egui::Color32::RED, err);
    }

    let mut idx: Vec<usize> = (0..app.programs.inv.apps.len()).collect();
    {
        let q = app.search.trim().to_lowercase();
        let category = app.category;
        let apps = &app.programs.inv.apps;
        idx.retain(|&i| {
            let a = &apps[i];
            a.category == category
                && (q.is_empty() || a.name.to_lowercase().contains(&q) || a.publisher.to_lowercase().contains(&q))
        });
        let (sort, asc) = (app.programs.sort, app.programs.asc);
        let key = |a: &App| -> String {
            match sort {
                SortKey::Name => a.name.to_lowercase(),
                SortKey::Publisher => a.publisher.to_lowercase(),
                SortKey::Version => a.version.to_lowercase(),
                SortKey::Size => format!("{:012}", a.size_kb.unwrap_or(0)),
                SortKey::Date => a.install_date.clone().unwrap_or_default(),
                SortKey::Location => a.install_location.to_lowercase(),
            }
        };
        idx.sort_by(|&a, &b| {
            let (x, y) = (key(&apps[a]), key(&apps[b]));
            if asc { x.cmp(&y) } else { y.cmp(&x) }
        });
    }
    let ids = idx;

    // Ask for the icons of the visible rows (a few per frame keep this cheap).
    for &i in &ids {
        let icon = app.programs.inv.apps[i].icon.clone();
        if !icon.is_empty() {
            app.request_icon(&icon);
        }
    }

    let row_h = ui.text_style_height(&egui::TextStyle::Body) + 10.0;
    let header_h = row_h - 4.0;
    let table = TableBuilder::new(ui)
        .striped(true)
        .resizable(true)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .column(Column::exact(30.0))
        .column(Column::initial(200.0).at_least(120.0).clip(true))
        .column(Column::initial(140.0).at_least(90.0).clip(true))
        .column(Column::initial(70.0).at_least(50.0))
        .column(Column::initial(90.0).at_least(70.0))
        .column(Column::initial(90.0).at_least(70.0))
        .column(Column::remainder().at_least(60.0));

    let apps = app.programs.inv.apps.clone();
    let sizes = app.programs.sizes.clone();

    table
        .header(header_h, |mut header| {
            header.col(|_| {});
            header.col(|ui| { sort_header(ui, app, SortKey::Name, &t("Name")); });
            header.col(|ui| { sort_header(ui, app, SortKey::Publisher, &t("Publisher")); });
            header.col(|ui| { sort_header(ui, app, SortKey::Version, &t("Version")); });
            header.col(|ui| { sort_header(ui, app, SortKey::Size, &t("Size")); });
            header.col(|ui| { sort_header(ui, app, SortKey::Date, &t("Install date")); });
            header.col(|ui| { sort_header(ui, app, SortKey::Location, &t("Location")); });
        })
        .body(|mut body| {
            for &i in &ids {
                let a = &apps[i];
                body.row(row_h, |mut row| {
                    row.col(|ui| {
                        if !a.icon.is_empty() {
                            app.request_icon(&a.icon);
                            if let Some(tex) = app.icon(&a.icon) {
                                ui.add(egui::Image::from_texture(tex).max_size(egui::vec2(18.0, 18.0)));
                            } else if app.icon_loading(&a.icon) {
                                ui.spinner();
                            } else {
                                crate::icons::initial_placeholder(ui, &a.name);
                            }
                        } else {
                            // 没有图标源：直接显示名字首字母占位符。
                            crate::icons::initial_placeholder(ui, &a.name);
                        }
                    });
                    row.col(|ui| {
                        let mut label = egui::RichText::new(a.name.clone());
                        if a.broken {
                            label = label.color(egui::Color32::RED);
                        }
                        let resp = ui.selectable_label(app.programs.detail.as_deref() == Some(a.id.as_str()), label);
                        if resp.clicked() {
                            app.programs.detail = Some(a.id.clone());
                        }
                        row_menu(app, a, &resp);
                    });
                    row.col(|ui| { ui.label(a.publisher.clone()); });
                    row.col(|ui| { ui.label(a.version.clone()); });
                    row.col(|ui| {
                        let size = sizes.get(&a.id).copied().or(a.size_kb).unwrap_or(0);
                        ui.label(fmt_size(size));
                    });
                    row.col(|ui| {
                        ui.label(a.install_date.clone().unwrap_or_else(|| "—".into()));
                    });
                    row.col(|ui| { ui.label(a.install_location.clone()); });
                });
            }
        });

    // Confirmation dialog.
    if let Some(confirm) = app.programs.confirm.take() {
        let title = match confirm.kind {
            ActionKind::Uninstall => t("Uninstall"),
            ActionKind::Modify => t("Modify"),
            ActionKind::Force => t("Force remove"),
            ActionKind::Entry => t("Remove entry"),
        };
        let mut open = true;
        crate::app::centered_window(title).resizable(false).show(ui.ctx(), |ui| {
            ui.label(format!("{} program(s)", confirm.ids.len()));
            ui.horizontal(|ui| {
                if ui.button(t("Confirm")).clicked() {
                    run_action(app, confirm.clone());
                    open = false;
                }
                if ui.button(t("Cancel")).clicked() {
                    open = false;
                }
            });
        });
        if open {
            app.programs.confirm = Some(confirm);
        }
    }
}

pub fn detail_ui(app: &mut RidApp, ui: &mut Ui) {
    let lang = app.lang;
    let t = move |key: &str| i18n::tr(lang, key);
    let id = match app.programs.detail.clone() {
        Some(id) => id,
        None => {
            ui.centered_and_justified(|ui| {
                ui.label(t("Details"));
            });
            return;
        }
    };
    let a = match app.programs.inv.apps.iter().find(|a| a.id == id).cloned() {
        Some(a) => a,
        None => return,
    };

    ui.heading(a.name.clone());
    if !a.icon.is_empty() {
        app.request_icon(&a.icon);
        if let Some(tex) = app.icon(&a.icon) {
            ui.image(tex);
        }
    }
    ui.separator();
    egui::Grid::new("detail_grid").num_columns(2).striped(true).show(ui, |ui| {
        let clip = |text: String| egui::Label::new(egui::RichText::new(text)).truncate();
        ui.strong(t("Publisher")); ui.add(clip(a.publisher.clone())); ui.end_row();
        ui.strong(t("Version")); ui.add(clip(a.version.clone())); ui.end_row();
        ui.strong(t("Install date")); ui.add(clip(a.install_date.clone().unwrap_or_else(|| "—".into()))); ui.end_row();
        ui.strong(t("Size")); ui.add(clip(fmt_size(a.size_kb.unwrap_or(0)))); ui.end_row();
        ui.strong(t("Location")); ui.add(clip(a.install_location.clone())); ui.end_row();
    });

    ui.separator();
    ui.horizontal_wrapped(|ui| {
        if ui.button(t("Uninstall")).clicked() {
            start_action(app, ActionKind::Uninstall);
        }
        if ui.button(t("Modify")).clicked() {
            start_action(app, ActionKind::Modify);
        }
        if ui.button(t("Force remove")).clicked() {
            start_action(app, ActionKind::Force);
        }
    });
    if ui.button(t("Ask AI")).clicked() {
        let tx = app.job_tx.clone();
        let backend = app.backend.clone();
        let q = Question::Program { id: id.clone() };
        let lang = app.lang.code().to_string();
        std::thread::spawn(move || {
            let r = backend.ai_ask(q, &lang);
            let _ = tx.send(JobMsg::AiAsk(r));
        });
        app.show_ai = true;
        app.ai_answer = None;
        app.ai_error = None;
    }
}

/// The row's context menu, mirroring the original `actionItems` (minus the removed
/// update and install-trace entries).
fn row_menu(app: &mut RidApp, a: &App, response: &egui::Response) {
    let lang = app.lang;
    let t = move |key: &str| i18n::tr(lang, key);
    response.context_menu(|ui| {
        let can_uninstall =
            a.category == rid_core::inventory::Category::Store || !a.uninstall_string.is_empty();
        if ui.add_enabled(can_uninstall, egui::Button::new(t("Uninstall"))).clicked() {
            start_action(app, ActionKind::Uninstall);
            ui.close();
        }
        if ui.add_enabled(!a.modify_path.is_empty(), egui::Button::new(t("Modify"))).clicked() {
            start_action(app, ActionKind::Modify);
            ui.close();
        }
        if ui.button(t("Force remove")).clicked() {
            start_action(app, ActionKind::Force);
            ui.close();
        }
        if ui.add_enabled(!a.reg_path.is_empty(), egui::Button::new(t("Remove entry"))).clicked() {
            start_action(app, ActionKind::Entry);
            ui.close();
        }
        ui.separator();
        if ui.button(t("Ask AI")).clicked() {
            let tx = app.job_tx.clone();
            let backend = app.backend.clone();
            let q = Question::Program { id: a.id.clone() };
            let lang = app.lang.code().to_string();
            std::thread::spawn(move || {
                let r = backend.ai_ask(q, &lang);
                let _ = tx.send(JobMsg::AiAsk(r));
            });
            app.show_ai = true;
            app.ai_answer = None;
            app.ai_error = None;
            ui.close();
        }
        if ui
            .add_enabled(!a.reg_path.is_empty(), egui::Button::new(t("Open registry location")))
            .clicked()
        {
            let backend = app.backend.clone();
            let path = a.reg_path.clone();
            std::thread::spawn(move || {
                let _ = backend.open_registry(&path);
            });
            ui.close();
        }
        if ui.button(t("Open install folder")).clicked() {
            let backend = app.backend.clone();
            let id = a.id.clone();
            std::thread::spawn(move || {
                if let Ok(Some(path)) = backend.folder_of(&id) {
                    let _ = backend.open_folder(&path);
                }
            });
            ui.close();
        }
        if ui.add_enabled(!a.url.is_empty(), egui::Button::new(t("Open website"))).clicked() {
            let backend = app.backend.clone();
            let url = a.url.clone();
            std::thread::spawn(move || {
                let _ = backend.open_url(&url);
            });
            ui.close();
        }
        if ui.button(t("Search on the web")).clicked() {
            let backend = app.backend.clone();
            let url = format!("https://www.google.com/search?q={}", a.name);
            std::thread::spawn(move || {
                let _ = backend.open_url(&url);
            });
            ui.close();
        }
    });
}

/// A clickable column title; shows the direction arrow on the active column.
fn sort_header(ui: &mut Ui, app: &mut RidApp, key: SortKey, label: &str) {
    let active = app.programs.sort == key;
    let arrow = if active {
        if app.programs.asc { " ▲" } else { " ▼" }
    } else {
        ""
    };
    if ui.selectable_label(active, format!("{label}{arrow}")).clicked() {
        if active {
            app.programs.asc = !app.programs.asc;
        } else {
            app.programs.sort = key;
            app.programs.asc = true;
        }
    }
}

/// Format a size in KB for display.
pub fn fmt_size(kb: u64) -> String {
    if kb >= 1024 * 1024 {
        format!("{:.1} GB", kb as f64 / (1024.0 * 1024.0))
    } else if kb >= 1024 {
        format!("{:.1} MB", kb as f64 / 1024.0)
    } else if kb > 0 {
        format!("{kb} KB")
    } else {
        "—".to_string()
    }
}
