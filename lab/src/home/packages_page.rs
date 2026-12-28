//! Select a package on the left to read its metadata, status and dependencies on the right.
//! Refused and waiting packages come first. Missing narration can be downloaded from the details.

use super::narration::WatchButton;
use super::*;
use crate::packages::{Missing, Package, Status, Why};

const ACTIVE: Color32 = Color32::from_rgb(80, 222, 132);
const INCOMPLETE: Color32 = Color32::from_rgb(255, 161, 62);
const INACTIVE: Color32 = Color32::from_rgb(246, 94, 94);

/// One package as the page lists it: mounted (with its library's status), waiting, or refused by name.
enum Entry {
    Mounted(&'static Package, Status<()>),
    Waiting(&'static Package, &'static [Missing]),
    Refused(&'static str, &'static str),
}

impl Entry {
    fn id(&self) -> &'static str {
        match self {
            Entry::Mounted(p, _) | Entry::Waiting(p, _) => &p.name,
            Entry::Refused(name, _) => name,
        }
    }

    fn display_name(&self) -> &'static str {
        match self {
            Entry::Mounted(p, _) | Entry::Waiting(p, _) => &p.display_name,
            Entry::Refused(id, _) => id,
        }
    }

    fn label(&self, size: f32) -> egui::text::LayoutJob {
        let mut job = egui::text::LayoutJob::default();
        job.append(
            self.display_name(),
            0.0,
            egui::TextFormat::simple(FontId::new(size, ui::bold()), palette::text()),
        );
        if self.display_name() != self.id() {
            job.append(
                &format!("\n{}", self.id()),
                0.0,
                egui::TextFormat::simple(
                    FontId::new(24.0, FontFamily::Proportional),
                    palette::text_dim(),
                ),
            );
        }
        job
    }

    fn status(&self, python: Option<bool>) -> (&'static str, Color32) {
        match self {
            Entry::Mounted(p, Status::Active { unavailable, .. }) => {
                let color = match python {
                    _ if !unavailable.is_empty() => INCOMPLETE,
                    _ if p.tools.is_empty() => ACTIVE,
                    None => palette::text_dim(),
                    Some(true) => ACTIVE,
                    Some(false) => INCOMPLETE,
                };
                (tr("packages-status_active"), color)
            }
            Entry::Mounted(_, Status::Wait(_)) | Entry::Waiting(..) => {
                (tr("packages-status_waiting"), INACTIVE)
            }
            Entry::Mounted(_, Status::Refused(_)) | Entry::Refused(..) => {
                (tr("packages-status_refused"), INACTIVE)
            }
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
    /// Both columns scroll independently, so a long report leaves the list in place.
    pub(super) fn draw_packages(
        &mut self,
        ctx: &egui::Context,
        ink: &ui::Ink,
        canvas: Vec2,
    ) -> Option<Choice> {
        self.page_header(ctx, ink, canvas, tr("home-packages"));
        let list = Rect::from_min_max(
            pos2(40.0, 130.0),
            pos2(40.0 + (canvas.x * 0.36).min(620.0), canvas.y - 90.0),
        );
        let detail = Rect::from_min_max(
            pos2(list.right() + 24.0, list.top()),
            pos2(canvas.x - 40.0, list.bottom()),
        );
        for rect in [list, detail] {
            glass_panel(ink.painter, rect, 18, true);
        }

        self.poll_python();
        let entries = entries();
        self.column_area(
            ctx,
            "home-packages",
            list,
            tr("packages-list"),
            |home, ui| {
                for (index, entry) in entries.iter().enumerate() {
                    let selected = index == home.model.package();
                    let (_, color) = entry.status(home.model.python_available());
                    let dot = egui::Atom::paint(Vec2::splat(28.0), move |ui, args| {
                        ui.painter().circle_filled(args.rect.center(), 9.0, color);
                    });
                    let row = egui::Button::selectable(selected, entry.label(26.0))
                        .right_text(dot)
                        .wrap()
                        .min_size(vec2(ui.available_width(), 74.0));
                    let button = ui.add(row);
                    home.view
                        .widgets
                        .push((format!("package:{}", entry.id()), button.rect));
                    if button.clicked() {
                        home.send(HomeMsg::PickPackage(index));
                    }
                }
            },
        );
        let mut choice = None;
        if let Some(entry) = entries.get(self.model.package()) {
            let id = format!("home-package-detail:{}", entry.id());
            self.column_area(ctx, &id, detail, tr("packages-details"), |home, ui| {
                choice = home.package_details(ui, ink, entry);
            });
        }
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

    fn package_details(
        &mut self,
        ui: &mut egui::Ui,
        ink: &ui::Ink,
        entry: &Entry,
    ) -> Option<Choice> {
        ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
        self.package_heading(ui, ink, entry);
        let language = self.model.applied().language.code();
        match entry {
            Entry::Mounted(package, status) => {
                package_lines(ui, package, language);
                match status {
                    Status::Active { unavailable, .. } => {
                        for key in &package.tools {
                            let name = format!("{}.{key}", package.name);
                            let (message, color) = match self.model.python_available() {
                                None => (
                                    tr_with(
                                        "packages-python_checking",
                                        args!(name = name.as_str()),
                                    ),
                                    palette::text_dim(),
                                ),
                                Some(false) => (
                                    tr_with("packages-python_missing", args!(name = name.as_str())),
                                    INCOMPLETE,
                                ),
                                Some(true) => (
                                    tr_with("packages-python_ready", args!(name = name.as_str())),
                                    palette::text(),
                                ),
                            };
                            line(ui, &message, 24.0, color);
                        }
                        self.integration_controls(ui, ink, package);
                        return self.unavailable_lines(ui, ink, package, unavailable);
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
        None
    }

    fn integration_controls(&mut self, ui: &mut egui::Ui, ink: &ui::Ink, package: &Package) {
        use crate::packages::integration::{Format, PreviewError};
        let clients = &package.integrations;
        let heading = match clients.as_slice() {
            [] => return,
            [only] => i18n::try_package_text(&package.name, &only.title).unwrap_or(&only.key),
            _ => tr("packages-integrations"),
        };
        ui.add_space(20.0);
        ui.label(
            RichText::new(heading)
                .font(FontId::new(26.0, ui::bold()))
                .color(palette::text()),
        );
        if clients.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                for (i, client) in clients.iter().enumerate() {
                    let title =
                        i18n::try_package_text(&package.name, &client.title).unwrap_or(&client.key);
                    let row = egui::Button::selectable(
                        self.model.integration() == i,
                        RichText::new(title).size(24.0),
                    )
                    .min_size(vec2(110.0, 46.0));
                    let button = ui.add(row);
                    self.view
                        .widgets
                        .push((format!("integration:{}", client.key), button.rect));
                    if button.clicked() {
                        self.send(HomeMsg::PickIntegration(i));
                    }
                }
            });
        }
        let Some(client) = package.integrations.get(self.model.integration()) else {
            return;
        };
        let Some(exe) = std::env::current_exe()
            .ok()
            .and_then(|p| p.into_os_string().into_string().ok())
            .filter(|path| !path.chars().any(char::is_control))
        else {
            error_line(ui, tr("packages-path_error"));
            return;
        };
        let text = match client.preview(&package.name, &exe) {
            Ok(text) => text,
            Err(PreviewError::MissingPrompt) => {
                error_line(ui, tr("packages-prompt_missing"));
                return;
            }
            Err(PreviewError::InvalidPath) => {
                error_line(ui, tr("packages-setup_path_error"));
                return;
            }
        };
        let label = match (&client.prompt, &client.format) {
            (Some(_), _) => tr("packages-copy_prompt"),
            (_, Format::Command(_)) => tr("packages-copy_command"),
            (_, Format::Json(_)) => tr("packages-copy_json"),
        };
        let size = ink.measure(label, 24.0, ui::bold()).x + 48.0;
        let button = glass_button(
            ui,
            vec2(size, 46.0),
            label,
            24.0,
            self.clipboard_transfer.is_none(),
        );
        self.view
            .widgets
            .push(("copy-integration".into(), button.rect));
        if button.clicked() {
            self.send(HomeMsg::CopyIntegration(text.clone()));
        }
        let font = if client.prompt.is_some() {
            FontFamily::Proportional
        } else {
            FontFamily::Monospace
        };
        egui::Frame::new()
            .fill(Color32::from_black_alpha(70))
            .corner_radius(10)
            .inner_margin(14)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.add(
                    egui::Label::new(
                        RichText::new(&text)
                            .font(FontId::new(24.0, font))
                            .color(palette::text()),
                    )
                    .wrap(),
                );
            });
    }

    fn package_heading(&mut self, ui: &mut egui::Ui, ink: &ui::Ink, entry: &Entry) {
        let (label, color) = entry.status(self.model.python_available());
        ui.horizontal_wrapped(|ui| {
            let name = ui.label(entry.label(32.0));
            self.view
                .widgets
                .push((format!("package-detail:{}", entry.id()), name.rect));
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
            ui.vertical(|ui| {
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
                // Keep the action below the dependency even when its name wraps.
                let size = vec2(ink.measure(&label, 24.0, ui::bold()).x + 48.0, 46.0);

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

fn package_lines(ui: &mut egui::Ui, package: &Package, language: &str) {
    let mut field = |label: &str, value: &str| {
        ui.add_space(18.0);
        ui.label(
            RichText::new(label)
                .font(FontId::new(24.0, ui::bold()))
                .color(palette::text_dim()),
        );
        line(ui, value, 26.0, palette::text());
    };
    field(tr("packages-author"), &package.author);
    if let Some(description) = description(package, language) {
        field(tr("packages-description"), &description);
    }
    field(tr("packages-license"), &package.license);
    ui.add_space(20.0);
}

/// What a waiting package misses, a line each.
fn missing_lines(ui: &mut egui::Ui, missing: &[Missing]) {
    for m in missing {
        line(ui, &reason(m), 24.0, INACTIVE);
    }
}
