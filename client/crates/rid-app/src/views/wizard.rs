//! Uninstall wizard: confirm → run uninstaller → scan → review → remove → done.
use eframe::egui;
use egui::Ui;
use rid_core::inventory::Inventory;
use rid_core::scan::Target;

use crate::app::RidApp;
use crate::backend::{self, Found, RunResult};
use crate::i18n;

#[derive(Default)]
pub struct WizardView {
    /// Whether the wizard dialog is open.
    pub active: bool,
    phase: Phase,
    pub ids: Vec<String>,
    /// 本次向导涉及的程序对象（来自列表；已卸载出列表的 APPX 可能不在其中，属正常）。
    pub apps: Vec<rid_core::inventory::App>,
    found: Vec<Found>,
    checked: Vec<bool>,
    report: Option<rid_core::ops::Report>,
    err: Option<String>,
    log: Vec<String>,
    confirm: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Scanning,
    Review,
    Removing,
    Done,
}

impl WizardView {
    /// 卸载器/扫描/删除正在进行：此时不允许关闭向导，否则清理流程会丢失。
    pub fn is_busy(&self) -> bool {
        matches!(self.phase, Phase::Scanning | Phase::Removing)
    }

    /// 是否有尚未查看/完成的清理工作（用于右下角“恢复”按钮）。
    pub fn has_work(&self) -> bool {
        !matches!(self.phase, Phase::Idle)
    }

    pub fn begin(&mut self, ids: Vec<String>, inventory: Inventory) {
        self.apps = inventory.apps.into_iter().filter(|a| ids.contains(&a.id)).collect();
        self.active = true;
        self.ids = ids;
        self.phase = Phase::Scanning;
        self.found.clear();
        self.checked.clear();
        self.report = None;
        self.err = None;
        self.log.clear();
        self.confirm = false;
    }

    pub fn on_scan(&mut self, _inventory: Inventory, result: backend::CmdResult<Vec<Found>>) {
        match result {
            Ok(found) => {
                self.checked = found.iter().map(|f| f.leftover.certain).collect();
                self.found = found;
                self.phase = Phase::Review;
            }
            Err(e) => {
                self.err = Some(e);
                self.phase = Phase::Review;
            }
        }
    }

    pub fn on_uninstall(&mut self, result: backend::CmdResult<RunResult>) {
        match result {
            Ok(r) => {
                if r.cancelled {
                    self.log.push("Uninstall cancelled".to_string());
                } else {
                    self.log.push(format!("Uninstaller exit code: {}", r.exit_code));
                }
            }
            Err(e) => self.log.push(format!("Uninstaller error: {e}")),
        }
    }

    /// 残留删除完成：由 shell 的 JobMsg::RemoveDone 调用。
    pub fn on_remove_done(&mut self, result: backend::CmdResult<rid_core::ops::Report>) {
        match result {
            Ok(report) => {
                self.report = Some(report);
                self.phase = Phase::Done;
            }
            Err(e) => {
                self.err = Some(e);
                self.phase = Phase::Review;
            }
        }
    }

    pub fn show_report(&mut self, report: rid_core::ops::Report) {
        self.report = Some(report);
        self.phase = Phase::Done;
    }
}

fn target_label(target: &Target) -> String {
    match target {
        Target::Dir { path } => format!("DIR  {path}"),
        Target::File { path } => format!("FILE {path}"),
        Target::RegKey { key } => format!("KEY  {key}"),
        Target::RegValue { key, name } => format!("VAL  {key} -> {name}"),
        Target::Service { name } => format!("SVC  {name}"),
    }
}

fn run_removal(app: &mut RidApp) {
    let targets: Vec<Target> = app
        .wizard
        .found
        .iter()
        .zip(&app.wizard.checked)
        .filter(|(_, checked)| **checked)
        .map(|(f, _)| f.leftover.target.clone())
        .collect();
    if targets.is_empty() {
        app.wizard.phase = Phase::Done;
        return;
    }
    app.wizard.phase = Phase::Removing;
    let label = app.t("Uninstall");
    let apps = app.wizard.apps.clone();
    let backend = app.backend.clone();
    let tx = app.job_tx.clone();
    // 删除可能涉及大量文件：放后台线程，不卡 UI；结果经 JobMsg::RemoveDone 回传。
    std::thread::spawn(move || {
        let result = backend.remove_leftovers(&label, &targets, false, &apps);
        let _ = tx.send(crate::app::JobMsg::RemoveDone(result));
    });
}

