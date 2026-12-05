//! Repository traits and SQLite/Postgres implementations.
//!
//! M0 stub: crate exists so the workspace layout in docs/17 §2 builds and tests.

#[cfg(test)]
mod tests {
    #[test]
    fn crate_builds() {
        assert_eq!(env!("CARGO_PKG_NAME"), "aimem-store");
    }
}
