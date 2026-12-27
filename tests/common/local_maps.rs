//! Real maps to test with, which cannot be checked in.

use std::path::PathBuf;

/// The files with `extension` in the folder that `OMAP_TEST_MAPS` names, in order,
/// or none if it is not set.
///
/// # Panics
///
/// Panics if the folder has neither `.omap` nor `.ocd` files, as then the tests
/// that use it would check nothing.
pub fn local_maps(extension: &str) -> Vec<PathBuf> {
    let Some(folder) = std::env::var_os("OMAP_TEST_MAPS") else {
        return Vec::new();
    };
    let mut paths: Vec<_> = std::fs::read_dir(folder)
        .expect("OMAP_TEST_MAPS is a folder")
        .map(|entry| entry.expect("is listed").path())
        .collect();
    let has = |path: &PathBuf, extension| path.extension().is_some_and(|found| found == extension);
    assert!(
        paths
            .iter()
            .any(|path| has(path, "omap") || has(path, "ocd")),
        "OMAP_TEST_MAPS has no .omap or .ocd files"
    );
    paths.retain(|path| has(path, extension));
    paths.sort();
    paths
}
