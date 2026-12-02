//! Tests for the remote-server matrix cache.

use super::*;

#[test]
fn the_matrix_is_exactly_the_embedded_targets() {
    assert_eq!(MATRIX.len(), 8);
    for target in MATRIX {
        if target.platform() == Platform::Linux {
            assert!(target.is_musl());
        }
    }
}

#[test]
fn archive_names_match_the_embed_contract() {
    assert_eq!(
        archive_file(Target::LinuxX86_64Musl),
        "zzz-remote-server-linux-x86_64.gz"
    );
    assert_eq!(
        archive_file(Target::WindowsAarch64),
        "zzz-remote-server-windows-aarch64.zip"
    );
    assert_eq!(
        archive_file(Target::MacAarch64),
        "zzz-remote-server-macos-aarch64.gz"
    );
}

#[test]
fn only_matrix_targets_parse() {
    assert!(parse_target("x86_64-unknown-linux-musl").is_ok());
    assert!(parse_target("aarch64-apple-darwin").is_ok());
    assert!(parse_target("x86_64-unknown-linux-gnu").is_err());
}

#[test]
fn fingerprint_changes_with_the_schema_tag() {
    let mut first = Fnv1a::new();
    first.write(b"remote-server-v4");
    let mut second = Fnv1a::new();
    second.write(b"remote-server-v5");
    assert_ne!(first.finish(), second.finish());
}

#[test]
fn a_host_without_the_cross_toolchain_gets_a_different_cache() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the xtask crate lives two levels below the workspace");
    let full = Capabilities {
        cross: true,
        msvc: true,
    };
    let without_cross = Capabilities {
        cross: false,
        ..full
    };
    let without_msvc = Capabilities {
        msvc: false,
        ..full
    };
    let with_cross = layout_for(workspace, full).expect("layout").fingerprint;
    let cross_missing = layout_for(workspace, without_cross)
        .expect("layout")
        .fingerprint;
    let msvc_missing = layout_for(workspace, without_msvc)
        .expect("layout")
        .fingerprint;
    assert_ne!(with_cross, cross_missing);
    assert_ne!(with_cross, msvc_missing);
    assert_ne!(cross_missing, msvc_missing);
}
