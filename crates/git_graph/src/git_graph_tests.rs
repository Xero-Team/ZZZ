use std::assert_matches;

use super::*;
use anyhow::{Context, Result, bail};
use collections::{HashMap, HashSet};
use fs::FakeFs;
use git::Oid;
use git::repository::{CommitData, InitialGraphCommitData};
use gpui::{TestAppContext, UpdateGlobal};
use project::git_store::{GitStoreEvent, RepositoryEvent};
use project::{Project, TaskSourceKind, task_store::TaskSettingsLocation};
use rand::prelude::*;
use serde_json::json;
use settings::{SettingsStore, ThemeSettingsContent};
use smallvec::{SmallVec, smallvec};
use std::path::Path;
use std::sync::{Arc, Mutex};

fn fit_widths(
    widths: &[Pixels],
    available_width: Pixels,
    gap: Pixels,
    mut badge_width: impl FnMut(usize) -> Pixels,
) -> usize {
    let device_pixels = |width: Pixels| DevicePixels(width.to_i32());
    fitting_ref_count(
        widths.len(),
        device_pixels(available_width),
        device_pixels(gap),
        |chip| {
            device_pixels(match chip {
                RefChipMeasurement::Reference(index) => widths[index],
                RefChipMeasurement::Overflow(hidden_count) => badge_width(hidden_count),
            })
        },
    )
}

#[test]
fn test_ref_prefix_fitting() {
    let widths = [px(40.), px(50.), px(80.)];
    let fit = |width| fit_widths(&widths, px(width), px(4.), |_| px(20.));
    assert_eq!(fit(178.), 3);
    assert_eq!(fit(177.), 2);
    assert_eq!(fit(118.), 2);
    assert_eq!(fit(117.), 1);
    assert_eq!(fit(0.), 1);
    for ref_count in 0..=1 {
        assert_eq!(
            fitting_ref_count(ref_count, DevicePixels(0), DevicePixels(4), |_| {
                panic!("measured a chip with only {ref_count} references")
            }),
            ref_count
        );
    }

    // The full row fits, although two chips and the overflow badge do not.
    assert_eq!(fit_widths(&[px(10.); 3], px(38.), px(4.), |_| px(40.)), 3);
    // A long second ref must not be skipped to display a later short one.
    assert_eq!(
        fit_widths(&[px(10.), px(1000.), px(10.)], px(100.), px(4.), |_| px(
            20.
        )),
        1
    );

    let mut measured_counts = Vec::new();
    assert_eq!(
        fit_widths(&[px(10.); 12], px(55.), px(4.), |hidden_count| {
            measured_counts.push(hidden_count);
            if hidden_count >= 10 { px(30.) } else { px(10.) }
        }),
        3
    );
    assert!(measured_counts.contains(&10));
    assert!(measured_counts.contains(&9));
}

#[test]
fn test_ref_primary_preserves_remaining_order() {
    let mut refs = ["alpha", "tag: v1", "HEAD -> main", "beta"].map(SharedString::from);
    GitGraph::prioritize_head_ref(&mut refs, &Some("main".into()));
    assert_eq!(
        refs,
        ["HEAD -> main", "alpha", "tag: v1", "beta"].map(SharedString::from)
    );
    let original = refs.clone();
    GitGraph::prioritize_head_ref(&mut refs, &None);
    assert_eq!(refs, original);
    GitGraph::prioritize_head_ref(&mut [], &Some("main".into()));
}

fn init_test(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let settings_store = SettingsStore::test(cx);
        cx.set_global(settings_store);
        i18n::init(cx);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        git_ui::init(cx);
        project_panel::init(cx);
        init(cx);
    });
}

/// Generates a random commit DAG suitable for testing git graph rendering.
///
/// The commits are ordered newest-first (like git log output), so:
/// - Index 0 = most recent commit (HEAD)
/// - Last index = oldest commit (root, has no parents)
/// - Parents of commit at index I must have index > I
///
/// When `adversarial` is true, generates complex topologies with many branches
/// and octopus merges. Otherwise generates more realistic linear histories
/// with occasional branches.
fn generate_random_commit_dag(
    rng: &mut StdRng,
    num_commits: usize,
    adversarial: bool,
) -> Vec<Arc<InitialGraphCommitData>> {
    if num_commits == 0 {
        return Vec::new();
    }

    let mut commits: Vec<Arc<InitialGraphCommitData>> = Vec::with_capacity(num_commits);
    let oids: Vec<Oid> = Vec::from_fn(num_commits, |_| Oid::random(rng));

    for i in 0..num_commits {
        let sha = oids[i];

        let parents = if i == num_commits - 1 {
            smallvec![]
        } else {
            generate_parents_from_oids(rng, &oids, i, num_commits, adversarial)
        };

        let ref_names = if i == 0 {
            vec!["HEAD".into(), "main".into()]
        } else if adversarial && rng.random_bool(0.1) {
            vec![format!("branch-{}", i).into()]
        } else {
            Vec::new()
        };

        commits.push(Arc::new(InitialGraphCommitData {
            sha,
            parents,
            ref_names,
        }));
    }

    commits
}

fn generate_parents_from_oids(
    rng: &mut StdRng,
    oids: &[Oid],
    current_idx: usize,
    num_commits: usize,
    adversarial: bool,
) -> SmallVec<[Oid; 1]> {
    let remaining = num_commits - current_idx - 1;
    if remaining == 0 {
        return smallvec![];
    }

    if adversarial {
        let merge_chance = 0.4;
        let octopus_chance = 0.15;

        if remaining >= 3 && rng.random_bool(octopus_chance) {
            let num_parents = rng.random_range(3..=remaining.min(5));
            let mut parent_indices: Vec<usize> = (current_idx + 1..num_commits).collect();
            parent_indices.shuffle(rng);
            parent_indices
                .into_iter()
                .take(num_parents)
                .map(|idx| oids[idx])
                .collect()
        } else if remaining >= 2 && rng.random_bool(merge_chance) {
            let mut parent_indices: Vec<usize> = (current_idx + 1..num_commits).collect();
            parent_indices.shuffle(rng);
            parent_indices
                .into_iter()
                .take(2)
                .map(|idx| oids[idx])
                .collect()
        } else {
            let parent_idx = rng.random_range(current_idx + 1..num_commits);
            smallvec![oids[parent_idx]]
        }
    } else {
        let merge_chance = 0.15;
        let skip_chance = 0.1;

        if remaining >= 2 && rng.random_bool(merge_chance) {
            let first_parent = current_idx + 1;
            let second_parent = rng.random_range(current_idx + 2..num_commits);
            smallvec![oids[first_parent], oids[second_parent]]
        } else if rng.random_bool(skip_chance) && remaining >= 2 {
            let skip = rng.random_range(1..remaining.min(3));
            smallvec![oids[current_idx + 1 + skip]]
        } else {
            smallvec![oids[current_idx + 1]]
        }
    }
}

fn build_oid_to_row_map(graph: &GraphData) -> HashMap<Oid, usize> {
    graph
        .commits
        .iter()
        .enumerate()
        .map(|(idx, entry)| (entry.data.sha, idx))
        .collect()
}

fn verify_commit_order(graph: &GraphData, commits: &[Arc<InitialGraphCommitData>]) -> Result<()> {
    if graph.commits.len() != commits.len() {
        bail!(
            "Commit count mismatch: graph has {} commits, expected {}",
            graph.commits.len(),
            commits.len()
        );
    }

    for (idx, (graph_commit, expected_commit)) in
        graph.commits.iter().zip(commits.iter()).enumerate()
    {
        if graph_commit.data.sha != expected_commit.sha {
            bail!(
                "Commit order mismatch at index {}: graph has {:?}, expected {:?}",
                idx,
                graph_commit.data.sha,
                expected_commit.sha
            );
        }
    }

    Ok(())
}

fn verify_line_endpoints(graph: &GraphData, oid_to_row: &HashMap<Oid, usize>) -> Result<()> {
    for line in &graph.lines {
        let child_row = *oid_to_row
            .get(&line.child)
            .context("Line references non-existent child commit")?;

        let parent_row = *oid_to_row
            .get(&line.parent)
            .context("Line references non-existent parent commit")?;

        if child_row >= parent_row {
            bail!(
                "child_row ({}) must be < parent_row ({})",
                child_row,
                parent_row
            );
        }

        if line.full_interval.start != child_row {
            bail!(
                "full_interval.start ({}) != child_row ({})",
                line.full_interval.start,
                child_row
            );
        }

        if line.full_interval.end != parent_row {
            bail!(
                "full_interval.end ({}) != parent_row ({})",
                line.full_interval.end,
                parent_row
            );
        }

        if let Some(last_segment) = line.segments.last() {
            let segment_end_row = match last_segment {
                CommitLineSegment::Straight { to_row } => *to_row,
                CommitLineSegment::Curve { on_row, .. } => *on_row,
            };

            if segment_end_row != line.full_interval.end {
                bail!(
                    "last segment ends at row {} but full_interval.end is {}",
                    segment_end_row,
                    line.full_interval.end
                );
            }
        }
    }

    Ok(())
}

fn verify_column_correctness(graph: &GraphData, oid_to_row: &HashMap<Oid, usize>) -> Result<()> {
    for line in &graph.lines {
        let child_row = *oid_to_row
            .get(&line.child)
            .context("Line references non-existent child commit")?;

        let parent_row = *oid_to_row
            .get(&line.parent)
            .context("Line references non-existent parent commit")?;

        let child_lane = graph.commits[child_row].lane;
        if line.child_column != child_lane {
            bail!(
                "child_column ({}) != child's lane ({})",
                line.child_column,
                child_lane
            );
        }

        let mut current_column = line.child_column;
        for segment in &line.segments {
            if let CommitLineSegment::Curve { to_column, .. } = segment {
                current_column = *to_column;
            }
        }

        let parent_lane = graph.commits[parent_row].lane;
        if current_column != parent_lane {
            bail!(
                "ending column ({}) != parent's lane ({})",
                current_column,
                parent_lane
            );
        }
    }

    Ok(())
}

