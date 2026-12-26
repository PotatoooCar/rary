//! Preferences view: one flat page, every change applies (and persists) immediately.
use eframe::egui;
use egui::Ui;
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use crate::app::RidApp;
use crate::i18n::{self, Lang};

pub struct PrefsView {
    pub language: String,
    pub theme: String,
    pub quarantine_days: u64,
    pub show_documents: bool,
    pub ai_enabled: bool,
    pub ai_address: String,
    pub ai_model: String,
    pub ai_key: String,
    pub context_menu: bool,
    pub trace_label: String,
    pub uninstall_label: String,
    dirty: bool,
    /// Debounce writes: typing in a field must not hit the disk (and Credential Manager)
    /// on every keystroke. UI state still updates immediately.
    first_dirty_at: Option<Instant>,
}

impl PrefsView {
    pub fn new(prefs: &Value) -> Self {
        let get = |key: &str, default: &str| {
            prefs.get(key).and_then(Value::as_str).unwrap_or(default).to_string()
        };
        let days = prefs.get("quarantine_days").and_then(Value::as_u64).unwrap_or(30);
        let ai = prefs.get("ai").cloned().unwrap_or(Value::Null);
        // The key lives in Credential Manager; the preferences file never holds it.
        Self {
            language: get("language", "en"),
            theme: get("theme", "dark"),
            quarantine_days: days,
            show_documents: prefs.get("show_documents").and_then(Value::as_bool).unwrap_or(true),
            ai_enabled: ai.get("enabled").and_then(Value::as_bool).unwrap_or(false),
            ai_address: ai.get("address").and_then(Value::as_str).unwrap_or_default().to_string(),
            ai_model: ai.get("model").and_then(Value::as_str).unwrap_or_default().to_string(),
            ai_key: rid_core::credentials::read_ai_key(),
            context_menu: prefs.get("context_menu").and_then(Value::as_bool).unwrap_or(false),
            trace_label: get("trace_label", "Install and track with Rary"),
            uninstall_label: get("uninstall_label", "Uninstall with Rary"),
            dirty: false,
            first_dirty_at: None,
        }
    }

    pub fn to_json(&self) -> Value {
        let mut map = Map::new();
        map.insert("language".into(), Value::String(self.language.clone()));
        map.insert("theme".into(), Value::String(self.theme.clone()));
        map.insert("quarantine_days".into(), Value::from(self.quarantine_days));
        map.insert("show_documents".into(), Value::Bool(self.show_documents));
        map.insert("context_menu".into(), Value::Bool(self.context_menu));
        map.insert("trace_label".into(), Value::String(self.trace_label.clone()));
        map.insert("uninstall_label".into(), Value::String(self.uninstall_label.clone()));
        let mut ai = Map::new();
        ai.insert("enabled".into(), Value::Bool(self.ai_enabled));
        ai.insert("address".into(), Value::String(self.ai_address.clone()));
        ai.insert("model".into(), Value::String(self.ai_model.clone()));
        // The key is stored in Credential Manager, not here.
        ai.insert("key".into(), Value::String(String::new()));
        map.insert("ai".into(), Value::Object(ai));
        Value::Object(map)
    }
}

/// Writes the preferences to disk once per frame at most, when something changed.
/// The AI key goes to Credential Manager on the same change.
fn persist(app: &mut RidApp) {
    if !app.prefs.dirty {
        return;
    }
    let now = Instant::now();
    let since = match app.prefs.first_dirty_at {
        Some(at) => now.duration_since(at),
        None => {
            app.prefs.first_dirty_at = Some(now);
            return;
        }
    };
    // Wait until the user stops changing things, then write once.
    if since < Duration::from_millis(400) {
        return;
    }
    let prefs = app.prefs.to_json();
    if app.backend.save_prefs(prefs).is_ok() {
        rid_core::credentials::write_ai_key(&app.prefs.ai_key);
        app.prefs.dirty = false;
        app.prefs.first_dirty_at = None;
    }
}

