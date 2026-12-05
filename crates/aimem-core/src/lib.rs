//! Logic: extraction, dedupe/merge, retrieval, lifecycle. Depends on traits, not implementations.
//!
//! M0 stub: crate exists so the workspace layout in docs/17 §2 builds and tests.

#[cfg(test)]
mod tests {
    #[test]
    fn crate_builds() {
        assert_eq!(env!("CARGO_PKG_NAME"), "aimem-core");
    }
}