fn verify_segment_continuity(graph: &GraphData) -> Result<()> {
    for line in &graph.lines {
        if line.segments.is_empty() {
            bail!("Line has no segments");
        }

        let mut current_row = line.full_interval.start;

        for (idx, segment) in line.segments.iter().enumerate() {
            let segment_end_row = match segment {
                CommitLineSegment::Straight { to_row } => *to_row,
                CommitLineSegment::Curve { on_row, .. } => *on_row,
            };

            if segment_end_row < current_row {
                bail!(
                    "segment {} ends at row {} which is before current row {}",
                    idx,
                    segment_end_row,
                    current_row
                );
            }

            current_row = segment_end_row;
        }
    }

    Ok(())
}

fn verify_line_overlaps(graph: &GraphData) -> Result<()> {
    for line in &graph.lines {
        let child_row = line.full_interval.start;

        let mut current_column = line.child_column;
        let mut current_row = child_row;

        for segment in &line.segments {
            match segment {
                CommitLineSegment::Straight { to_row } => {
                    for row in (current_row + 1)..*to_row {
                        if row < graph.commits.len() {
                            let commit_at_row = &graph.commits[row];
                            if commit_at_row.lane == current_column {
                                bail!(
                                    "straight segment from row {} to {} in column {} passes through commit {:?} at row {}",
                                    current_row,
                                    to_row,
                                    current_column,
                                    commit_at_row.data.sha,
                                    row
                                );
                            }
                        }
                    }
                    current_row = *to_row;
                }
                CommitLineSegment::Curve {
                    to_column, on_row, ..
                } => {
                    current_column = *to_column;
                    current_row = *on_row;
                }
            }
        }
    }

    Ok(())
}

fn verify_keep_shared_parents_on_leftmost_lane(graph: &GraphData) -> Result<()> {
    let mut active_lane_parents: Vec<Option<Oid>> = Vec::new();
    let mut parent_to_lanes: HashMap<Oid, SmallVec<[usize; 1]>> = HashMap::default();

    for (row, entry) in graph.commits.iter().enumerate() {
        let pending_lanes = parent_to_lanes.remove(&entry.data.sha).unwrap_or_default();

        if pending_lanes.len() > 1
            && let Some(expected_lane) = pending_lanes.iter().copied().min()
            && entry.lane != expected_lane
        {
            bail!(
                "commit {:?} at row {} uses lane {}, but shared parent should use leftmost pending lane {} from {:?}",
                entry.data.sha,
                row,
                entry.lane,
                expected_lane,
                pending_lanes
            );
        }

        for lane in pending_lanes {
            let Some(active_lane_parent) = active_lane_parents.get_mut(lane) else {
                bail!(
                    "commit {:?} at row {} was pending on missing lane {}",
                    entry.data.sha,
                    row,
                    lane
                );
            };

            if *active_lane_parent != Some(entry.data.sha) {
                bail!(
                    "commit {:?} at row {} was pending on lane {}, but that lane points to {:?}",
                    entry.data.sha,
                    row,
                    lane,
                    active_lane_parent
                );
            }

            *active_lane_parent = None;
        }

        for (parent_index, parent) in entry.data.parents.iter().enumerate() {
            let lane = if parent_index == 0 {
                entry.lane
            } else if let Some(empty_lane) = active_lane_parents.iter().position(Option::is_none) {
                empty_lane
            } else {
                active_lane_parents.push(None);
                active_lane_parents.len() - 1
            };

            if lane >= active_lane_parents.len() {
                active_lane_parents.resize(lane + 1, None);
            }

            active_lane_parents[lane] = Some(*parent);
            parent_to_lanes.entry(*parent).or_default().push(lane);
        }
    }

    Ok(())
}

fn verify_coverage(graph: &GraphData) -> Result<()> {
    let mut expected_edges: HashSet<(Oid, Oid)> = HashSet::default();
    for entry in &graph.commits {
        for parent in &entry.data.parents {
            expected_edges.insert((entry.data.sha, *parent));
        }
    }

    let mut found_edges: HashSet<(Oid, Oid)> = HashSet::default();
    for line in &graph.lines {
        let edge = (line.child, line.parent);

        if !found_edges.insert(edge) {
            bail!(
                "Duplicate line found for edge {:?} -> {:?}",
                line.child,
                line.parent
            );
        }

        if !expected_edges.contains(&edge) {
            bail!(
                "Orphan line found: {:?} -> {:?} is not in the commit graph",
                line.child,
                line.parent
            );
        }
    }

    for (child, parent) in &expected_edges {
        if !found_edges.contains(&(*child, *parent)) {
            bail!("Missing line for edge {:?} -> {:?}", child, parent);
        }
    }

    assert_eq!(
        expected_edges.symmetric_difference(&found_edges).count(),
        0,
        "The symmetric difference should be zero"
    );

    Ok(())
}

fn verify_merge_line_optimality(graph: &GraphData, oid_to_row: &HashMap<Oid, usize>) -> Result<()> {
    for line in &graph.lines {
        let first_segment = line.segments.first();
        let is_merge_line = matches!(
            first_segment,
            Some(CommitLineSegment::Curve {
                curve_kind: CurveKind::Merge,
                ..
            })
        );

        if !is_merge_line {
            continue;
        }

        let child_row = *oid_to_row
            .get(&line.child)
            .context("Line references non-existent child commit")?;

        let parent_row = *oid_to_row
            .get(&line.parent)
            .context("Line references non-existent parent commit")?;

        let parent_lane = graph.commits[parent_row].lane;

        let Some(CommitLineSegment::Curve { to_column, .. }) = first_segment else {
            continue;
        };

        let curves_directly_to_parent = *to_column == parent_lane;

        if !curves_directly_to_parent {
            continue;
        }

        let curve_row = child_row + 1;
        let has_commits_in_path = graph.commits[curve_row..parent_row]
            .iter()
            .any(|c| c.lane == parent_lane);

        if has_commits_in_path {
            bail!(
                "Merge line from {:?} to {:?} curves directly to parent lane {} but there are commits in that lane between rows {} and {}",
                line.child,
                line.parent,
                parent_lane,
                curve_row,
                parent_row
            );
        }

        let curve_ends_at_parent = curve_row == parent_row;

        if curve_ends_at_parent {
            if line.segments.len() != 1 {
                bail!(
                    "Merge line from {:?} to {:?} curves directly to parent (curve_row == parent_row), but has {} segments instead of 1 [MergeCurve]",
                    line.child,
                    line.parent,
                    line.segments.len()
                );
            }
        } else {
            if line.segments.len() != 2 {
                bail!(
                    "Merge line from {:?} to {:?} curves directly to parent lane without overlap, but has {} segments instead of 2 [MergeCurve, Straight]",
                    line.child,
                    line.parent,
                    line.segments.len()
                );
            }

            let is_straight_segment = matches!(
                line.segments.get(1),
                Some(CommitLineSegment::Straight { .. })
            );

            if !is_straight_segment {
                bail!(
                    "Merge line from {:?} to {:?} curves directly to parent lane without overlap, but second segment is not a Straight segment",
                    line.child,
                    line.parent
                );
            }
        }
    }

    Ok(())
}

fn verify_all_invariants(graph: &GraphData, commits: &[Arc<InitialGraphCommitData>]) -> Result<()> {
    let oid_to_row = build_oid_to_row_map(graph);

    verify_commit_order(graph, commits).context("commit order")?;
    verify_line_endpoints(graph, &oid_to_row).context("line endpoints")?;
    verify_column_correctness(graph, &oid_to_row).context("column correctness")?;
    verify_segment_continuity(graph).context("segment continuity")?;
    verify_merge_line_optimality(graph, &oid_to_row).context("merge line optimality")?;
    verify_keep_shared_parents_on_leftmost_lane(graph)
        .context("keep shared parents on leftmost lane")?;
    verify_coverage(graph).context("coverage")?;
    verify_line_overlaps(graph).context("line overlaps")?;
    Ok(())
}

#[test]
fn test_git_graph_merge_commits() {
    let mut rng = StdRng::seed_from_u64(42);

    let oid1 = Oid::random(&mut rng);
    let oid2 = Oid::random(&mut rng);
    let oid3 = Oid::random(&mut rng);
    let oid4 = Oid::random(&mut rng);

    let commits = vec![
        Arc::new(InitialGraphCommitData {
            sha: oid1,
            parents: smallvec![oid2, oid3],
            ref_names: vec!["HEAD".into()],
        }),
        Arc::new(InitialGraphCommitData {
            sha: oid2,
            parents: smallvec![oid4],
            ref_names: vec![],
        }),
        Arc::new(InitialGraphCommitData {
            sha: oid3,
            parents: smallvec![oid4],
            ref_names: vec![],
        }),
        Arc::new(InitialGraphCommitData {
            sha: oid4,
            parents: smallvec![],
            ref_names: vec![],
        }),
    ];

    let mut graph_data = GraphData::new(8);
    graph_data.add_commits(&commits);

    if let Err(error) = verify_all_invariants(&graph_data, &commits) {
        panic!("Graph invariant violation for merge commits:\n{}", error);
    }
}

#[test]
fn test_git_graph_linear_commits() {
    let mut rng = StdRng::seed_from_u64(42);

    let oid1 = Oid::random(&mut rng);
    let oid2 = Oid::random(&mut rng);
    let oid3 = Oid::random(&mut rng);

    let commits = vec![
        Arc::new(InitialGraphCommitData {
            sha: oid1,
            parents: smallvec![oid2],
            ref_names: vec!["HEAD".into()],
        }),
        Arc::new(InitialGraphCommitData {
            sha: oid2,
            parents: smallvec![oid3],
            ref_names: vec![],
        }),
        Arc::new(InitialGraphCommitData {
            sha: oid3,
            parents: smallvec![],
            ref_names: vec![],
        }),
    ];

    let mut graph_data = GraphData::new(8);
    graph_data.add_commits(&commits);

    if let Err(error) = verify_all_invariants(&graph_data, &commits) {
        panic!("Graph invariant violation for linear commits:\n{}", error);
    }
}

