//! A package's pseudo-code listings (its `listing/<name>` resources), parsed
//! once, and the selftest's check that each cites its sources and
//! demonstration.

use crate::demo::Demos;
use crate::pseudocode::Listing;
use crate::resources;
use crate::shot::DemoId;
use crate::sources::SourceIndex;
use std::sync::OnceLock;

/// The listings `<package>.listing/<name>` of `names`, in the order the viewer lists them, e.g.
/// `static LISTINGS: PackageListings = PackageListings::new("<package>", &["frame", …]);`.
pub struct PackageListings {
    package: &'static str,
    names: &'static [&'static str],
    listings: OnceLock<Vec<Listing>>,
}

impl PackageListings {
    pub const fn new(package: &'static str, names: &'static [&'static str]) -> PackageListings {
        PackageListings {
            package,
            names,
            listings: OnceLock::new(),
        }
    }

    pub fn all(&self) -> &[Listing] {
        self.listings.get_or_init(|| {
            self.names
                .iter()
                .map(|name| {
                    Listing::parse(
                        name,
                        resources::get(&format!("{}.listing/{name}", self.package)).text(),
                    )
                })
                .collect()
        })
    }
}

/// The listings that cite a source the index lacks, or no demonstration of `demos`.
pub fn unsourced<'a>(listings: &'a [Listing], index: &SourceIndex, demos: &[&str]) -> Vec<&'a str> {
    listings
        .iter()
        .filter(|l| {
            !index.entries.contains_key(&l.source)
                || l.demo.as_deref().is_none_or(|d| !demos.contains(&d))
        })
        .map(|l| l.name)
        .collect()
}

/// The demonstrations of `demos` whose file names no listing.
pub fn without_listing(files: &Demos, demos: &[&'static str]) -> Vec<&'static str> {
    demos
        .iter()
        .copied()
        .filter(|&d| files.spec(DemoId::new(d)).listing.is_none())
        .collect()
}
