//! An agent's caption (`caption.show`): a line of its own text over the window, in the viewer's caption bar (as
//! a playing timeline's captions are) and at the bottom of the homepage, until it is cleared, replaced, or its
//! seconds are up. Its text is the agent's, not the lab's: it is shown as given, after the word that says whose
//! it is and the agent's name (`remote-caption_named`; `remote-caption` for stdin's session, which has none).

use crate::i18n::{args, tr_with};
use crate::{palette, ui};
use egui::{Align2, CornerRadius, FontId, RichText, Stroke, pos2};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The longest caption, in characters.
pub const MOST_CHARS: usize = 500;

/// The most lines a caption's text holds (its line breaks and one).
pub const MOST_LINES: usize = 6;

struct Caption {
    id: u64,
    text: String,
    name: Option<String>,
    until: Option<Instant>,
}

static CAPTION: Mutex<(u64, Option<Caption>)> = Mutex::new((0, None));

fn caption() -> std::sync::MutexGuard<'static, (u64, Option<Caption>)> {
    CAPTION.lock().unwrap_or_else(|e| e.into_inner())
}

/// Shows `text`, from the agent `name` (for `seconds`, or until cleared or replaced); its id.
pub fn show(text: &str, seconds: Option<f32>, name: Option<&str>) -> u64 {
    let mut caption = caption();
    caption.0 += 1;
    let id = caption.0;
    caption.1 = Some(Caption {
        id,
        text: text.to_string(),
        name: name.map(str::to_string),
        until: seconds.map(|s| Instant::now() + Duration::from_secs_f32(s.max(0.0))),
    });
    id
}

/// Takes the caption away (only if it is `id`, when given); whether one was shown.
pub fn clear(id: Option<u64>) -> bool {
    let mut caption = caption();
    let shown = caption
        .1
        .as_ref()
        .is_some_and(|c| id.is_none_or(|id| c.id == id));
    if shown {
        caption.1 = None;
    }
    shown
}

/// The caption's line as the window shows it, while one is shown.
pub fn shown() -> Option<String> {
    let mut caption = caption();
    if caption
        .1
        .as_ref()
        .is_some_and(|c| c.until.is_some_and(|until| Instant::now() >= until))
    {
        caption.1 = None;
    }
    let shown = caption.1.as_ref()?;
    let text = shown.text.as_str();
    Some(match &shown.name {
        Some(name) => tr_with(
            "remote-caption_named",
            args!(name = name.as_str(), text = text),
        ),
        None => tr_with("remote-caption", args!(text = text)),
    })
}

/// The caption at the bottom of the homepage's canvas `canvas` points wide, while one is shown.
pub fn draw_home(ctx: &egui::Context, canvas: egui::Vec2) {
    let Some(line) = shown() else {
        return;
    };
    egui::Area::new(egui::Id::unique("remote-caption"))
        .order(egui::Order::Foreground)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(pos2(canvas.x / 2.0, canvas.y - 60.0))
        .constrain(false)
        .show(ctx, |area| {
            egui::Frame::new()
                .fill(palette::panel().gamma_multiply(0.95))
                .stroke(Stroke::new(2.0, palette::accent()))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(egui::Margin::symmetric(28, 16))
                .show(area, |ui| {
                    ui.set_max_width(canvas.x * 0.6);
                    // A caption taller than a third of the page scrolls inside its card.
                    egui::ScrollArea::vertical()
                        .max_height(canvas.y / 3.0)
                        .stick_to_bottom(false)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(line)
                                        .font(FontId::new(28.0, ui::bold()))
                                        .color(palette::text()),
                                )
                                .wrap(),
                            );
                        });
                });
        });
}