#[test]
fn test_git_graph_random_commits() {
    for seed in 0..100 {
        let mut rng = StdRng::seed_from_u64(seed);

        let adversarial = rng.random_bool(0.2);
        let num_commits = if adversarial {
            rng.random_range(10..100)
        } else {
            rng.random_range(5..50)
        };

        let commits = generate_random_commit_dag(&mut rng, num_commits, adversarial);

        assert_eq!(
            num_commits,
            commits.len(),
            "seed={}: Generate random commit dag didn't generate the correct amount of commits",
            seed
        );

        let mut graph_data = GraphData::new(8);
        graph_data.add_commits(&commits);

        if let Err(error) = verify_all_invariants(&graph_data, &commits) {
            panic!(
                "Graph invariant violation (seed={}, adversarial={}, num_commits={}):\n{:#}",
                seed, adversarial, num_commits, error
            );
        }
    }
}

// The full integration test has less iterations because it's significantly slower
// than the random commit test
#[gpui::test(iterations = 10)]
async fn test_git_graph_random_integration(mut rng: StdRng, cx: &mut TestAppContext) {
    init_test(cx);

    let adversarial = rng.random_bool(0.2);
    let num_commits = if adversarial {
        rng.random_range(10..100)
    } else {
        rng.random_range(5..50)
    };

    let commits = generate_random_commit_dag(&mut rng, num_commits, adversarial);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        json!({
            ".git": {},
            "file.txt": "content",
        }),
    )
    .await;

    fs.set_graph_commits(Path::new("/project/.git"), commits.clone());

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("should have a repository")
    });

    repository.update(cx, |repo, cx| {
        repo.graph_data(
            crate::LogSource::default(),
            crate::LogOrder::default(),
            0..usize::MAX,
            cx,
        );
    });
    cx.run_until_parked();

    let graph_commits: Vec<Arc<InitialGraphCommitData>> = repository.update(cx, |repo, cx| {
        repo.graph_data(
            crate::LogSource::default(),
            crate::LogOrder::default(),
            0..usize::MAX,
            cx,
        )
        .commits
        .to_vec()
    });

    let mut graph_data = GraphData::new(8);
    graph_data.add_commits(&graph_commits);

    if let Err(error) = verify_all_invariants(&graph_data, &commits) {
        panic!(
            "Graph invariant violation (adversarial={}, num_commits={}):\n{:#}",
            adversarial, num_commits, error
        );
    }
}

#[gpui::test]
async fn test_empty_nested_repository_graph_stops_loading(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        json!({
            "repo_a": {
                ".git": {},
                "file_a.txt": "content",
            },
            "repo_b": {
                ".git": {},
                "file_b.txt": "content",
            },
        }),
    )
    .await;

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;
    project
        .update(cx, |project, cx| project.git_scans_complete(cx))
        .await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        assert_eq!(project.repositories(cx).len(), 2);
        project
            .active_repository(cx)
            .expect("should have an active repository")
    });

    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });
    let workspace = multi_workspace.read_with(&*cx, |multi, _| multi.workspace().downgrade());
    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace,
            None,
            window,
            cx,
        )
    });
    cx.run_until_parked();

    let (commit_count, is_loading) = git_graph.update(cx, |graph, cx| {
        graph.commit_count_and_loading_state_for_test(cx)
    });

    assert_eq!(commit_count, 0);
    assert!(!is_loading, "empty graph data should stop loading");
}

#[gpui::test]
async fn test_initial_graph_data_not_cleared_on_initial_loading(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        json!({
            ".git": {},
            "file.txt": "content",
        }),
    )
    .await;

    let mut rng = StdRng::seed_from_u64(42);
    let commits = generate_random_commit_dag(&mut rng, 10, false);
    fs.set_graph_commits(Path::new("/project/.git"), commits.clone());

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;
    let observed_repository_events = Arc::new(Mutex::new(Vec::new()));
    project.update(cx, |project, cx| {
        let observed_repository_events = observed_repository_events.clone();
        cx.subscribe(project.git_store(), move |_, _, event, _| {
            if let GitStoreEvent::RepositoryUpdated(_, repository_event, true) = event {
                observed_repository_events
                    .lock()
                    .expect("repository event mutex should be available")
                    .push(repository_event.clone());
            }
        })
        .detach();
    });

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("should have a repository")
    });

    repository.update(cx, |repo, cx| {
        repo.graph_data(
            crate::LogSource::default(),
            crate::LogOrder::default(),
            0..usize::MAX,
            cx,
        );
    });

    project
        .update(cx, |project, cx| project.git_scans_complete(cx))
        .await;
    cx.run_until_parked();

    let observed_repository_events = observed_repository_events
        .lock()
        .expect("repository event mutex should be available");
    assert!(
        observed_repository_events
            .iter()
            .any(|event| matches!(event, RepositoryEvent::HeadChanged)),
        "initial repository scan should emit HeadChanged"
    );
    let commit_count_after = repository.read_with(cx, |repo, _| {
        repo.get_graph_data(crate::LogSource::default(), crate::LogOrder::default())
            .map(|data| data.commit_data.len())
            .unwrap()
    });
    assert_eq!(
        commits.len(),
        commit_count_after,
        "initial_graph_data should remain populated after events emitted by initial repository scan"
    );
}

#[gpui::test]
async fn test_initial_graph_data_propagates_error(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        json!({
            ".git": {},
            "file.txt": "content",
        }),
    )
    .await;

    fs.set_graph_error(
        Path::new("/project/.git"),
        Some("fatal: bad default revision 'HEAD'".to_string()),
    );

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("should have a repository")
    });

    repository.update(cx, |repo, cx| {
        repo.graph_data(
            crate::LogSource::default(),
            crate::LogOrder::default(),
            0..usize::MAX,
            cx,
        );
    });

    cx.run_until_parked();

    let error = repository.read_with(cx, |repo, _| {
        repo.get_graph_data(crate::LogSource::default(), crate::LogOrder::default())
            .and_then(|data| data.error.clone())
    });

    assert!(
        error.is_some(),
        "graph data should contain an error after initial_graph_data fails"
    );
    let error_message = error.unwrap();
    assert!(
        error_message.contains("bad default revision"),
        "error should contain the git error message, got: {}",
        error_message
    );
}

#[gpui::test]
async fn test_graph_data_repopulated_from_cache_after_repo_switch(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project_a"),
        json!({
            ".git": {},
            "file.txt": "content",
        }),
    )
    .await;
    fs.insert_tree(
        Path::new("/project_b"),
        json!({
            ".git": {},
            "other.txt": "content",
        }),
    )
    .await;

    let mut rng = StdRng::seed_from_u64(42);
    let commits = generate_random_commit_dag(&mut rng, 10, false);
    fs.set_graph_commits(Path::new("/project_a/.git"), commits.clone());

    let project = Project::test(
        fs.clone(),
        [Path::new("/project_a"), Path::new("/project_b")],
        cx,
    )
    .await;
    cx.run_until_parked();

    let (first_repository, second_repository) = project.read_with(cx, |project, cx| {
        let mut first_repository = None;
        let mut second_repository = None;

        for repository in project.repositories(cx).values() {
            let work_directory_abs_path = &repository.read(cx).work_directory_abs_path;
            if work_directory_abs_path.as_ref() == Path::new("/project_a") {
                first_repository = Some(repository.clone());
            } else if work_directory_abs_path.as_ref() == Path::new("/project_b") {
                second_repository = Some(repository.clone());
            }
        }

        (
            first_repository.expect("should have repository for /project_a"),
            second_repository.expect("should have repository for /project_b"),
        )
    });
    first_repository.update(cx, |repository, cx| repository.set_as_active_repository(cx));
    cx.run_until_parked();

    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });

    let workspace_weak = multi_workspace.read_with(&*cx, |multi, _| multi.workspace().downgrade());
    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            first_repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace_weak,
            None,
            window,
            cx,
        )
    });
    cx.run_until_parked();

    // Verify initial graph data is loaded
    let initial_commit_count = git_graph.read_with(&*cx, |graph, _| graph.graph_data.commits.len());
    assert!(
        initial_commit_count > 0,
        "graph data should have been loaded, got 0 commits"
    );

    git_graph.update(cx, |graph, cx| {
        graph.set_repo_id(second_repository.read(cx).id, cx)
    });
    cx.run_until_parked();

    let commit_count_after_clear =
        git_graph.read_with(&*cx, |graph, _| graph.graph_data.commits.len());
    assert_eq!(
        commit_count_after_clear, 0,
        "graph_data should be cleared after switching away"
    );

    git_graph.update(cx, |graph, cx| {
        graph.set_repo_id(first_repository.read(cx).id, cx)
    });
    cx.run_until_parked();

    cx.draw(
        point(px(0.), px(0.)),
        gpui::size(px(1200.), px(800.)),
        |_, _| git_graph.clone().into_any_element(),
    );
    cx.run_until_parked();

    // Verify graph data is reloaded from repository cache on switch back
    let reloaded_commit_count =
        git_graph.read_with(&*cx, |graph, _| graph.graph_data.commits.len());
    assert_eq!(
        reloaded_commit_count,
        commits.len(),
        "graph data should be reloaded after switching back"
    );
}

