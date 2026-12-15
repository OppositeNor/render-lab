//! The agent tag: while agents are connected (src/remote/live.rs), the upper left corner of the homepage and the
//! viewer shows a small robot with their count. A click on the robot expands the tag into the agents' names, each
//! with a button that disconnects it, and one that disconnects them all; another click collapses it. The tag can
//! be dragged anywhere on the canvas, and stays where it was left.

use super::live;
use crate::i18n::{args, tr, tr_with};
use crate::{palette, ui};
use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Rect, RichText, Sense, Stroke, pos2, vec2,
};
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether the tag shows the agents' names, or only the robot.
static EXPANDED: AtomicBool = AtomicBool::new(false);

/// The robot's side, in canvas points: it fits in the margin left of the header's title.
const ROBOT: f32 = 30.0;

/// Expands the tag (true) or collapses it to the robot, as a click on the robot does.
pub fn set_expanded(expanded: bool) {
    EXPANDED.store(expanded, Ordering::Relaxed);
}

/// The tag over a canvas `canvas` points wide, while an agent is connected.
pub fn draw(ctx: &egui::Context, canvas: egui::Vec2) {
    let agents = live::agents();
    if agents.is_empty() {
        return;
    }
    let expanded = EXPANDED.load(Ordering::Relaxed);
    egui::Area::new(egui::Id::unique("remote-agent-tag"))
        .order(egui::Order::Foreground)
        .movable(true)
        .default_pos(pos2(5.0, 9.0))
        .constrain_to(Rect::from_min_size(pos2(0.0, 0.0), canvas))
        .show(ctx, |area| {
            egui::Frame::new()
                .fill(palette::panel().to_opaque())
                .stroke(Stroke::new(1.5, palette::accent()))
                .corner_radius(CornerRadius::same(if expanded {
                    12
                } else {
                    8
                }))
                .inner_margin(if expanded {
                    egui::Margin::same(12)
                } else {
                    egui::Margin::same(0)
                })
                .show(area, |ui| {
                    if expanded {
                        expanded_tag(ui, &agents);
                    } else {
                        robot_button(ui, agents.len());
                    }
                });
        });
}

/// The robot, with the agents' count in its corner; a click expands or collapses the tag.
fn robot_button(ui: &mut egui::Ui, count: usize) {
    let (rect, response) = ui.allocate_exact_size(vec2(ROBOT, ROBOT), Sense::click());
    let color = if response.hovered() {
        palette::text()
    } else {
        palette::accent()
    };
    robot(ui.painter(), rect.shrink(3.0), color);
    // The count, on a disc in the robot's lower right corner.
    let at = rect.right_bottom() - vec2(4.0, 4.0);
    ui.painter().circle_filled(at, 7.5, palette::accent());
    ui.painter().text(
        at,
        Align2::CENTER_CENTER,
        count.to_string(),
        FontId::new(12.0, ui::bold()),
        palette::panel(),
    );
    if response.on_hover_text(tr("remote-agents_hint")).clicked() {
        EXPANDED.fetch_xor(true, Ordering::Relaxed);
    }
}

/// The robot and the title, then each agent with its Disconnect button, then Disconnect all.
fn expanded_tag(ui: &mut egui::Ui, agents: &[(crate::rpc::hub::ConnId, String)]) {
    let font = |size: f32| FontId::new(size, ui::bold());
    ui.horizontal(|ui| {
        robot_button(ui, agents.len());
        ui.label(
            RichText::new(tr_with("remote-agents", args!(count = agents.len())))
                .font(font(22.0))
                .color(palette::text()),
        );
    });
    ui.add_space(6.0);
    for (conn, name) in agents {
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(vec2(14.0, 22.0), Sense::hover());
            ui.painter()
                .circle_filled(dot.center(), 5.0, palette::accent());
            // An agent's name is its own, shown as given (`hello`).
            ui.label(
                RichText::new(name)
                    .font(FontId::new(20.0, egui::FontFamily::Proportional))
                    .color(palette::text()),
            );
            let button = egui::Button::new(
                RichText::new(tr("remote-agents_disconnect"))
                    .font(FontId::new(16.0, egui::FontFamily::Proportional))
                    .color(palette::text_faint()),
            );
            if ui
                .add(button)
                .on_hover_text(tr_with(
                    "remote-agents_disconnect_hint",
                    args!(name = name.as_str()),
                ))
                .clicked()
            {
                live::disconnect(Some(*conn));
            }
        });
    }
    ui.add_space(6.0);
    let all = egui::Button::new(
        RichText::new(tr("remote-agents_disconnect_all"))
            .font(FontId::new(18.0, ui::bold()))
            .color(palette::text()),
    );
    if ui.add(all).clicked() {
        live::disconnect(None);
    }
}

/// A robot's head in `rect`, drawn in `color`: an antenna, a rounded head with ears, two eyes, and a mouth.
fn robot(painter: &Painter, rect: Rect, color: Color32) {
    let (w, h) = (rect.width(), rect.height());
    let at = |x: f32, y: f32| pos2(rect.min.x + x * w, rect.min.y + y * h);
    let stroke = Stroke::new(0.08 * w, color);
    painter.line_segment([at(0.5, 0.06), at(0.5, 0.24)], stroke);
    painter.circle_filled(at(0.5, 0.07), 0.07 * w, color);
    let head = Rect::from_min_max(at(0.14, 0.24), at(0.86, 0.86));
    painter.rect_stroke(
        head,
        CornerRadius::same((0.14 * w) as u8),
        stroke,
        egui::StrokeKind::Middle,
    );
    for ear in [
        Rect::from_min_max(at(0.02, 0.44), at(0.1, 0.66)),
        Rect::from_min_max(at(0.9, 0.44), at(0.98, 0.66)),
    ] {
        painter.rect_filled(ear, CornerRadius::same(2), color);
    }
    painter.circle_filled(at(0.37, 0.5), 0.08 * w, color);
    painter.circle_filled(at(0.63, 0.5), 0.08 * w, color);
    painter.line_segment([at(0.38, 0.7), at(0.62, 0.7)], stroke);
}
