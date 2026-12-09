//! Tests for project_search.rs.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use super::*;

#[test]
fn open_resources_prefers_vfs_identity() {
    let resource_id = ResourceId::new(vfs::MountId::new(1), 2, 0);
    let legacy_entry_id = ProjectEntryId::from_proto(3);
    let mut open_resources = OpenResources::default();
    open_resources.resource_ids.insert(resource_id);
    open_resources.entry_ids.insert(legacy_entry_id);

    assert!(open_resources.contains(Some(resource_id), ProjectEntryId::from_proto(999),));
    assert!(open_resources.contains(None, legacy_entry_id));
    assert!(!open_resources.contains(None, ProjectEntryId::from_proto(999)));
}