#[gpui::test]
async fn test_file_history_action_uses_focused_source_and_reuses_matching_graph(
    cx: &mut TestAppContext,
) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        json!({
            ".git": {},
            "tracked1.txt": "tracked 1",
            "tracked2.txt": "tracked 2",
        }),
    )
    .await;

    let commits = vec![Arc::new(InitialGraphCommitData {
        sha: Oid::from_bytes(&[1; 20]).unwrap(),
        parents: smallvec![],
        ref_names: vec!["HEAD".into(), "refs/heads/main".into()],
    })];
    fs.set_graph_commits(Path::new("/project/.git"), commits);

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("should have active repository")
    });
    let tracked1_repo_path = RepoPath::new(&"tracked1.txt").unwrap();
    let tracked2_repo_path = RepoPath::new(&"tracked2.txt").unwrap();
    let tracked1 = repository
        .read_with(cx, |repository, cx| {
            repository.repo_path_to_project_path(&tracked1_repo_path, cx)
        })
        .expect("tracked1 should resolve to project path");
    let tracked2 = repository
        .read_with(cx, |repository, cx| {
            repository.repo_path_to_project_path(&tracked2_repo_path, cx)
        })
        .expect("tracked2 should resolve to project path");

    let workspace_window = cx
        .add_window(|window, cx| workspace::MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = workspace_window
        .read_with(cx, |multi, _| multi.workspace().clone())
        .expect("workspace should exist");

    let (weak_workspace, async_window_cx) = workspace_window
        .update(cx, |multi, window, cx| {
            (multi.workspace().downgrade(), window.to_async(cx))
        })
        .expect("window should be available");
    cx.background_executor.allow_parking();
    let project_panel = cx
        .foreground_executor()
        .clone()
        .block_test(ProjectPanel::load(
            weak_workspace.clone(),
            async_window_cx.clone(),
        ))
        .expect("project panel should load");
    let git_panel = cx
        .foreground_executor()
        .clone()
        .block_test(git_ui::git_panel::GitPanel::load(
            weak_workspace,
            async_window_cx,
        ))
        .expect("git panel should load");
    cx.background_executor.forbid_parking();

    workspace_window
        .update(cx, |multi, window, cx| {
            let workspace = multi.workspace();
            workspace.update(cx, |workspace, cx| {
                workspace.add_panel(project_panel.clone(), window, cx);
                workspace.add_panel(git_panel.clone(), window, cx);
            });
        })
        .expect("workspace window should be available");
    cx.run_until_parked();

    workspace_window
        .update(cx, |multi, window, cx| {
            let workspace = multi.workspace();
            project_panel.update(cx, |panel, cx| {
                panel.select_path_for_test(tracked1.clone(), cx)
            });
            workspace.update(cx, |workspace, cx| {
                workspace.focus_panel::<ProjectPanel>(window, cx);
            });
        })
        .expect("workspace window should be available");
    cx.run_until_parked();
    workspace_window
        .update(cx, |_, window, cx| {
            window.dispatch_action(Box::new(git::FileHistory), cx);
        })
        .expect("workspace window should be available");
    cx.run_until_parked();

    workspace.read_with(cx, |workspace, cx| {
        let graphs = workspace.items_of_type::<GitGraph>(cx).collect::<Vec<_>>();
        assert_eq!(graphs.len(), 1);
        assert_eq!(
            graphs[0].read(cx).log_source,
            LogSource::Path(tracked1_repo_path.clone())
        );
    });

    workspace_window
        .update(cx, |multi, window, cx| {
            let workspace = multi.workspace();
            git_panel.update(cx, |panel, cx| {
                panel.select_entry_by_path(tracked1.clone(), window, cx);
            });
            workspace.update(cx, |workspace, cx| {
                workspace.focus_panel::<git_ui::git_panel::GitPanel>(window, cx);
            });
        })
        .expect("workspace window should be available");
    cx.run_until_parked();
    workspace_window
        .update(cx, |_, window, cx| {
            window.dispatch_action(Box::new(git::FileHistory), cx);
        })
        .expect("workspace window should be available");
    cx.run_until_parked();

    workspace.read_with(cx, |workspace, cx| {
        let graphs = workspace.items_of_type::<GitGraph>(cx).collect::<Vec<_>>();
        assert_eq!(graphs.len(), 1);
        assert_eq!(
            graphs[0].read(cx).log_source,
            LogSource::Path(tracked1_repo_path.clone())
        );
    });

    let tracked1_buffer = project
        .update(cx, |project, cx| project.open_buffer(tracked1.clone(), cx))
        .await
        .expect("tracked1 buffer should open");
    let tracked2_buffer = project
        .update(cx, |project, cx| project.open_buffer(tracked2.clone(), cx))
        .await
        .expect("tracked2 buffer should open");
    workspace_window
        .update(cx, |multi, window, cx| {
            let workspace = multi.workspace();
            let multibuffer = cx.new(|cx| {
                let mut multibuffer = editor::MultiBuffer::new(language::Capability::ReadWrite);
                multibuffer.set_excerpts_for_buffer(
                    tracked1_buffer.clone(),
                    [Default::default()..tracked1_buffer.read(cx).max_point()],
                    0,
                    cx,
                );
                multibuffer.set_excerpts_for_buffer(
                    tracked2_buffer.clone(),
                    [Default::default()..tracked2_buffer.read(cx).max_point()],
                    0,
                    cx,
                );
                multibuffer
            });
            let editor = cx
                .new(|cx| Editor::for_multibuffer(multibuffer, Some(project.clone()), window, cx));
            workspace.update(cx, |workspace, cx| {
                workspace.add_item_to_active_pane(Box::new(editor.clone()), None, true, window, cx);
            });
            editor.update(cx, |editor, cx| {
                let snapshot = editor.buffer().read(cx).snapshot(cx);
                let second_excerpt_point = snapshot
                    .range_for_buffer(tracked2_buffer.read(cx).remote_id())
                    .expect("tracked2 excerpt should exist")
                    .start;
                let anchor = snapshot.anchor_before(second_excerpt_point);
                editor.change_selections(
                    editor::SelectionEffects::no_scroll(),
                    window,
                    cx,
                    |selections| {
                        selections.select_anchor_ranges([anchor..anchor]);
                    },
                );
                window.focus(&editor.focus_handle(cx), cx);
            });
        })
        .expect("workspace window should be available");
    cx.run_until_parked();

    workspace_window
        .update(cx, |_, window, cx| {
            window.dispatch_action(Box::new(git::FileHistory), cx);
        })
        .expect("workspace window should be available");
    cx.run_until_parked();

    workspace.read_with(cx, |workspace, cx| {
        let graphs = workspace.items_of_type::<GitGraph>(cx).collect::<Vec<_>>();
        assert_eq!(graphs.len(), 2);
        let latest = graphs
            .into_iter()
            .max_by_key(|graph| graph.entity_id())
            .expect("expected a git graph");
        assert_eq!(
            latest.read(cx).log_source,
            LogSource::Path(tracked2_repo_path)
        );
    });
}

#[gpui::test]
fn test_serialized_state_roundtrip(_cx: &mut TestAppContext) {
    use persistence::SerializedGitGraphState;

    let path = RepoPath::new(&"src/main.rs").unwrap();
    let sha = Oid::from_bytes(&[0xab; 20]).unwrap();

    let state = SerializedGitGraphState {
        log_source_type: Some(persistence::LOG_SOURCE_PATH),
        log_source_value: Some("src/main.rs".to_string()),
        log_order: Some(persistence::LOG_ORDER_TOPO),
        selected_sha: Some(sha.to_string()),
        search_query: Some("fix bug".to_string()),
        search_case_sensitive: Some(true),
    };

    assert_eq!(
        persistence::deserialize_log_source(&state),
        LogSource::Path(path)
    );
    assert_matches!(
        persistence::deserialize_log_order(&state),
        LogOrder::TopoOrder
    );
    assert_eq!(
        state.selected_sha.as_deref(),
        Some(sha.to_string()).as_deref()
    );
    assert_eq!(state.search_query.as_deref(), Some("fix bug"));
    assert_eq!(state.search_case_sensitive, Some(true));

    let all_state = SerializedGitGraphState {
        log_source_type: Some(persistence::LOG_SOURCE_ALL),
        log_source_value: None,
        log_order: Some(persistence::LOG_ORDER_DATE),
        selected_sha: None,
        search_query: None,
        search_case_sensitive: None,
    };
    assert_eq!(
        persistence::deserialize_log_source(&all_state),
        LogSource::All
    );
    assert_matches!(
        persistence::deserialize_log_order(&all_state),
        LogOrder::DateOrder
    );

    let branch_state = SerializedGitGraphState {
        log_source_type: Some(persistence::LOG_SOURCE_BRANCH),
        log_source_value: Some("refs/heads/main".to_string()),
        ..Default::default()
    };
    assert_eq!(
        persistence::deserialize_log_source(&branch_state),
        LogSource::Branch("refs/heads/main".into())
    );

    let sha_state = SerializedGitGraphState {
        log_source_type: Some(persistence::LOG_SOURCE_SHA),
        log_source_value: Some(sha.to_string()),
        ..Default::default()
    };
    assert_eq!(
        persistence::deserialize_log_source(&sha_state),
        LogSource::Sha(sha)
    );

    let empty_state = SerializedGitGraphState::default();
    assert_eq!(
        persistence::deserialize_log_source(&empty_state),
        LogSource::All
    );
    assert_matches!(
        persistence::deserialize_log_order(&empty_state),
        LogOrder::DateOrder
    );
}

