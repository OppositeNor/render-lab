//! The homepage's Packages page: every package the lab found (src/packages.rs), those that need attention first,
//! each a glass row with its name, its
//! author and license, a line on what it holds, and its status. An active package lists the dependencies its library
//! does without, a missing narration package with its Download (narration.rs); a waiting one, each package it misses
//! and why; a refused one, the error. Back and Esc return to the title.

use super::narration::WatchButton;
use super::*;
use crate::packages::{Missing, Package, Status, Why};

/// The rows' width at most, and their room from the page's edges and from each other, at the 1080p reference.
const WIDTH: f32 = 1400.0;
const MARGIN: f32 = 40.0;
const GAP: f32 = 18.0;

/// The badge colours of a package that waits and of one refused (an active one's is the accent).
const WAITING: Color32 = Color32::from_rgb(232, 176, 74);
const REFUSED: Color32 = Color32::from_rgb(232, 106, 106);

/// One package as the page lists it: mounted (with its library's status), waiting, or refused by name.
enum Entry {
    Mounted(&'static Package, Status<()>),
    Waiting(&'static Package, &'static [Missing]),
    Refused(&'static str, &'static str),
}

impl Entry {
    fn name(&self) -> &'static str {
        match self {
            Entry::Mounted(p, _) | Entry::Waiting(p, _) => &p.name,
            Entry::Refused(name, _) => name,
        }
    }
}

/// Every package, those that need attention first: the refused, then the waiting, then the active ones (each group
/// in the packages' order).
fn entries() -> Vec<Entry> {
    let mounted = resources::packages()
        .iter()
        .map(|p| Entry::Mounted(p, crate::packages::status(p)));
    let waiting = resources::waiting()
        .iter()
        .map(|(p, missing)| Entry::Waiting(p, missing.as_slice()));
    let refused = resources::refused()
        .iter()
        .map(|(name, error)| Entry::Refused(name.as_str(), error.as_str()));
    let mut entries: Vec<Entry> = mounted.chain(waiting).chain(refused).collect();
    entries.sort_by_key(|e| match e {
        Entry::Refused(..) | Entry::Mounted(_, Status::Refused(_)) => 0,
        Entry::Waiting(..) | Entry::Mounted(_, Status::Wait(_)) => 1,
        Entry::Mounted(_, Status::Active { .. }) => 2,
    });
    entries
}

/// Why a package another needs is missing, in the current language.
fn reason(missing: &Missing) -> String {
    let name = missing.name.as_str();
    match &missing.why {
        Why::NotInstalled => tr_with("packages-missing_not_installed", args!(name = name)),
        Why::Waiting => tr_with("packages-missing_waiting", args!(name = name)),
        Why::Refused => tr_with("packages-missing_refused", args!(name = name)),
        Why::Cycle(path) => tr_with(
            "packages-missing_cycle",
            args!(name = name, path = path.join(" → ")),
        ),
        Why::Required => tr_with("packages-missing_required", args!(name = name)),
        Why::Unbuilt => tr_with("packages-missing_unbuilt", args!(name = name)),
    }
}

/// A line on what `package` holds: its `description-text` (from its mounted text tables, or its built ones when it
/// waits, or its source's when the cook wrote it a manifest alone; when they hold it); else its first series' summary; else, for a narration package, the lab's line naming
/// the package it narrates.
fn description(package: &Package, language: &str) -> Option<String> {
    let mounted = resources::find(&format!("{}.text/en", package.name)).is_some();
    let text = |key: &String| match mounted {
        true => crate::i18n::try_package_text(&package.name, key).map(String::from),
        false => crate::i18n::unmounted_text(package, key),
    };
    if let Some(text) = package.description.as_ref().and_then(text) {
        return Some(text);
    }
    if let Some(series) = package.series.first() {
        return Some(series.summary_in(language).to_string());
    }
    let narrated = package.name.strip_suffix("_narration")?;
    Some(tr_with(
        "packages-narration_description",
        args!(package = narrated),
    ))
}

/// Why a package was refused, in monospace (a manifest's parse error points at its column), wrapped to the row.
fn error_line(ui: &mut egui::Ui, error: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(error)
                .font(FontId::new(24.0, FontFamily::Monospace))
                .color(palette::text_faint()),
        )
        .wrap(),
    );
}

/// Text of `size` points, wrapped to the row.
fn line(ui: &mut egui::Ui, text: &str, size: f32, color: Color32) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(FontId::new(size, FontFamily::Proportional))
                .color(color),
        )
        .wrap(),
    );
}

