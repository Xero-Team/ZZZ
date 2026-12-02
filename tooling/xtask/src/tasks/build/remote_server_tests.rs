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

/// Builds a manifest for one archive whose recorded hash is deliberately
/// wrong, so `is_complete` can only accept it by skipping the hash.
fn manifest_that_only_the_fast_path_accepts(
    directory: &Path,
    target: Target,
    bytes: Option<u64>,
    modified_at_nanos: Option<u64>,
) -> Manifest {
    let file = archive_file(target);
    let metadata = fs::metadata(directory.join(&file)).expect("archive metadata");
    Manifest {
        schema_version: SCHEMA_VERSION,
        fingerprint: "test".to_owned(),
        commit: "test".to_owned(),
        dirty: false,
        rustc: "test".to_owned(),
        host: "test".to_owned(),
        created_at_unix: 0,
        requested: vec![target.triple().to_owned()],
        archives: vec![Archive {
            triple: target.triple().to_owned(),
            os: embed_os(target.platform()).to_owned(),
            arch: target.arch().as_str().to_owned(),
            file,
            sha256: "00".repeat(32),
            bytes: bytes.unwrap_or(metadata.len()),
            modified_at_nanos,
        }],
        skipped: Vec::new(),
    }
}

#[test]
fn a_matching_timestamp_skips_the_hash() {
    let directory = tempfile::tempdir().expect("temp dir");
    let target = Target::LinuxX86_64Musl;
    let path = directory.path().join(archive_file(target));
    fs::write(&path, b"archive").expect("archive");
    let modified = modified_at_nanos(&fs::metadata(&path).expect("metadata"));

    let manifest =
        manifest_that_only_the_fast_path_accepts(directory.path(), target, None, modified);
    write_manifest(directory.path(), &manifest).expect("manifest");
    assert!(is_complete(directory.path(), &[target]).expect("check"));

    // A record without a timestamp cannot skip the hash, so the wrong
    // checksum in the same manifest is what decides.
    let manifest = manifest_that_only_the_fast_path_accepts(directory.path(), target, None, None);
    write_manifest(directory.path(), &manifest).expect("manifest");
    assert!(!is_complete(directory.path(), &[target]).expect("check"));
}

#[test]
fn a_size_mismatch_is_not_reused() {
    let directory = tempfile::tempdir().expect("temp dir");
    let target = Target::LinuxX86_64Musl;
    let path = directory.path().join(archive_file(target));
    fs::write(&path, b"archive").expect("archive");
    let modified = modified_at_nanos(&fs::metadata(&path).expect("metadata"));

    let manifest =
        manifest_that_only_the_fast_path_accepts(directory.path(), target, Some(1), modified);
    write_manifest(directory.path(), &manifest).expect("manifest");
    assert!(!is_complete(directory.path(), &[target]).expect("check"));
}