#[gpui::test]
async fn test_git_graph_state_persists_across_serialization_roundtrip(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        json!({
            ".git": {},
            "file.txt": "content",
        }),
    )
    .await;

    let mut rng = StdRng::seed_from_u64(99);
    let commits = generate_random_commit_dag(&mut rng, 20, false);
    fs.set_graph_commits(Path::new("/project/.git"), commits.clone());

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("should have a repository")
    });

    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });
    let workspace_weak = multi_workspace.read_with(&*cx, |multi, _| multi.workspace().downgrade());

    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace_weak.clone(),
            None,
            window,
            cx,
        )
    });
    cx.run_until_parked();

    cx.draw(
        point(px(0.), px(0.)),
        gpui::size(px(1200.), px(800.)),
        |_, _| git_graph.clone().into_any_element(),
    );
    cx.run_until_parked();

    let commit_count = git_graph.read_with(&*cx, |graph, _| graph.graph_data.commits.len());
    assert!(commit_count > 0, "graph should have loaded commits, got 0");

    let target_sha = commits[5].sha;
    git_graph.update(cx, |graph, _| {
        graph.selected_entry_idx = Some(5);
    });

    let selected_sha = git_graph.read_with(&*cx, |graph, _| {
        graph
            .selected_entry_idx
            .and_then(|idx| graph.graph_data.commits.get(idx))
            .map(|c| c.data.sha.to_string())
    });
    assert_eq!(selected_sha, Some(target_sha.to_string()));

    let item_id = workspace::ItemId::from(999_u64);
    let workspace_db = cx.read(|cx| workspace::WorkspaceDb::global(cx));
    let workspace_id = workspace_db
        .next_id()
        .await
        .expect("should create workspace id");
    let db = cx.read(|cx| persistence::GitGraphsDb::global(cx));
    db.save_git_graph(
        item_id,
        workspace_id,
        "/project".to_string(),
        Some(persistence::LOG_SOURCE_ALL),
        None,
        Some(persistence::LOG_ORDER_DATE),
        selected_sha.clone(),
        Some("some query".to_string()),
        Some(true),
    )
    .await
    .expect("save should succeed");

    let restored_graph = cx
        .update(|window, cx| {
            <GitGraph as workspace::SerializableItem>::deserialize(
                project.clone(),
                workspace_weak,
                workspace_id,
                item_id,
                window,
                cx,
            )
        })
        .await
        .expect("deserialization should succeed");
    cx.run_until_parked();

    cx.draw(
        point(px(0.), px(0.)),
        gpui::size(px(1200.), px(800.)),
        |_, _| restored_graph.clone().into_any_element(),
    );
    cx.run_until_parked();

    let restored_commit_count =
        restored_graph.read_with(&*cx, |graph, _| graph.graph_data.commits.len());
    assert_eq!(
        restored_commit_count, commit_count,
        "restored graph should have the same number of commits"
    );

    restored_graph.read_with(&*cx, |graph, _| {
        assert_eq!(
            graph.log_source,
            LogSource::All,
            "log_source should be restored"
        );

        let restored_selected_sha = graph
            .selected_entry_idx
            .and_then(|idx| graph.graph_data.commits.get(idx))
            .map(|c| c.data.sha.to_string());
        assert_eq!(
            restored_selected_sha, selected_sha,
            "selected commit should be restored via pending_select_sha"
        );

        assert_eq!(
            graph.search_state.case_sensitive, true,
            "search case sensitivity should be restored"
        );
    });

    restored_graph.read_with(&*cx, |graph, cx| {
        let editor_text = graph.search_state.editor.read(cx).text(cx);
        assert_eq!(
            editor_text, "some query",
            "search query text should be restored in editor"
        );
    });
}

#[gpui::test]
async fn test_git_graph_search_matches_commit_hash_prefix(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        json!({
            ".git": {},
            "file.txt": "content",
        }),
    )
    .await;

    let first_sha = Oid::from_bytes(&[1; 20]).unwrap();
    let target_sha = Oid::from_bytes(&[2; 20]).unwrap();
    let third_sha = Oid::from_bytes(&[3; 20]).unwrap();
    let commits = vec![
        Arc::new(InitialGraphCommitData {
            sha: first_sha,
            parents: smallvec![target_sha],
            ref_names: vec!["HEAD".into(), "refs/heads/main".into()],
        }),
        Arc::new(InitialGraphCommitData {
            sha: target_sha,
            parents: smallvec![third_sha],
            ref_names: vec![],
        }),
        Arc::new(InitialGraphCommitData {
            sha: third_sha,
            parents: smallvec![],
            ref_names: vec![],
        }),
    ];
    fs.set_graph_commits(Path::new("/project/.git"), commits);
    fs.set_commit_data(
        Path::new("/project/.git"),
        [
            (
                CommitData {
                    sha: first_sha,
                    parents: smallvec![target_sha],
                    author_name: "Author".into(),
                    author_email: "author@example.com".into(),
                    commit_timestamp: 1,
                    subject: "Add feature".into(),
                    message: "Add feature".into(),
                },
                false,
            ),
            (
                CommitData {
                    sha: target_sha,
                    parents: smallvec![third_sha],
                    author_name: "Author".into(),
                    author_email: "author@example.com".into(),
                    commit_timestamp: 2,
                    subject: "Fix branch loading".into(),
                    message: "Fix branch loading".into(),
                },
                false,
            ),
            (
                CommitData {
                    sha: third_sha,
                    parents: smallvec![],
                    author_name: "Author".into(),
                    author_email: "author@example.com".into(),
                    commit_timestamp: 3,
                    subject: "Update docs".into(),
                    message: "Update docs".into(),
                },
                false,
            ),
        ],
    );

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("should have a repository")
    });
    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });
    let workspace_weak = multi_workspace.read_with(&*cx, |multi, _| multi.workspace().downgrade());
    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace_weak,
            None,
            window,
            cx,
        )
    });
    cx.run_until_parked();

    git_graph.update(cx, |graph, cx| {
        graph.search_for_test("0202020".into(), cx);
    });
    cx.run_until_parked();

    git_graph.read_with(&*cx, |graph, _| {
        assert_eq!(graph.search_matches_for_test(), vec![target_sha]);
        let selected_sha = graph
            .selected_entry_idx
            .and_then(|idx| graph.graph_data.commits.get(idx))
            .map(|commit| commit.data.sha);
        assert_eq!(selected_sha, Some(target_sha));
    });

    git_graph.update(cx, |graph, cx| {
        graph.search_for_test("docs".into(), cx);
    });
    cx.run_until_parked();

    git_graph.read_with(&*cx, |graph, _| {
        assert_eq!(graph.search_matches_for_test(), vec![third_sha]);
    });
}

#[gpui::test]
async fn test_selected_commit_message_uses_full_markdown(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        json!({ ".git": {}, "file.txt": "content" }),
    )
    .await;

    let commit_sha = Oid::from_bytes(&[1; 20]).unwrap();
    fs.set_graph_commits(
        Path::new("/project/.git"),
        vec![Arc::new(InitialGraphCommitData {
            sha: commit_sha,
            parents: smallvec![],
            ref_names: vec!["HEAD -> main".into()],
        })],
    );
    fs.set_commit_data(
        Path::new("/project/.git"),
        [(
            CommitData {
                sha: commit_sha,
                parents: smallvec![],
                author_name: "Author".into(),
                author_email: "author@example.com".into(),
                commit_timestamp: 1_700_000_000,
                subject: "Fix crash".into(),
                message: "Fix crash\n\nThis fixes a crash that occurred when...".into(),
            },
            false,
        )],
    );

    let project = Project::test(fs, [Path::new("/project")], cx).await;
    cx.run_until_parked();
    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("project should have a repository")
    });
    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });
    let workspace_weak = multi_workspace.read_with(&*cx, |multi, _| multi.workspace().downgrade());
    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace_weak,
            None,
            window,
            cx,
        )
    });
    cx.run_until_parked();

    git_graph.update_in(cx, |graph, window, cx| {
        graph.select_first(&SelectFirst, window, cx);
    });
    cx.run_until_parked();

    git_graph.read_with(&*cx, |graph, cx| {
        let message = graph
            .selected_commit_message
            .as_ref()
            .expect("selected commit message should be loaded");
        assert_eq!(message.sha, commit_sha);
        assert!(
            message
                .message
                .read_with(cx, |markdown, _| markdown.source().to_owned())
                .contains("This fixes a crash")
        );
    });
}

#[gpui::test]
async fn test_graph_data_reloaded_after_stash_change(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        json!({
            ".git": {},
            "file.txt": "content",
        }),
    )
    .await;

    let initial_head = Oid::from_bytes(&[1; 20]).unwrap();
    let initial_stash = Oid::from_bytes(&[2; 20]).unwrap();
    let updated_head = Oid::from_bytes(&[3; 20]).unwrap();
    let updated_stash = Oid::from_bytes(&[4; 20]).unwrap();

    fs.set_graph_commits(
        Path::new("/project/.git"),
        vec![
            Arc::new(InitialGraphCommitData {
                sha: initial_head,
                parents: smallvec![initial_stash],
                ref_names: vec!["HEAD".into(), "refs/heads/main".into()],
            }),
            Arc::new(InitialGraphCommitData {
                sha: initial_stash,
                parents: smallvec![],
                ref_names: vec!["refs/stash".into()],
            }),
        ],
    );
    fs.with_git_state(Path::new("/project/.git"), true, |state| {
        state.stash_entries = git::stash::GitStash {
            entries: vec![git::stash::StashEntry {
                index: 0,
                oid: initial_stash,
                message: "initial stash".to_string(),
                branch: Some("main".to_string()),
                timestamp: 1,
            }]
            .into(),
        };
    })
    .unwrap();

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("should have a repository")
    });

    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });
    let workspace_weak = multi_workspace.read_with(&*cx, |multi, _| multi.workspace().downgrade());
    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace_weak,
            None,
            window,
            cx,
        )
    });
    cx.run_until_parked();

    let initial_shas = git_graph.read_with(&*cx, |graph, _| {
        graph
            .graph_data
            .commits
            .iter()
            .map(|commit| commit.data.sha)
            .collect::<Vec<_>>()
    });
    assert_eq!(initial_shas, vec![initial_head, initial_stash]);

    fs.set_graph_commits(
        Path::new("/project/.git"),
        vec![
            Arc::new(InitialGraphCommitData {
                sha: updated_head,
                parents: smallvec![updated_stash],
                ref_names: vec!["HEAD".into(), "refs/heads/main".into()],
            }),
            Arc::new(InitialGraphCommitData {
                sha: updated_stash,
                parents: smallvec![],
                ref_names: vec!["refs/stash".into()],
            }),
        ],
    );
    fs.with_git_state(Path::new("/project/.git"), true, |state| {
        state.stash_entries = git::stash::GitStash {
            entries: vec![git::stash::StashEntry {
                index: 0,
                oid: updated_stash,
                message: "updated stash".to_string(),
                branch: Some("main".to_string()),
                timestamp: 1,
            }]
            .into(),
        };
    })
    .unwrap();

    project
        .update(cx, |project, cx| project.git_scans_complete(cx))
        .await;
    cx.run_until_parked();

    cx.draw(
        point(px(0.), px(0.)),
        gpui::size(px(1200.), px(800.)),
        |_, _| git_graph.clone().into_any_element(),
    );
    cx.run_until_parked();

    let reloaded_shas = git_graph.read_with(&*cx, |graph, _| {
        graph
            .graph_data
            .commits
            .iter()
            .map(|commit| commit.data.sha)
            .collect::<Vec<_>>()
    });
    assert_eq!(reloaded_shas, vec![updated_head, updated_stash]);
}