impl Home {
    /// The Packages page: its heading and Back, then a scrolling list of every package.
    pub(super) fn draw_packages(
        &mut self,
        ctx: &egui::Context,
        ink: &ui::Ink,
        canvas: Vec2,
    ) -> Option<Choice> {
        self.page_header(ctx, ink, canvas, tr("home-packages"));
        let width = (canvas.x - 2.0 * MARGIN).min(WIDTH);
        let top = 130.0;
        let height = canvas.y - top - 100.0;
        let language = self.model.applied().language.code();
        let mut choice = None;
        egui::Area::new(egui::Id::unique("home-packages"))
            .fixed_pos(pos2((canvas.x - width) / 2.0, top))
            .fade_in(false)
            .constrain(false)
            .show(ctx, |ui| {
                ui.set_width(width);
                // The list keeps the page's height whatever it holds, and scrolls when it holds more.
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .min_scrolled_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(width - ui.spacing().scroll.allocated_width());
                        ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
                        for entry in entries() {
                            choice = self.package_row(ui, ink, &entry, language).or(choice);
                            ui.add_space(GAP);
                        }
                    });
            });
        ink.text(
            pos2(40.0, canvas.y - 58.0),
            Align2::LEFT_TOP,
            tr("home-fields_esc_hint"),
            24.0,
            FontFamily::Proportional,
            palette::text_faint(),
        );
        choice
    }

    /// One package's row: its name and status badge, its author and license, its description, and what its status
    /// says (the dependencies it does without, what it waits for, or the error).
    fn package_row(
        &mut self,
        ui: &mut egui::Ui,
        ink: &ui::Ink,
        entry: &Entry,
        language: &str,
    ) -> Option<Choice> {
        let mut choice = None;
        let frame = egui::Frame::new()
            .fill(palette::theme().smoke)
            .corner_radius(CornerRadius::same(20))
            .inner_margin(egui::Margin::symmetric(28, 18));
        let row = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            self.row_heading(ui, ink, entry);
            match entry {
                Entry::Mounted(package, status) => {
                    package_lines(ui, package, language);
                    match status {
                        Status::Active { unavailable, .. } => {
                            choice = self.unavailable_lines(ui, ink, package, unavailable);
                        }
                        Status::Wait(missing) => missing_lines(ui, missing),
                        Status::Refused(error) => error_line(ui, error),
                    }
                }
                Entry::Waiting(package, missing) => {
                    package_lines(ui, package, language);
                    missing_lines(ui, missing);
                }
                Entry::Refused(_, error) => error_line(ui, error),
            }
        });
        self.view
            .widgets
            .push((format!("package:{}", entry.name()), row.response.rect));
        choice
    }

    /// A row's first line: the package's name, and its status as a badge after it.
    fn row_heading(&mut self, ui: &mut egui::Ui, ink: &ui::Ink, entry: &Entry) {
        let (label, color) = match entry {
            Entry::Mounted(_, Status::Active { .. }) => {
                (tr("packages-status_active"), palette::accent())
            }
            Entry::Mounted(_, Status::Wait(_)) | Entry::Waiting(..) => {
                (tr("packages-status_waiting"), WAITING)
            }
            Entry::Mounted(_, Status::Refused(_)) | Entry::Refused(..) => {
                (tr("packages-status_refused"), REFUSED)
            }
        };
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(entry.name())
                    .font(FontId::new(30.0, ui::bold()))
                    .color(palette::text()),
            );
            ui.add_space(12.0);
            // The badge: its label in a rounded outline of its colour.
            let size = ink.measure(label, 24.0, ui::bold()) + vec2(24.0, 8.0);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(12),
                Stroke::new(2.0, color),
                StrokeKind::Inside,
            );
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::new(24.0, ui::bold()),
                color,
            );
        });
    }

    /// The dependencies an active package's library does without, each a line; a missing narration package, with
    /// its Download (or the download's progress, or Restart) beside it.
    fn unavailable_lines(
        &mut self,
        ui: &mut egui::Ui,
        ink: &ui::Ink,
        package: &'static Package,
        unavailable: &[String],
    ) -> Option<Choice> {
        let mut choice = None;
        for name in unavailable {
            ui.horizontal(|ui| {
                line(
                    ui,
                    &tr_with("packages-unavailable", args!(name = name.as_str())),
                    24.0,
                    palette::text_dim(),
                );
                if *name != crate::install::narration_name(&package.name) {
                    return;
                }
                // Its narration package: the homepage's download, as the selection page offers it.
                let offer = self.download_button(&package.name);
                let (label, enabled) = match &offer {
                    WatchButton::Watch => return,
                    WatchButton::Download(_) => (tr("home-download_narration").to_string(), true),
                    WatchButton::Busy(label) => (label.clone(), false),
                    WatchButton::Restart => (tr("home-restart_to_watch").to_string(), true),
                };
                // The button fits its label, a gap after the line.
                let size = vec2(ink.measure(&label, 24.0, ui::bold()).x + 48.0, 46.0);
                ui.add_space(16.0);
                let button = glass_button(ui, size, &label, 24.0, enabled);
                self.view
                    .widgets
                    .push((format!("download:{}", package.name), button.rect));
                match (button.clicked(), offer) {
                    (true, WatchButton::Download(url)) => self.start_install(&package.name, url),
                    (true, WatchButton::Restart) => choice = Some(Choice::Restart),
                    _ => {}
                }
            });
        }
        choice
    }
}

/// A read package's author and license, and its description.
fn package_lines(ui: &mut egui::Ui, package: &Package, language: &str) {
    let author = tr_with(
        "packages-author",
        args!(
            author = package.author.as_str(),
            license = package.license.as_str()
        ),
    );
    line(ui, &author, 24.0, palette::text_faint());
    if let Some(description) = description(package, language) {
        line(ui, &description, 24.0, palette::text_dim());
    }
}

/// What a waiting package misses, a line each.
fn missing_lines(ui: &mut egui::Ui, missing: &[Missing]) {
    for m in missing {
        line(ui, &reason(m), 24.0, WAITING);
    }
}
