//! The SSR investigation's Python pseudo-code listings (pseudocode/): one per
//! step a demonstration shows, each following the Godot function its
//! `# source:` header names. Parsed by `Listing::parse` (lab/src/pseudocode.rs).

use lab::pseudocode::Listing;
use lab::utility::listings::PackageListings;

/// In the order the viewer lists them; each is the resource
/// `godot_ssr.listing/<name>`.
static LISTINGS: PackageListings = PackageListings::new(
    "godot_ssr",
    &[
        "frame", "prepass", "pyramid", "trace", "validate", "blur", "compose",
    ],
);

pub fn all() -> &'static [Listing] {
    LISTINGS.all()
}
