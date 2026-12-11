//! The DDGI investigation (packages/paper_ddgi/src/paper/ddgi), built as the
//! paper_ddgi package's library. The lab opens it at run time and calls
//! `paper_ddgi_negotiate` (manifest.toml's `negotiate`), which hands the lab the
//! package's handles (lab's src/plugin.rs).

mod paper;

use lab::investigation::Investigation;
use lab::plugin::InvestigationsFn;

/// The package's investigations, as the lab lists them.
fn investigations() -> &'static [&'static dyn Investigation] {
    static ALL: [&dyn Investigation; 1] = [&paper::ddgi::DDGI];
    &ALL
}

// The package's negotiation function (manifest.toml's `negotiate`): it hands
// the lab its handles once the lab's interface version and build match its own.
// It does without its narration package (`optional`), which the homepage then offers to download.
lab::negotiate!(
    paper_ddgi_negotiate,
    ["investigations" => investigations as InvestigationsFn],
    optional ["paper_ddgi_narration"]
);
