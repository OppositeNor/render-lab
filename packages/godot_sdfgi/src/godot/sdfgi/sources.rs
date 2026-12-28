//! The SDFGI investigation's source index (source-index.json): every Godot
//! file, symbol, and line the viewer cites, written by source_index.py from
//! the checkout. Each line is found by its token and its text hashed when the
//! index is written; regenerate it from the checkout to refresh them.

use lab::utility::sources::PackageIndex;

pub static INDEX: PackageIndex = PackageIndex::new("godot_sdfgi.source-index");