#[gpui::test]
async fn test_graph_data_reloaded_after_tag_created(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        json!({
            ".git": {},
            "file.txt": "content",
        }),
    )
    .await;

    let head = Oid::from_bytes(&[1; 20]).unwrap();
    fs.set_graph_commits(
        Path::new("/project/.git"),
        vec![Arc::new(InitialGraphCommitData {
            sha: head,
            parents: smallvec![],
            ref_names: vec!["HEAD -> main".into()],
        })],
    );

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("should have a repository")
    });

    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });
    let workspace_weak = multi_workspace.read_with(&*cx, |multi, _| multi.workspace().downgrade());
    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace_weak,
            None,
            window,
            cx,
        )
    });
    cx.run_until_parked();

    let ref_names_of_head = |cx: &mut gpui::VisualTestContext| {
        git_graph.read_with(&*cx, |graph, _| {
            graph
                .graph_data
                .commits
                .iter()
                .map(|commit| commit.data.ref_names.clone())
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(
        ref_names_of_head(cx),
        vec![vec![SharedString::from("HEAD -> main")]]
    );

    fs.set_graph_commits(
        Path::new("/project/.git"),
        vec![Arc::new(InitialGraphCommitData {
            sha: head,
            parents: smallvec![],
            ref_names: vec!["HEAD -> main".into(), "tag: v1.0.0".into()],
        })],
    );
    repository
        .update(cx, |repository, _| {
            repository.create_tag("v1.0.0".to_string(), head.to_string())
        })
        .await
        .unwrap()
        .unwrap();
    cx.run_until_parked();

    cx.draw(
        point(px(0.), px(0.)),
        gpui::size(px(1200.), px(800.)),
        |_, _| git_graph.clone().into_any_element(),
    );
    cx.run_until_parked();

    assert_eq!(
        ref_names_of_head(cx),
        vec![vec![
            SharedString::from("HEAD -> main"),
            SharedString::from("tag: v1.0.0"),
        ]]
    );
}

#[gpui::test]
async fn test_git_graph_row_at_position_rounding(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        serde_json::json!({
            ".git": {},
            "file.txt": "content",
        }),
    )
    .await;

    let mut rng = StdRng::seed_from_u64(42);
    let commits = generate_random_commit_dag(&mut rng, 10, false);
    fs.set_graph_commits(Path::new("/project/.git"), commits.clone());

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("should have a repository")
    });

    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });

    let workspace_weak = multi_workspace.read_with(&*cx, |multi, _| multi.workspace().downgrade());

    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace_weak,
            None,
            window,
            cx,
        )
    });
    cx.run_until_parked();

    git_graph.update_in(cx, |graph, window, cx| {
        assert!(
            graph.graph_data.commits.len() >= 10,
            "graph should load dummy commits"
        );

        let row_height = GitGraph::row_height(window, cx);
        let origin_y = px(100.0);
        graph.graph_canvas_bounds.set(Some(Bounds {
            origin: point(px(0.0), origin_y),
            size: gpui::size(px(100.0), row_height * 50.0),
        }));

        // Scroll down by half a row so the row under a position near the
        // top of the canvas is row 1 rather than row 0.
        let scroll_offset = row_height * 0.75;
        graph.table_interaction_state.update(cx, |state, _| {
            state.set_scroll_offset(point(px(0.0), -scroll_offset))
        });
        let pos_y = origin_y + row_height * 0.5;
        let absolute_calc_row = graph.row_at_position(pos_y, window, cx);

        assert_eq!(
            absolute_calc_row,
            Some(1),
            "Row calculation should yield absolute row exactly"
        );
    });
}

#[gpui::test]
async fn test_focus_handle_focuses_search_editor(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        serde_json::json!({
            ".git": {},
            "file.txt": "content",
        }),
    )
    .await;

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("should have a repository")
    });

    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });
    let workspace_weak = multi_workspace.read_with(&*cx, |multi, _| multi.workspace().downgrade());

    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace_weak,
            None,
            window,
            cx,
        )
    });
    cx.run_until_parked();

    git_graph.update_in(cx, |graph, window, cx| {
        window.focus(&graph.focus_handle(cx), cx);
        assert!(
            graph
                .search_state
                .editor
                .read(cx)
                .focus_handle(cx)
                .is_focused(window),
            "focusing the git graph item should focus the search editor"
        );
    });
}

#[gpui::test]
async fn test_row_height_matches_uniform_list_item_height(cx: &mut TestAppContext) {
    init_test(cx);

    cx.update(|cx| {
        SettingsStore::update_global(cx, |store, cx| {
            store.update_user_settings(cx, |settings| {
                *settings.theme = ThemeSettingsContent {
                    ui_font_size: Some(12.7.into()),
                    ..Default::default()
                }
            });
        })
    });

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        serde_json::json!({
            ".git": {},
            "file.txt": "content",
        }),
    )
    .await;

    let mut rng = StdRng::seed_from_u64(99);
    let commits = generate_random_commit_dag(&mut rng, 20, false);
    fs.set_graph_commits(Path::new("/project/.git"), commits);

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("should have a repository")
    });

    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });

    let workspace_weak = multi_workspace.read_with(&*cx, |multi, _| multi.workspace().downgrade());

    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace_weak,
            None,
            window,
            cx,
        )
    });
    cx.run_until_parked();

    cx.draw(
        point(px(0.), px(0.)),
        gpui::size(px(1200.), px(800.)),
        |_, _| git_graph.clone().into_any_element(),
    );
    cx.run_until_parked();

    git_graph.update_in(cx, |graph, window, cx| {
        let commit_count = graph.graph_data.commits.len();
        assert!(
            commit_count > 0,
            "need at least one commit to measure item height"
        );

        let table_state = graph.table_interaction_state.read(cx);
        let item_size = table_state.scroll_handle.0.borrow().last_item_size.expect(
            "uniform_list should have populated last_item_size after draw(); \
                 the table has not been laid out",
        );

        let measured_item_height = item_size.contents.height / commit_count as f32;
        let computed_row_height = GitGraph::row_height(window, cx);

        assert_eq!(
            computed_row_height, measured_item_height,
            "GitGraph::row_height ({}) must exactly match the height that \
             uniform_list measured for each table row ({}). \
             A mismatch means the canvas and table rows will drift when scrolling.",
            computed_row_height, measured_item_height,
        );
    });
}

#[gpui::test]
async fn test_graph_canvas_resizes_with_detail_panel_in_same_frame(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        serde_json::json!({
            ".git": {},
            "file.txt": "content",
        }),
    )
    .await;

    let mut rng = StdRng::seed_from_u64(42);
    let commits = generate_random_commit_dag(&mut rng, 20, false);
    fs.set_graph_commits(Path::new("/project/.git"), commits);

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("should have a repository")
    });

    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });
    let workspace_weak = multi_workspace.read_with(&*cx, |multi, _| multi.workspace().downgrade());

    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace_weak,
            None,
            window,
            cx,
        )
    });
    cx.run_until_parked();

    let draw_and_measure = |cx: &mut gpui::VisualTestContext| {
        cx.draw(
            point(px(0.), px(0.)),
            gpui::size(px(1200.), px(800.)),
            |_, _| git_graph.clone().into_any_element(),
        );
        git_graph.read_with(&*cx, |graph, _| {
            graph
                .graph_canvas_bounds
                .get()
                .expect("graph canvas should have been painted")
                .size
                .width
        })
    };

    // Two frames so the column state has settled before measuring.
    draw_and_measure(cx);
    let width_without_panel = draw_and_measure(cx);

    git_graph.update(cx, |graph, cx| {
        graph.select_entry(0, ScrollStrategy::Nearest, cx);
    });
    cx.run_until_parked();
    let width_with_panel = draw_and_measure(cx);
    assert!(
        width_with_panel < width_without_panel,
        "opening the detail panel should shrink the graph canvas in the same frame \
         (without panel: {width_without_panel:?}, with panel: {width_with_panel:?})"
    );
    assert_eq!(width_with_panel, draw_and_measure(cx));

    git_graph.update_in(cx, |graph, window, cx| {
        graph.cancel(&Cancel, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        draw_and_measure(cx),
        width_without_panel,
        "closing the detail panel should restore the graph canvas width in the same frame"
    );
}

#[gpui::test]
async fn test_copy_selected_commit_tag_with_one_tag_copies_to_clipboard(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        serde_json::json!({
            ".git": {},
            "file.txt": "content",
        }),
    )
    .await;

    let commit_sha = Oid::from_bytes(&[1; 20]).unwrap();
    let commits = vec![Arc::new(InitialGraphCommitData {
        sha: commit_sha,
        parents: smallvec![],
        ref_names: vec![
            SharedString::from("HEAD -> main"),
            SharedString::from("origin/main"),
            SharedString::from("tag: v1.0.0"),
        ],
    })];
    fs.set_graph_commits(Path::new("/project/.git"), commits);

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("should have a repository")
    });

    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });
    let workspace = multi_workspace.read_with(&*cx, |multi, _| multi.workspace().clone());
    let workspace_weak = workspace.downgrade();

    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace_weak,
            None,
            window,
            cx,
        )
    });
    cx.run_until_parked();

    git_graph.update_in(cx, |graph, window, cx| {
        assert_eq!(graph.graph_data.commits.len(), 1);
        graph.selected_entry_idx = Some(0);
        graph.copy_selected_commit_tag(&CopyCommitTag, window, cx);
    });

    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()),
        Some("v1.0.0".to_string())
    );
}

