//! The DDGI investigation's Python pseudo-code listings (pseudocode/): one per
//! step a demonstration shows, each following the paper's step its `# source:`
//! header names. Parsed by `Listing::parse` (lab/src/pseudocode.rs).

use lab::pseudocode::Listing;
use lab::utility::listings::PackageListings;

/// In the order the viewer lists them; each is the resource `paper_ddgi.listing/<name>`.
static LISTINGS: PackageListings =
    PackageListings::new("paper_ddgi", &["frame", "update", "query"]);

pub fn all() -> &'static [Listing] {
    LISTINGS.all()
}
