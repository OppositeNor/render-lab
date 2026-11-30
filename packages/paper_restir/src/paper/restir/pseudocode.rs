//! The ReSTIR investigation's Python pseudo-code listings (pseudocode/): one per
//! algorithm a demonstration shows, each following the paper's algorithm its
//! `# source:` header names. Parsed by `Listing::parse` (lab/src/pseudocode.rs).

use lab::pseudocode::Listing;
use lab::utility::listings::PackageListings;

/// In the order the viewer lists them; each is the resource `paper_restir.listing/<name>`.
static LISTINGS: PackageListings =
    PackageListings::new("paper_restir", &["frame", "ris", "combine"]);

pub fn all() -> &'static [Listing] {
    LISTINGS.all()
}
