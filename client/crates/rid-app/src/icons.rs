//! Hand-drawn vector icons (the unicode-glyph approach proved unreliable across fonts).
//! Each icon is a handful of shapes drawn into a small square.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Apps,
    System,
    Hidden,
    Store,
    Packages,
    Startup,
    Quarantine,
    Prefs,
    Refresh,
    Details,
}

/// Draws an icon centred in `rect`, sized to the square inside it.
pub fn paint(ui: &Ui, rect: Rect, icon: Icon, color: Color32) {
    let painter = ui.painter_at(rect.expand(1.5));
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let stroke = Stroke::new(1.5, color);
    let r = |dx: f32, dy: f32| Pos2::new(c.x + dx * s, c.y + dy * s);

    match icon {
        Icon::Apps => {
            // A 2×2 grid of squares.
            let half = s * 0.24;
            for dx in [-0.52f32, 0.52] {
                for dy in [-0.52f32, 0.52] {
                    let center = Pos2::new(c.x + dx * s * 0.55, c.y + dy * s * 0.55);
                    let rect = Rect::from_center_size(center, Vec2::splat(half * 2.0));
                    painter.rect_filled(rect, CornerRadius::same(2), color);
                }
            }
        }
        Icon::System => {
            // A monitor: screen + stand.
            let screen = Rect::from_center_size(Pos2::new(c.x, c.y - s * 0.08), Vec2::new(s * 0.8, s * 0.55));
            painter.rect_stroke(screen, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.line_segment([r(-0.25, 0.38), r(0.25, 0.38)], stroke);
            painter.line_segment([r(0.0, 0.22), r(0.0, 0.38)], stroke);
        }
        Icon::Hidden => {
            // A crossed-out eye.
            painter.circle_stroke(c, s * 0.34, stroke);
            painter.line_segment([r(-0.42, -0.42), r(0.42, 0.42)], stroke);
        }
        Icon::Store => {
            // A shopping bag: body + two handle stubs.
            let body = Rect::from_center_size(Pos2::new(c.x, c.y + s * 0.1), Vec2::new(s * 0.72, s * 0.62));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.line_segment([r(-0.2, -0.12), r(-0.2, -0.38)], stroke);
            painter.line_segment([r(0.2, -0.12), r(0.2, -0.38)], stroke);
        }
        Icon::Packages => {
            // A parcel: box + lid seam + ribbon.
            let body = Rect::from_center_size(c, Vec2::new(s * 0.78, s * 0.66));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.line_segment([r(-0.39, -0.15), r(0.39, -0.15)], stroke);
            painter.line_segment([r(0.0, -0.33), r(0.0, 0.0)], stroke);
        }
        Icon::Startup => {
            // A power symbol: ring + stem.
            painter.circle_stroke(c, s * 0.32, stroke);
            painter.line_segment([r(0.0, -0.44), r(0.0, -0.05)], stroke);
        }
        Icon::Quarantine => {
            // A file box: body + lid + handle.
            let body = Rect::from_center_size(Pos2::new(c.x, c.y + s * 0.1), Vec2::new(s * 0.82, s * 0.56));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.line_segment([r(-0.41, -0.18), r(0.41, -0.18)], stroke);
            painter.line_segment([r(-0.12, 0.1), r(0.12, 0.1)], stroke);
        }
        Icon::Prefs => {
            // Three sliders.
            for (i, dy) in [-0.3f32, 0.0, 0.3].into_iter().enumerate() {
                let y = dy * s;
                painter.line_segment([r(-0.4, dy), r(0.4, dy)], stroke);
                let dx = match i {
                    0 => 0.15,
                    1 => -0.15,
                    _ => 0.28,
                };
                painter.circle_filled(Pos2::new(c.x + dx * s, c.y + y), s * 0.1, color);
            }
        }
        Icon::Refresh => {
            // An open circle with an arrowhead on its end (clockwise from the top gap).
            let radius = s * 0.32;
            let a0 = -0.6f32; // radians, gap at the top right
            let a1 = 0.85 * std::f32::consts::TAU;
            let steps = 14;
            let mut prev = Pos2::new(c.x + radius * a0.cos(), c.y + radius * a0.sin());
            for i in 1..=steps {
                let a = a0 + (a1 - a0) * (i as f32 / steps as f32);
                let next = Pos2::new(c.x + radius * a.cos(), c.y + radius * a.sin());
                painter.line_segment([prev, next], stroke);
                prev = next;
            }
            // Arrowhead pointing back clockwise at the arc end.
            painter.arrow(
                prev,
                Vec2::new(-radius * 0.5, -radius * 0.55),
                Stroke::new(2.0, color),
            );
        }
        Icon::Details => {
            // A window with the details pane line on the right.
            let body = Rect::from_center_size(c, Vec2::new(s * 0.85, s * 0.7));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.line_segment([r(0.12, -0.35), r(0.12, 0.35)], stroke);
        }
    }
}

/// Draws the icon and label row used by the sidebar, returning the click response.
pub fn nav_row(ui: &mut Ui, icon: Icon, label: &str, count: usize, selected: bool, expanded: bool) -> Response {
    let visuals = ui.style().visuals.clone();
    let row_h = 28.0;
    let width = if expanded { ui.available_width() } else { 36.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, row_h), Sense::click());

    if selected || resp.hovered() {
        let fill = if selected { visuals.selection.bg_fill } else { visuals.widgets.hovered.bg_fill };
        ui.painter().rect_filled(rect.shrink(2.0), CornerRadius::same(4), fill);
    }
    let text_color = if selected { visuals.selection.stroke.color } else { visuals.text_color() };

    let icon_rect = Rect::from_center_size(Pos2::new(rect.left() + 15.0, rect.center().y), Vec2::splat(16.0));
    paint(ui, icon_rect, icon, text_color);

    if expanded {
        ui.painter().text(
            Pos2::new(rect.left() + 30.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.5),
            text_color,
        );
        if count > 0 {
            ui.painter().text(
                Pos2::new(rect.right() - 10.0, rect.center().y),
                Align2::RIGHT_CENTER,
                count.to_string(),
                FontId::proportional(12.0),
                visuals.weak_text_color(),
            );
        }
    }
    resp.on_hover_text(label.to_string())
}

/// A square button holding a drawn icon, for the header row.
pub fn icon_button(ui: &mut Ui, icon: Icon, tip: &str) -> Response {
    let visuals = ui.style().visuals.clone();
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(4), visuals.widgets.hovered.bg_fill);
    }
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(15.0));
    let color = if resp.hovered() { visuals.widgets.hovered.fg_stroke.color } else { visuals.text_color() };
    paint(ui, icon_rect, icon, color);
    resp.on_hover_text(tip.to_string())
}

/// A small grey placeholder where a program icon failed to decode.
pub fn icon_placeholder(ui: &Ui, rect: Rect) {
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, Color32::GRAY),
        StrokeKind::Inside,
    );
}


/// 没有图标时显示的占位符：第一个字符（英文转大写，中文原样），蓝色。
pub fn initial_placeholder(ui: &mut Ui, name: &str) {
    let first = name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
    let color = egui::Color32::from_rgb(90, 160, 255);
    let bg = egui::Color32::from_rgba_unmultiplied(90, 160, 255, 55);
    egui::Frame::new()
        .fill(bg)
        .corner_radius(egui::CornerRadius::same(3))
        .inner_margin(egui::Margin::symmetric(1, 1))
        .show(ui, |ui| {
            ui.add_sized(
                egui::vec2(16.0, 16.0),
                egui::Label::new(egui::RichText::new(first).color(color).size(13.0)),
            );
        });
}
