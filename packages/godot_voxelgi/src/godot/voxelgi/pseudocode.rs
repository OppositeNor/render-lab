//! The VoxelGI investigation's Python pseudo-code listings (pseudocode/): one
//! per step a demonstration shows, each following the Godot function its
//! `# source:` header names. Parsed by `Listing::parse` (lab/src/pseudocode.rs).

use lab::pseudocode::Listing;
use lab::utility::listings::PackageListings;

/// In the order the viewer lists them; each is the resource
/// `godot_voxelgi.listing/<name>`.
static LISTINGS: PackageListings = PackageListings::new(
    "godot_voxelgi",
    &[
        "frame",
        "begin-bake",
        "plot-face",
        "leaf-scan",
        "fixup",
        "pack-cell",
        "distance-field",
        "sort-cells",
        "compute-light",
        "raymarch",
        "second-bounce",
        "update-mipmaps",
        "dynamic-object",
        "cone-trace",
        "process-gi",
        "voxel-gi-compute",
        "compose",
    ],
);

pub fn all() -> &'static [Listing] {
    LISTINGS.all()
}
