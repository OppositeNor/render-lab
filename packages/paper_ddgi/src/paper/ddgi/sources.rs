//! The DDGI investigation's citation index (source-index.json): every section,
//! page, and equation or figure of the paper the viewer cites, the lines of its
//! supplemental reference code, and the works its story cites, written by
//! source_index.py from the PDF and the supplement.

use lab::utility::sources::PackageIndex;

pub static INDEX: PackageIndex = PackageIndex::new("paper_ddgi.source-index");
