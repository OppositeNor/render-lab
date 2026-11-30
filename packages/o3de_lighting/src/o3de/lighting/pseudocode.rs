//! The lighting investigation's Python pseudo-code listings (pseudocode/):
//! one per step a demonstration shows, each following the O3DE function its
//! `# source:` header names. Parsed by `Listing::parse` (lab/src/pseudocode.rs).

use lab::pseudocode::Listing;
use lab::utility::listings::PackageListings;

/// In the order the viewer lists them; each is the resource
/// `o3de/lighting/listing/<name>`.
static LISTINGS: PackageListings = PackageListings::new(
    "o3de_lighting",
    &[
        "forward-pass",
        "light-culling",
        "surface-setup",
        "occlusion",
        "decals",
        "decal-culling",
        "specular-ggx",
        "clear-coat",
        "clear-coat-specular",
        "diffuse-response",
        "transmission",
        "multiscatter",
        "brdf-texture",
        "simple-point-light",
        "cascades",
        "cascade-select",
        "fullscreen-shadow",
        "ibl-passes",
        "ibl-prefilter",
        "reflection-probes",
        "probe-specular",
        "ssao",
    ],
);

pub fn all() -> &'static [Listing] {
    LISTINGS.all()
}