pub fn ui(app: &mut RidApp, ui: &mut Ui) {
    let lang = app.lang;
    let t = move |key: &str| i18n::tr(lang, key);

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.add_space(2.0);

        ui.heading(t("Settings"));

        // ---- Interface ----
        ui.heading(t("Interface"));
        ui.horizontal(|ui| {
            ui.label(t("Language"));
            if egui::ComboBox::from_id_salt("pref_lang")
                .selected_text(Lang::from_str(&app.prefs.language).name())
                .width(160.0)
                .show_ui(ui, |ui| {
                    for l in [Lang::En, Lang::Zh, Lang::Pt, Lang::Es, Lang::Ru] {
                        if ui.selectable_value(&mut app.prefs.language, l.code().to_string(), l.name()).clicked() {
                            app.lang = Lang::from_str(&app.prefs.language);
                            app.prefs.dirty = true;
                        }
                    }
                })
                .response
                .clicked()
            {
                // The option click above already applied the change.
            }
        });
        ui.horizontal(|ui| {
            ui.label(t("Theme"));
            if egui::ComboBox::from_id_salt("pref_theme")
                .selected_text(theme_text(&app.prefs.theme, &t))
                .width(160.0)
                .show_ui(ui, |ui| {
                    if ui.selectable_value(&mut app.prefs.theme, "dark".into(), t("Dark")).clicked() {
                        app.dark = true;
                        app.prefs.dirty = true;
                    }
                    if ui.selectable_value(&mut app.prefs.theme, "light".into(), t("Light")).clicked() {
                        app.dark = false;
                        app.prefs.dirty = true;
                    }
                })
                .response
                .clicked()
            {
                // Applied by the option click above.
            }
        });

        ui.add_space(10.0);
        ui.separator();

        // ---- Program list ----
        ui.heading(t("List"));
        if ui.checkbox(&mut app.prefs.show_documents, t("Highlight folders with documents")).changed() {
            app.prefs.dirty = true;
        }

        ui.add_space(10.0);
        ui.separator();

        // ---- Uninstall ----
        ui.heading(t("Uninstall"));
        ui.horizontal(|ui| {
            ui.label(t("Quarantine retention (days)"));
            let current = app.prefs.quarantine_days;
            if egui::ComboBox::from_id_salt("pref_days")
                .selected_text(current.to_string())
                .width(100.0)
                .show_ui(ui, |ui| {
                    for d in [0u64, 7, 14, 30, 90, 180, 365] {
                        if ui.selectable_value(&mut app.prefs.quarantine_days, d, d.to_string()).clicked() {
                            app.prefs.dirty = true;
                        }
                    }
                })
                .response
                .clicked()
            {
                // Applied by the option click above.
            }
            if current == 0 {
                ui.label(egui::RichText::new(t("0 = keep until you purge")).weak().small());
            }
        });
        if ui.checkbox(&mut app.prefs.context_menu, t("Explorer context menu")).changed() {
            if let Err(e) = app.backend.set_context_menu(
                app.prefs.context_menu,
                &app.prefs.trace_label,
                &app.prefs.uninstall_label,
            ) {
                app.status = e;
            }
            app.prefs.dirty = true;
        }
        ui.label(egui::RichText::new(t("Menu labels")).weak().small());
        if ui
            .add(
                egui::TextEdit::singleline(&mut app.prefs.trace_label)
                    .hint_text(t("Install label"))
                    .desired_width(320.0),
            )
            .changed()
        {
            app.prefs.dirty = true;
        }
        if ui
            .add(
                egui::TextEdit::singleline(&mut app.prefs.uninstall_label)
                    .hint_text(t("Uninstall label"))
                    .desired_width(320.0),
            )
            .changed()
        {
            app.prefs.dirty = true;
        }

        ui.add_space(10.0);
        ui.separator();

        // ---- AI ----
        ui.heading(t("AI"));
        if ui.checkbox(&mut app.prefs.ai_enabled, t("Use my own AI provider")).changed() {
            app.prefs.dirty = true;
        }
        ui.horizontal(|ui| {
            ui.label(t("Address"));
            if ui
                .add(
                    egui::TextEdit::singleline(&mut app.prefs.ai_address)
                        .hint_text("https://api.openai.com/v1")
                        .desired_width(260.0),
                )
                .changed()
            {
                app.prefs.dirty = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label(t("Model"));
            if ui
                .add(egui::TextEdit::singleline(&mut app.prefs.ai_model).desired_width(260.0))
                .changed()
            {
                app.prefs.dirty = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label(t("API key"));
            if ui
                .add(egui::TextEdit::singleline(&mut app.prefs.ai_key).password(true).desired_width(260.0))
                .changed()
            {
                app.prefs.dirty = true;
            }
        });
        ui.label(egui::RichText::new(t("The key is stored in Windows Credential Manager.")).weak().small());
    });

    persist(app);
}

fn theme_text(theme: &str, t: &dyn Fn(&str) -> String) -> String {
    match theme {
        "dark" => t("Dark"),
        "light" => t("Light"),
        other => other.to_string(),
    }
}
