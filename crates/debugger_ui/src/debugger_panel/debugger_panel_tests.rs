    use super::{previous_historic_snapshot_index, scenario_definition_row};

    #[test]
    fn scenario_definition_row_prefers_the_last_matching_label() {
        let content = r#"[
  { "label": "Debug App", "program": "old" },
  { "label": "Other", "program": "other" },
  { "label": "Debug App", "program": "new" }
]"#;

        assert_eq!(scenario_definition_row(content, "Debug App"), Some(3));
    }

    #[test]
    fn scenario_definition_row_matches_the_complete_label() {
        let content = r#"[
  { "label": "Debug App", "program": "target" },
  { "label": "Debug App Extended", "program": "other" }
]"#;

        assert_eq!(scenario_definition_row(content, "Debug App"), Some(1));
    }

    #[test]
    fn scenario_definition_row_matches_escaped_labels() {
        let content = r#"[
  { "label": "Debug \"App\"", "program": "target" }
]"#;

        assert_eq!(scenario_definition_row(content, "Debug \"App\""), Some(1));
    }

    #[test]
    fn previous_historic_snapshot_respects_history_boundaries() {
        assert_eq!(previous_historic_snapshot_index(None, 0), None);
        assert_eq!(previous_historic_snapshot_index(None, 3), Some(2));
        assert_eq!(previous_historic_snapshot_index(Some(2), 3), Some(1));
        assert_eq!(previous_historic_snapshot_index(Some(0), 3), None);
    }
