//! The dock's Sliders tab for each demonstration of the DDGI investigation,
//! built from the lab's dock kit (lab/src/controls.rs).

use super::shot::Demo;
use crate::paper::ddgi::text::tr;
use egui::Ui;
use lab::controls::Dock;

/// The value groups a demonstration shows, in order.
fn groups(demo: Demo) -> &'static [&'static str] {
    match demo {
        Demo::Chebyshev => &["chebyshev"],
        Demo::Rays | Demo::Update | Demo::Atlas | Demo::Octahedral => {
            &["pick", "ddgi", "show", "light", "grid"]
        }
        Demo::Weights | Demo::Divergence => &["pick", "weights", "ddgi", "show", "light", "grid"],
        Demo::Room | Demo::Reference | Demo::Probes | Demo::Bounces => {
            &["ddgi", "weights", "show", "light", "grid", "pick"]
        }
    }
}

/// One group of values, with its title and hint.
fn group(dock: &mut Dock, ui: &mut Ui, label: &str) {
    let (title, hint) = match label {
        "ddgi" => (tr("controls-ddgi"), tr("hints-ddgi")),
        "weights" => (tr("controls-weights"), tr("hints-weights")),
        "show" => (tr("controls-view_group"), tr("hints-view")),
        "light" => (tr("controls-light"), tr("hints-light")),
        "grid" => (tr("controls-grid"), tr("hints-grid")),
        "chebyshev" => (tr("controls-chebyshev"), tr("hints-chebyshev")),
        _ => (tr("controls-pick"), tr("hints-pick")),
    };
    dock.values(ui, title, Some(hint), label);
}

pub fn parameters(dock: &mut Dock, ui: &mut Ui) {
    let demo = Demo::of(dock.state.demo);
    dock.camera(ui);
    for label in groups(demo) {
        group(dock, ui, label);
    }
}