#[gpui::test]
async fn test_copy_selected_commit_tag_with_multiple_tags_opens_picker_and_copies_selected_tag(
    cx: &mut TestAppContext,
) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        serde_json::json!({
            ".git": {},
            "file.txt": "content",
        }),
    )
    .await;

    let commit_sha = Oid::from_bytes(&[1; 20]).unwrap();
    let commits = vec![Arc::new(InitialGraphCommitData {
        sha: commit_sha,
        parents: smallvec![],
        ref_names: vec![
            SharedString::from("HEAD -> main"),
            SharedString::from("origin/main"),
            SharedString::from("tag: v1.0.0"),
            SharedString::from("tag: v1.1.0"),
        ],
    })];
    fs.set_graph_commits(Path::new("/project/.git"), commits);

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("should have a repository")
    });

    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });
    let workspace = multi_workspace.read_with(&*cx, |multi, _| multi.workspace().clone());
    let workspace_weak = workspace.downgrade();

    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace_weak,
            None,
            window,
            cx,
        )
    });
    cx.run_until_parked();

    git_graph.update_in(cx, |graph, window, cx| {
        assert_eq!(graph.graph_data.commits.len(), 1);
        graph.selected_entry_idx = Some(0);
        graph.copy_selected_commit_tag(&CopyCommitTag, window, cx);
    });

    // Ensure that nothing has been copied at this point
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()), None);

    let picker = workspace.update(cx, |workspace, cx| {
        workspace
            .active_modal::<CommitTagPicker>(cx)
            .expect("commit tag picker is not open")
            .read(cx)
            .picker
            .clone()
    });

    picker.read_with(cx, |picker, _| {
        assert_eq!(picker.delegate.selected_index, 0);
        assert_eq!(
            picker.delegate.tag_names,
            [SharedString::from("v1.0.0"), SharedString::from("v1.1.0")]
        );
    });

    cx.dispatch_action(menu::Confirm);
    cx.run_until_parked();

    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()),
        Some("v1.0.0".to_string())
    );
}

#[gpui::test]
async fn test_open_at_commit_reuses_loaded_graph(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        json!({ ".git": {}, "file.txt": "content" }),
    )
    .await;

    let first_sha = Oid::from_bytes(&[1; 20]).expect("valid commit SHA");
    let second_sha = Oid::from_bytes(&[2; 20]).expect("valid commit SHA");
    fs.set_graph_commits(
        Path::new("/project/.git"),
        vec![
            Arc::new(InitialGraphCommitData {
                sha: second_sha,
                parents: smallvec![first_sha],
                ref_names: vec!["HEAD -> main".into()],
            }),
            Arc::new(InitialGraphCommitData {
                sha: first_sha,
                parents: smallvec![],
                ref_names: Vec::new(),
            }),
        ],
    );
    fs.set_commit_data(
        Path::new("/project/.git"),
        [first_sha, second_sha].map(|sha| {
            (
                CommitData {
                    sha,
                    parents: smallvec![],
                    author_name: "Author".into(),
                    author_email: "author@example.com".into(),
                    commit_timestamp: 1_700_000_000,
                    subject: "Commit subject".into(),
                    message: "Commit message".into(),
                },
                false,
            )
        }),
    );

    let project = Project::test(fs, [Path::new("/project")], cx).await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("should have a repository")
    });
    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });
    let workspace = multi_workspace.read_with(&*cx, |multi, _| multi.workspace().clone());
    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace.downgrade(),
            None,
            window,
            cx,
        )
    });
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.add_item_to_active_pane(Box::new(git_graph.clone()), None, true, window, cx);
    });
    cx.run_until_parked();

    git_graph.update(cx, |graph, cx| {
        graph.select_commit_by_sha(first_sha, cx);
    });
    cx.run_until_parked();
    git_graph.update(cx, |graph, cx| {
        graph.select_commit_by_sha(second_sha, cx);
    });
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, window, cx| {
        open_or_reuse_graph(
            workspace,
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            LogSource::All,
            Some(first_sha.to_string()),
            window,
            cx,
        );
    });
    cx.run_until_parked();

    git_graph.read_with(&*cx, |graph, _| {
        assert_eq!(graph.selected_entry_idx, Some(1));
    });
}

#[gpui::test]
async fn test_go_back_from_commit_view_returns_to_git_graph(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        json!({ ".git": {}, "file.txt": "content" }),
    )
    .await;

    let first_sha = Oid::from_bytes(&[1; 20]).expect("valid commit SHA");
    fs.set_graph_commits(
        Path::new("/project/.git"),
        vec![Arc::new(InitialGraphCommitData {
            sha: first_sha,
            parents: smallvec![],
            ref_names: vec!["HEAD -> main".into()],
        })],
    );
    fs.set_commit_data(
        Path::new("/project/.git"),
        [(
            CommitData {
                sha: first_sha,
                parents: smallvec![],
                author_name: "Author".into(),
                author_email: "author@example.com".into(),
                commit_timestamp: 1_700_000_000,
                subject: "Commit subject".into(),
                message: "Commit message".into(),
            },
            false,
        )],
    );

    let project = Project::test(fs, [Path::new("/project")], cx).await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("should have a repository")
    });

    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });
    let workspace = multi_workspace.read_with(&*cx, |multi, _| multi.workspace().clone());

    // Open a file first, so there's something in nav history before the Git Graph tab.
    let buffer = project
        .update(cx, |project, cx| {
            project.open_local_buffer(Path::new("/project/file.txt"), cx)
        })
        .await
        .expect("file should open");
    let buffer_editor = cx.new_window_entity(|window, cx| {
        Editor::for_buffer(buffer, Some(project.clone()), window, cx)
    });
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.add_item_to_active_pane(Box::new(buffer_editor.clone()), None, true, window, cx);
    });
    cx.run_until_parked();

    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace.downgrade(),
            None,
            window,
            cx,
        )
    });
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.add_item_to_active_pane(Box::new(git_graph.clone()), None, true, window, cx);
    });
    cx.run_until_parked();

    git_graph.update(cx, |graph, cx| {
        graph.select_commit_by_sha(first_sha, cx);
    });
    cx.run_until_parked();

    git_graph.update_in(cx, |graph, window, cx| {
        graph.open_selected_commit_view(window, cx);
    });
    cx.run_until_parked();

    let pane = workspace.read_with(cx, |workspace, _| workspace.active_pane().clone());

    pane.read_with(cx, |pane, _cx| {
        assert!(
            pane.active_item()
                .and_then(|item| item.downcast::<CommitView>())
                .is_some(),
            "expected the commit diff view to be active after opening a commit"
        );
    });

    pane.update_in(cx, |pane, window, cx| {
        pane.navigate_backward(&Default::default(), window, cx);
    });
    cx.run_until_parked();

    pane.read_with(cx, |pane, _cx| {
        let active_git_graph = pane
            .active_item()
            .and_then(|item| item.downcast::<GitGraph>());
        assert_eq!(
            active_git_graph,
            Some(git_graph.clone()),
            "Go Back from the commit diff view should return to the Git Graph view"
        );
    });
}

#[gpui::test]
async fn test_git_graph_navigation(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        serde_json::json!({
            ".git": {},
            "file.txt": "content",
        }),
    )
    .await;

    let mut rng = StdRng::seed_from_u64(42);
    let commits = generate_random_commit_dag(&mut rng, 10, false);
    fs.set_graph_commits(Path::new("/project/.git"), commits);

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("should have a repository")
    });

    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });

    let workspace = multi_workspace.read_with(&*cx, |multi, _| multi.workspace().clone());
    let workspace_weak = workspace.downgrade();

    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace_weak,
            None,
            window,
            cx,
        )
    });
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.add_item_to_active_pane(Box::new(git_graph.clone()), None, true, window, cx);
    });
    cx.run_until_parked();

    git_graph.update_in(cx, |graph, window, cx| {
        graph.focus_handle(cx).focus(window, cx);
    });
    cx.run_until_parked();

    cx.draw(
        point(px(0.), px(0.)),
        gpui::size(px(1200.), px(800.)),
        |_, _| multi_workspace.clone().into_any_element(),
    );
    cx.run_until_parked();

    git_graph.update_in(cx, |graph, window, cx| {
        graph.focus_handle(cx).focus(window, cx);
    });
    cx.run_until_parked();

    git_graph.read_with(&*cx, |graph, _| {
        assert_eq!(graph.graph_data.commits.len(), 10);
    });
    git_graph.read_with(&*cx, |graph, _| {
        assert_eq!(graph.selected_entry_idx, None);
    });

    git_graph.update_in(cx, |graph, window, cx| {
        graph.select_first(&menu::SelectFirst, window, cx);
    });
    cx.run_until_parked();
    git_graph.read_with(&*cx, |graph, _| {
        assert_eq!(graph.selected_entry_idx, Some(0));
    });

    let scroll_step = git_graph.update_in(cx, |graph, window, cx| {
        (graph.visible_row_count(window, cx) / 2).max(1)
    });

    cx.dispatch_action(ScrollDown);
    cx.run_until_parked();
    git_graph.read_with(&*cx, |graph, _| {
        assert_eq!(graph.selected_entry_idx, Some(scroll_step));
    });

    cx.dispatch_action(ScrollUp);
    cx.run_until_parked();
    git_graph.read_with(&*cx, |graph, _| {
        assert_eq!(graph.selected_entry_idx, Some(0));
    });

    git_graph.update_in(cx, |graph, window, cx| {
        graph.select_next(&menu::SelectNext, window, cx);
    });
    cx.run_until_parked();
    git_graph.read_with(&*cx, |graph, _| {
        assert_eq!(graph.selected_entry_idx, Some(1));
    });

    git_graph.update_in(cx, |graph, window, cx| {
        graph.select_prev(&menu::SelectPrevious, window, cx);
    });
    cx.run_until_parked();
    git_graph.read_with(&*cx, |graph, _| {
        assert_eq!(graph.selected_entry_idx, Some(0));
    });

    git_graph.update_in(cx, |graph, window, cx| {
        graph.select_last(&menu::SelectLast, window, cx);
    });
    cx.run_until_parked();
    git_graph.read_with(&*cx, |graph, _| {
        assert_eq!(graph.selected_entry_idx, Some(9));
    });

    cx.dispatch_action(ScrollDown);
    cx.run_until_parked();
    git_graph.read_with(&*cx, |graph, _| {
        assert_eq!(graph.selected_entry_idx, Some(9));
    });

    git_graph.update_in(cx, |graph, window, cx| {
        graph.select_next(&menu::SelectNext, window, cx);
    });
    cx.run_until_parked();
    git_graph.read_with(&*cx, |graph, _| {
        assert_eq!(graph.selected_entry_idx, Some(9));
    });

    git_graph.update_in(cx, |graph, window, cx| {
        graph.select_prev(&menu::SelectPrevious, window, cx);
    });
    cx.run_until_parked();
    git_graph.read_with(&*cx, |graph, _| {
        assert_eq!(graph.selected_entry_idx, Some(8));
    });

    git_graph.update(cx, |graph, cx| {
        graph.selected_entry_idx = None;
        cx.notify();
    });
    cx.run_until_parked();
    git_graph.update_in(cx, |graph, window, cx| {
        graph.select_prev(&menu::SelectPrevious, window, cx);
    });
    cx.run_until_parked();
    git_graph.read_with(&*cx, |graph, _| {
        assert_eq!(graph.selected_entry_idx, Some(0));
    });

    git_graph.update(cx, |graph, cx| {
        graph.selected_entry_idx = None;
        cx.notify();
    });
    cx.run_until_parked();
    git_graph.update_in(cx, |graph, window, cx| {
        graph.select_next(&menu::SelectNext, window, cx);
    });
    cx.run_until_parked();
    git_graph.read_with(&*cx, |graph, _| {
        assert_eq!(graph.selected_entry_idx, Some(0));
    });
}

