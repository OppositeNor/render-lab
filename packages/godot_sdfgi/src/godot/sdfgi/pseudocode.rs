//! The SDFGI investigation's Python pseudo-code listings (pseudocode/): one per
//! step a demonstration shows, each following the Godot function its
//! `# source:` header names. Parsed by `Listing::parse` (lab/src/pseudocode.rs).

use lab::pseudocode::Listing;
use lab::utility::listings::PackageListings;

/// In the order the viewer lists them; each is the resource
/// `godot_sdfgi.listing/<name>`.
static LISTINGS: PackageListings = PackageListings::new(
    "godot_sdfgi",
    &[
        "frame",
        "cascade-update",
        "regions",
        "voxelize",
        "jump-flood",
        "store",
        "occlusion",
        "direct-light",
        "shadow-march",
        "probe-rays",
        "probe-store",
        "screen-pass",
    ],
);

pub fn all() -> &'static [Listing] {
    LISTINGS.all()
}