pub fn ui(app: &mut RidApp, ui: &mut Ui) {
    let lang = app.lang;
    let t = move |key: &str| i18n::tr(lang, key);

    ui.heading(t("Uninstall"));
    ui.separator();

    if let Some(err) = &app.wizard.err {
        ui.colored_label(egui::Color32::RED, err);
    }

    match app.wizard.phase {
        Phase::Idle => {
            ui.label("Select programs in the Programs view and choose Uninstall or Force remove.");
        }
        Phase::Scanning => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(t("Scanning leftovers"));
            });
            ui.add(
                egui::ProgressBar::new(0.5)
                    .animate(true)
                    .desired_height(8.0)
                    .desired_width(ui.available_width()),
            );
        }
        Phase::Review => {
            ui.label(format!("{} leftover item(s) found", app.wizard.found.len()));
            ui.horizontal(|ui| {
                if ui.button(t("Select all")).clicked() {
                    for c in &mut app.wizard.checked {
                        *c = true;
                    }
                }
                if ui.button(t("Clear selection")).clicked() {
                    for c in &mut app.wizard.checked {
                        *c = false;
                    }
                }
            });
            egui::ScrollArea::vertical().show(ui, |ui| {
                let found = app.wizard.found.clone();
                let checked = app.wizard.checked.clone();
                for (i, f) in found.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let mut on = checked[i];
                        if ui.checkbox(&mut on, "").changed() {
                            app.wizard.checked[i] = on;
                        }
                        let text = target_label(&f.leftover.target);
                        if f.leftover.certain {
                            ui.label(egui::RichText::new(text).color(egui::Color32::LIGHT_GREEN));
                        } else {
                            ui.label(text);
                        }
                    });
                    ui.indent("wizard_evidence", |ui| {
                        ui.small(format!("{:?} · {}", f.leftover.evidence, f.app_id));
                    });
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button(t("Remove selected")).clicked() {
                    app.wizard.confirm = true;
                }
                if ui.button(t("Cancel")).clicked() {
                    app.wizard.phase = Phase::Idle;
                }
            });
            if app.wizard.confirm {
                let mut close = false;
                let title = t("Confirm");
                let resp = crate::app::modal("wizard_confirm", true).show(ui.ctx(), |ui| {
                    ui.heading(title);
                    ui.label("Move the selected items to quarantine?");
                    ui.horizontal(|ui| {
                        if ui.button(t("Confirm")).clicked() {
                            run_removal(app);
                            close = true;
                        }
                        if ui.button(t("Cancel")).clicked() {
                            close = true;
                        }
                    });
                });
                if close || resp.should_close() {
                    app.wizard.confirm = false;
                }
            }
        }
        Phase::Removing => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Removing…");
            });
            ui.add(
                egui::ProgressBar::new(0.5)
                    .animate(true)
                    .desired_height(8.0)
                    .desired_width(ui.available_width()),
            );
        }
        Phase::Done => {
            ui.label(egui::RichText::new(t("Done")).color(egui::Color32::GREEN));
            if let Some(report) = &app.wizard.report {
                ui.label(format!("Removed {} item(s)", report.log.len()));
                if let Some(batch) = &report.batch {
                    ui.label(format!("Quarantine batch: {batch}"));
                }
                if !report.pending_reboot.is_empty() {
                    ui.colored_label(
                        egui::Color32::YELLOW,
                        format!("{} file(s) wait for restart", report.pending_reboot.len()),
                    );
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for entry in &report.log {
                        let mark = if entry.ok { "✓" } else { "✗" };
                        ui.small(format!("{mark} {}", entry.message));
                    }
                });
            }
            if ui.button(app.t("Close")).clicked() {
                app.wizard.phase = Phase::Idle;
                app.wizard.active = false;
            }
        }
    }

    if !app.wizard.log.is_empty() {
        ui.separator();
        for line in &app.wizard.log {
            ui.small(line);
        }
    }
}
