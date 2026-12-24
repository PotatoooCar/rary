//! Quarantine view: list batches, restore or purge.
use eframe::egui;
use egui::Ui;
use egui_extras::{Column, TableBuilder};
use rid_core::ops::BatchInfo;

use crate::app::RidApp;
use crate::i18n;
use crate::views::programs::fmt_size;

#[derive(Default)]
pub struct HistoryView {
    batches: Vec<BatchInfo>,
    selected: Option<String>,
    err: Option<String>,
    info: Option<String>,
    confirm_purge: bool,
}

impl HistoryView {
    pub fn set_batches(&mut self, batches: Vec<BatchInfo>) {
        self.batches = batches;
    }
}

fn refresh(app: &mut RidApp) {
    let batches = app.backend.quarantine_list();
    app.history.batches = batches;
}

pub fn ui(app: &mut RidApp, ui: &mut Ui) {
    let lang = app.lang;
    let t = move |key: &str| i18n::tr(lang, key);

    if let Some(err) = &app.history.err {
        ui.colored_label(egui::Color32::RED, err);
    }
    if let Some(msg) = &app.history.info {
        ui.colored_label(egui::Color32::GREEN, msg);
    }


    if app.history.batches.is_empty() {
        ui.label(t("No leftovers found"));
        return;
    }

    let batches = app.history.batches.clone();
    let selected = app.history.selected.clone();

    let table = TableBuilder::new(ui)
        .striped(true)
        .column(Column::initial(160.0).at_least(100.0))
        .column(Column::initial(220.0).at_least(120.0).clip(true))
        .column(Column::initial(100.0).at_least(70.0))
        .column(Column::initial(90.0).at_least(70.0))
        .column(Column::remainder().at_least(80.0));
    table
        .header(22.0, |mut h| {
            h.col(|ui| { ui.strong(t("Date")); });
            h.col(|ui| { ui.strong(t("Name")); });
            h.col(|ui| { ui.strong(t("Size")); });
            h.col(|ui| { ui.strong("Items"); });
        })
        .body(|mut body| {
            for b in &batches {
                body.row(22.0, |mut row| {
                    row.col(|ui| { ui.label(fmt_batch_date(b.created)); });
                    row.col(|ui| {
                        if ui.selectable_label(selected.as_deref() == Some(b.id.as_str()), b.label.clone()).clicked() {
                            app.history.selected = Some(b.id.clone());
                        }
                    });
                    row.col(|ui| { ui.label(fmt_size(b.size_kb)); });
                    row.col(|ui| { ui.label(b.items.to_string()); });
                });
            }
        });

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ui.button(t("Restore all")).clicked() {
            let ids: Vec<String> = app.history.batches.iter().map(|b| b.id.clone()).collect();
            let mut errors = Vec::new();
            for id in ids {
                if let Err(e) = app.backend.quarantine_restore(&id) {
                    errors.push(e);
                }
            }
            if errors.is_empty() {
                app.history.info = Some("Restored all".to_string());
                app.history.err = None;
            } else {
                app.history.err = Some(errors.join("; "));
            }
            refresh(app);
        }
        if ui.button(t("Purge all")).clicked() {
            app.history.confirm_purge = true;
        }
        if app.history.selected.is_some() {
            if ui.button(t("Restore")).clicked() {
                let id = app.history.selected.clone().unwrap();
                match app.backend.quarantine_restore(&id) {
                    Ok(files) => app.history.info = Some(format!("Restored {} file(s)", files.len())),
                    Err(e) => app.history.err = Some(e),
                }
                refresh(app);
            }
            if ui.button(t("Purge")).clicked() {
                let id = app.history.selected.clone().unwrap();
                match app.backend.quarantine_purge(&id) {
                    Ok(files) => app.history.info = Some(format!("Purged {} pending file(s)", files.len())),
                    Err(e) => app.history.err = Some(e),
                }
                refresh(app);
            }
        }
    });

    if app.history.confirm_purge {
        let mut close = false;
        let title = t("Purge all");
        let resp = crate::app::modal("purge_confirm", true).show(ui.ctx(), |ui| {
            ui.heading(title);
            ui.label("Permanently delete all quarantined items? This cannot be undone.");
            ui.horizontal(|ui| {
                if ui.button(t("Confirm")).clicked() {
                    let ids: Vec<String> = app.history.batches.iter().map(|b| b.id.clone()).collect();
                    for id in ids {
                        let _ = app.backend.quarantine_purge(&id);
                    }
                    close = true;
                }
                if ui.button(t("Cancel")).clicked() {
                    close = true;
                }
            });
        });
        if close || resp.should_close() {
            app.history.confirm_purge = false;
            if close { refresh(app); }
        }
    }
}

/// `created` is a unix timestamp in seconds; show it as a local date-time.
fn fmt_batch_date(secs: u64) -> String {
    // civil date conversion (days since epoch → Y-M-D), no external crate needed.
    let days = secs / 86400;
    let rem = secs % 86400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Howard Hinnant's civil_from_days algorithm.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02}:{s:02}")
}