#[gpui::test]
async fn test_global_git_command_task_runs_from_context_menu(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        json!({
            ".git": {},
            "file.txt": "content",
        }),
    )
    .await;

    let commit_sha = Oid::try_from("abcdef1234567890abcdef1234567890abcdef12")
        .expect("commit SHA should be valid");
    fs.set_graph_commits(
        Path::new("/project/.git"),
        vec![Arc::new(InitialGraphCommitData {
            sha: commit_sha,
            parents: SmallVec::new(),
            ref_names: Vec::new(),
        })],
    );

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("project should have an active repository")
    });
    let task_inventory = project.read_with(cx, |project, cx| {
        project
            .task_store()
            .read(cx)
            .task_inventory()
            .cloned()
            .expect("project should have a task inventory")
    });

    task_inventory.update(cx, |inventory, _| {
        inventory
            .update_file_based_tasks(
                TaskSettingsLocation::Global(Path::new("/tasks.json")),
                Some(
                    &serde_json::to_string(&json!([
                        // Tagged global task that should be scheduled from the Git graph context menu.
                        {
                            "label": "Git Show $ZZZ_GIT_SHA_SHORT",
                            "command": "git",
                            "args": ["show", "$ZZZ_GIT_SHA"],
                            "cwd": "$ZZZ_GIT_REPOSITORY_PATH",
                            "env": {
                                "REPOSITORY": "$ZZZ_GIT_REPOSITORY_NAME",
                            },
                            "tags": [GIT_COMMAND_TASK_TAG],
                        },
                        // Untagged task that should not appear in the Git graph context menu.
                        {
                            "label": "Git Status",
                            "command": "git",
                            "args": ["status"],
                        },
                        // Tagged task that still should not appear because Git graph task contexts
                        // do not provide editor-specific variables.
                        {
                            "label": "Print File $ZZZ_FILE",
                            "command": "echo",
                            "args": ["$ZZZ_FILE"],
                            "tags": [GIT_COMMAND_TASK_TAG],
                        },
                    ]))
                    .expect("tasks JSON should serialize"),
                ),
            )
            .expect("tasks should parse");
    });

    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });
    let workspace = multi_workspace.read_with(&*cx, |multi_workspace, _| {
        multi_workspace.workspace().clone()
    });
    let workspace_weak = workspace.downgrade();

    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace_weak,
            None,
            window,
            cx,
        )
    });
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.add_item_to_active_pane(Box::new(git_graph.clone()), None, true, window, cx);
    });
    cx.run_until_parked();

    git_graph.update_in(cx, |git_graph, window, cx| {
        assert_eq!(git_graph.graph_data.commits.len(), 1);
        git_graph.deploy_entry_context_menu(point(px(20.), px(20.)), 0, None, window, cx);
    });
    cx.run_until_parked();

    let context_menu = git_graph.read_with(&*cx, |git_graph, _| {
        git_graph
            .context_menu
            .as_ref()
            .expect("context menu should be open")
            .menu
            .clone()
    });
    context_menu.update_in(cx, |context_menu, window, cx| {
        context_menu
            .select_last(window, cx)
            .expect("custom Git task should be selectable");
        context_menu.confirm(&menu::Confirm, window, cx);
    });
    cx.run_until_parked();

    let (task_source_kind, resolved_task) = task_inventory.read_with(&*cx, |inventory, _| {
        inventory
            .last_scheduled_task(None)
            .expect("custom Git task should be scheduled")
    });

    assert_matches!(
        task_source_kind,
        TaskSourceKind::AbsPath { .. },
        "scheduled task should come from global tasks"
    );
    assert_eq!(resolved_task.resolved_label, "Git Show abcdef1");
    assert_eq!(resolved_task.resolved.command, Some("git".to_string()));
    assert_eq!(
        resolved_task.resolved.args,
        vec![
            "show".to_string(),
            "abcdef1234567890abcdef1234567890abcdef12".to_string(),
        ]
    );
    assert_eq!(
        resolved_task.resolved.cwd,
        Some(Path::new("/project").to_path_buf())
    );
    assert_eq!(
        resolved_task.resolved.env.get("REPOSITORY"),
        Some(&"project".to_string())
    );
}

#[gpui::test]
async fn test_global_git_command_task_runs_from_ref_context_menu(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        Path::new("/project"),
        json!({
            ".git": {},
            "file.txt": "content",
        }),
    )
    .await;

    let commit_sha = Oid::try_from("abcdef1234567890abcdef1234567890abcdef12")
        .expect("commit SHA should be valid");
    fs.set_graph_commits(
        Path::new("/project/.git"),
        vec![Arc::new(InitialGraphCommitData {
            sha: commit_sha,
            parents: SmallVec::new(),
            ref_names: vec!["HEAD -> feature-x".into()],
        })],
    );

    let project = Project::test(fs.clone(), [Path::new("/project")], cx).await;
    cx.run_until_parked();

    let repository = project.read_with(cx, |project, cx| {
        project
            .active_repository(cx)
            .expect("project should have an active repository")
    });
    let task_inventory = project.read_with(cx, |project, cx| {
        project
            .task_store()
            .read(cx)
            .task_inventory()
            .cloned()
            .expect("project should have a task inventory")
    });

    task_inventory.update(cx, |inventory, _| {
        inventory
            .update_file_based_tasks(
                TaskSettingsLocation::Global(Path::new("/tasks.json")),
                Some(
                    &serde_json::to_string(&json!([
                        {
                            "label": "Check out $ZZZ_GIT_REF",
                            "command": "git",
                            "args": ["checkout", "$ZZZ_GIT_REF"],
                            "cwd": "$ZZZ_GIT_REPOSITORY_PATH",
                            "tags": [GIT_COMMAND_TASK_TAG],
                        },
                    ]))
                    .expect("tasks JSON should serialize"),
                ),
            )
            .expect("tasks should parse");
    });

    let (multi_workspace, cx) = cx.add_window_view(|window, cx| {
        workspace::MultiWorkspace::test_new(project.clone(), window, cx)
    });
    let workspace = multi_workspace.read_with(&*cx, |multi_workspace, _| {
        multi_workspace.workspace().clone()
    });
    let workspace_weak = workspace.downgrade();

    let git_graph = cx.new_window_entity(|window, cx| {
        GitGraph::new(
            repository.read(cx).id,
            project.read(cx).git_store().clone(),
            workspace_weak,
            None,
            window,
            cx,
        )
    });
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.add_item_to_active_pane(Box::new(git_graph.clone()), None, true, window, cx);
    });
    cx.run_until_parked();

    git_graph.update_in(cx, |git_graph, window, cx| {
        assert_eq!(git_graph.graph_data.commits.len(), 1);
        git_graph.deploy_entry_context_menu(
            point(px(20.), px(20.)),
            0,
            Some("feature-x".into()),
            window,
            cx,
        );
    });
    cx.run_until_parked();

    let context_menu = git_graph.read_with(&*cx, |git_graph, _| {
        git_graph
            .context_menu
            .as_ref()
            .expect("context menu should be open")
            .menu
            .clone()
    });
    context_menu.update_in(cx, |context_menu, window, cx| {
        context_menu
            .select_last(window, cx)
            .expect("custom Git task should be selectable");
        context_menu.confirm(&menu::Confirm, window, cx);
    });
    cx.run_until_parked();

    let (_task_source_kind, resolved_task) = task_inventory.read_with(&*cx, |inventory, _| {
        inventory
            .last_scheduled_task(None)
            .expect("custom Git task should be scheduled")
    });

    assert_eq!(resolved_task.resolved_label, "Check out feature-x");
    assert_eq!(
        resolved_task.resolved.args,
        vec!["checkout".to_string(), "feature-x".to_string()]
    );
}

#[test]
fn test_ref_name_from_decoration() {
    assert_eq!(
        GitGraph::ref_name_from_decoration("HEAD -> main"),
        Some("main".into())
    );
    assert_eq!(
        GitGraph::ref_name_from_decoration("main"),
        Some("main".into())
    );
    assert_eq!(
        GitGraph::ref_name_from_decoration("origin/main"),
        Some("origin/main".into())
    );
    assert_eq!(
        GitGraph::ref_name_from_decoration("tag: v1.0"),
        Some("v1.0".into())
    );
    assert_eq!(GitGraph::ref_name_from_decoration("HEAD"), None);
}
