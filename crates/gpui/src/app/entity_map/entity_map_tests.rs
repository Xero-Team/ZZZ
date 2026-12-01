    use crate::EntityMap;
    use collections::FxHashSet;

    struct TestEntity {
        pub i: i32,
    }

    #[test]
    fn test_accessed_entity_scopes() {
        let mut entity_map = EntityMap::new();
        let slot = entity_map.reserve::<TestEntity>();
        let first = entity_map.insert(slot, TestEntity { i: 1 });
        let slot = entity_map.reserve::<TestEntity>();
        let second = entity_map.insert(slot, TestEntity { i: 2 });
        entity_map.clear_accessed();

        entity_map.read(&first);
        entity_map.push_access_scope();
        entity_map.read(&first);
        entity_map.push_access_scope();
        entity_map.read(&second);
        let inner = entity_map.pop_access_scope();
        let outer = entity_map.pop_access_scope();

        assert_eq!(inner, FxHashSet::from_iter([second.entity_id()]));
        let both = FxHashSet::from_iter([first.entity_id(), second.entity_id()]);
        assert_eq!(outer, both);
        assert_eq!(entity_map.take_accessed(), both);

        drop(second);
        entity_map.take_dropped();
        entity_map.extend_accessed(both);
        assert_eq!(
            entity_map.take_accessed(),
            FxHashSet::from_iter([first.entity_id()]),
            "a released entity shouldn't be recorded again"
        );
    }

    #[test]
    fn test_entity_map_slot_assignment_before_cleanup() {
        // Tests that slots are not re-used before take_dropped.
        let mut entity_map = EntityMap::new();

        let slot = entity_map.reserve::<TestEntity>();
        entity_map.insert(slot, TestEntity { i: 1 });

        let slot = entity_map.reserve::<TestEntity>();
        entity_map.insert(slot, TestEntity { i: 2 });

        let dropped = entity_map.take_dropped();
        assert_eq!(dropped.len(), 2);

        assert_eq!(
            dropped
                .into_iter()
                .map(|(_, entity)| entity.downcast::<TestEntity>().unwrap().i)
                .collect::<Vec<i32>>(),
            vec![1, 2],
        );
    }

    #[test]
    fn test_entity_map_weak_upgrade_before_cleanup() {
        // Tests that weak handles are not upgraded before take_dropped
        let mut entity_map = EntityMap::new();

        let slot = entity_map.reserve::<TestEntity>();
        let handle = entity_map.insert(slot, TestEntity { i: 1 });
        let weak = handle.downgrade();
        drop(handle);

        let strong = weak.upgrade();
        assert_eq!(strong, None);

        let dropped = entity_map.take_dropped();
        assert_eq!(dropped.len(), 1);

        assert_eq!(
            dropped
                .into_iter()
                .map(|(_, entity)| entity.downcast::<TestEntity>().unwrap().i)
                .collect::<Vec<i32>>(),
            vec![1],
        );
    }

    #[test]
    fn test_leak_detector_snapshot_no_leaks() {
        let mut entity_map = EntityMap::new();

        let slot = entity_map.reserve::<TestEntity>();
        let pre_existing = entity_map.insert(slot, TestEntity { i: 1 });

        let snapshot = entity_map.leak_detector_snapshot();

        let slot = entity_map.reserve::<TestEntity>();
        let temporary = entity_map.insert(slot, TestEntity { i: 2 });
        drop(temporary);

        entity_map.assert_no_new_leaks(&snapshot);

        drop(pre_existing);
    }

    #[test]
    #[should_panic(expected = "New entity leaks detected since snapshot")]
    fn test_leak_detector_snapshot_detects_new_leak() {
        let mut entity_map = EntityMap::new();

        let slot = entity_map.reserve::<TestEntity>();
        let pre_existing = entity_map.insert(slot, TestEntity { i: 1 });

        let snapshot = entity_map.leak_detector_snapshot();

        let slot = entity_map.reserve::<TestEntity>();
        let leaked = entity_map.insert(slot, TestEntity { i: 2 });

        // `leaked` is still alive, so this should panic.
        entity_map.assert_no_new_leaks(&snapshot);

        drop(pre_existing);
        drop(leaked);
    }
