//! Files' identity.

use std::fs::Metadata;

/// Whether `a` and `b` are the metadata of one file (the same device and inode on Unix); `false` where the platform
/// does not tell (Windows).
pub fn same_file(a: &Metadata, b: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        a.dev() == b.dev() && a.ino() == b.ino()
    }
    #[cfg(not(unix))]
    {
        let _ = (a, b);
        false
    }
}
