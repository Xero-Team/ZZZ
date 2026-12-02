//! Tests for the PGO pipeline.

use super::*;

#[test]
fn the_llvm_banner_formats_both_report_the_same_major() {
    assert_eq!(
        llvm_major("rustc 1.95.0\nLLVM version: 23.1.1\n"),
        Some("23".to_owned())
    );
    assert_eq!(
        llvm_major("LLVM version 23.1.4\n  Optimized build.\n"),
        Some("23".to_owned())
    );
}

#[test]
fn an_unrelated_banner_reports_no_version() {
    assert_eq!(llvm_major("llvm-profdata 23\n"), None);
}
