//! Startup items view: table + enable/disable/delete + add dialog.
use eframe::egui;
use egui::Ui;
use egui_extras::{Column, TableBuilder};
use rid_core::startup::{AddTo, Item, Status};

use crate::app::RidApp;
use crate::backend;
use crate::i18n;

pub struct StartupView {
    pub items: Vec<Item>,
    selected: Option<String>,
    err: Option<String>,
    show_add: bool,
    add_name: String,
    add_exe: String,
    add_args: String,
    add_to: AddTo,
}

impl Default for StartupView {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            selected: None,
            err: None,
            show_add: false,
            add_name: String::new(),
            add_exe: String::new(),
            add_args: String::new(),
            add_to: AddTo::HkcuRun,
        }
    }
}

impl StartupView {
    pub fn on_list(&mut self, result: backend::CmdResult<Vec<Item>>) {
        match result {
            Ok(items) => {
                self.items = items;
                self.err = None;
            }
            Err(e) => self.err = Some(e),
        }
    }

    fn key(item: &Item) -> String {
        format!("{:?}|{}", item.source, item.name)
    }

    fn refresh(&mut self, app: &mut RidApp) {
        let items = app.backend.startup_list();
        self.on_list(items);
    }
}

pub fn ui(app: &mut RidApp, ui: &mut Ui) {
    let lang = app.lang;
    let t = move |key: &str| i18n::tr(lang, key);

    if let Some(err) = &app.startup.err {
        ui.colored_label(egui::Color32::RED, err);
    }

    let items = app.startup.items.clone();
    let selected = app.startup.selected.clone();

    // Ask for the icons ahead of the table (the worker decodes a few per frame).
    for item in &items {
        if !item.exe.is_empty() {
            app.request_icon(&item.exe);
        }
    }

    let header_h = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
    let row_h = ui.text_style_height(&egui::TextStyle::Body) + 10.0;
    let table = TableBuilder::new(ui)
        .striped(true)
        .resizable(true)
        .column(Column::exact(30.0))
        .column(Column::exact(40.0))
        .column(Column::initial(180.0).at_least(120.0))
        .column(Column::initial(90.0).at_least(70.0))
        .column(Column::initial(140.0).at_least(90.0))
        .column(Column::initial(260.0).at_least(120.0).clip(true))
        .column(Column::remainder().at_least(80.0));

    table
        .header(header_h, |mut h| {
            h.col(|_| {});
            h.col(|_| {});
            h.col(|ui| { ui.strong(t("Name")); });
            h.col(|ui| { ui.strong(t("Status")); });
            h.col(|ui| { ui.strong(t("Source")); });
            h.col(|ui| { ui.strong(t("Company")); });
            h.col(|ui| { ui.strong(t("Command")); });
        })
        .body(|mut body| {
            for item in &items {
                let key = StartupView::key(item);
                body.row(row_h, |mut row| {
                    row.col(|ui| {
                        if !item.exe.is_empty() {
                            app.request_icon(&item.exe);
                            if let Some(tex) = app.icon(&item.exe) {
                                ui.add(egui::Image::from_texture(tex).max_size(egui::vec2(18.0, 18.0)));
                            } else if app.icon_loading(&item.exe) {
                                ui.spinner();
                            } else {
                                let rect =
                                    egui::Rect::from_center_size(ui.cursor().center(), egui::vec2(16.0, 16.0));
                                crate::icons::icon_placeholder(ui, rect);
                            }
                        }
                    });
                    row.col(|ui| {
                        let mut checked = !matches!(item.status, Status::Disabled);
                        if item.can_disable && ui.checkbox(&mut checked, "").changed() {
                            if let Err(e) = app.backend.startup_set_enabled(item.source, &item.name, checked) {
                                app.startup.err = Some(e);
                            } else {
                                let items = app.backend.startup_list();
                                app.startup.on_list(items);
                            }
                        }
                    });
                    row.col(|ui| {
                        let title = if item.title.is_empty() { item.name.clone() } else { item.title.clone() };
                        if ui.selectable_label(selected.as_deref() == Some(key.as_str()), title).clicked() {
                            app.startup.selected = Some(key.clone());
                        }
                    });
                    row.col(|ui| { ui.label(format!("{:?}", item.status)); });
                    row.col(|ui| { ui.label(format!("{:?}", item.source)); });
                    row.col(|ui| { ui.label(item.company.clone()); });
                    row.col(|ui| { ui.label(item.command.clone()); });
                });
            }
        });

    ui.horizontal(|ui| {
        if ui.button(t("Add")).clicked() {
            app.startup.show_add = true;
        }
        if app.startup.selected.is_some() && ui.button(t("Delete")).clicked() {
            if let Some(key) = &app.startup.selected {
                if let Some(item) = app.startup.items.iter().find(|i| StartupView::key(i) == *key) {
                    if let Err(e) = app.backend.startup_delete(item.source, &item.name) {
                        app.startup.err = Some(e);
                    } else {
                        app.startup.selected = None;
                        let items = app.backend.startup_list();
                        app.startup.on_list(items);
                    }
                }
            }
        }
    });

    // Add dialog.
    if app.startup.show_add {
        let mut open = true;
        crate::app::centered_window(t("Add")).resizable(false).show(ui.ctx(), |ui| {
            ui.horizontal(|ui| {
                ui.label(t("Name"));
                ui.text_edit_singleline(&mut app.startup.add_name);
            });
            ui.horizontal(|ui| {
                ui.label(t("Location"));
                ui.text_edit_singleline(&mut app.startup.add_exe);
                if ui.button("…").clicked() {
                    if let Some(path) = rfd::FileDialog::new().pick_file() {
                        app.startup.add_exe = path.to_string_lossy().to_string();
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(t("Command"));
                ui.text_edit_singleline(&mut app.startup.add_args);
            });
            ui.horizontal(|ui| {
                ui.label("Target");
                egui::ComboBox::from_id_salt("startup_add_to")
                    .selected_text(format!("{:?}", app.startup.add_to))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut app.startup.add_to, AddTo::HkcuRun, "Registry Run (current user)");
                        ui.selectable_value(&mut app.startup.add_to, AddTo::HklmRun, "Registry Run (all users)");
                        ui.selectable_value(&mut app.startup.add_to, AddTo::FolderUser, "Startup folder");
                        ui.selectable_value(&mut app.startup.add_to, AddTo::Task, "Task Scheduler");
                    });
            });
            ui.horizontal(|ui| {
                if ui.button(t("Confirm")).clicked() {
                    let (name, exe, args) = (
                        app.startup.add_name.clone(),
                        app.startup.add_exe.clone(),
                        app.startup.add_args.clone(),
                    );
                    match app.backend.startup_add(app.startup.add_to, &name, &exe, &args) {
                        Ok(()) => {
                            app.startup.show_add = false;
                            app.startup.add_name.clear();
                            app.startup.add_exe.clear();
                            app.startup.add_args.clear();
                            let items = app.backend.startup_list();
                            app.startup.on_list(items);
                        }
                        Err(e) => app.startup.err = Some(e),
                    }
                }
                if ui.button(t("Cancel")).clicked() {
                    app.startup.show_add = false;
                    open = false;
                }
            });
        });
        if !open {
            app.startup.show_add = false;
        }
    }
}
