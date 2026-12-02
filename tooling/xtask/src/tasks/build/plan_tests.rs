//! Tests for the build planner.

use super::*;

fn request(targets: Vec<Target>) -> BuildRequest {
    BuildRequest {
        targets,
        formats: Vec::new(),
        profile: Profile::Release,
        channel: Channel::Dev,
        container: ContainerPolicy::Never,
        pgo: PgoMode::Off,
        jobs: Some(4),
        offline: false,
        sccache: false,
        min_pgo_functions: 100_000,
        require_pgo: false,
        allow_stale_pgo: true,
    }
}

#[test]
fn plan_is_topologically_valid() {
    let workspace = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let plan = assemble(&workspace, &request(vec![Target::LinuxX86_64])).expect("plan builds");
    plan.validate().expect("plan is valid");
    assert!(
        plan.tasks
            .iter()
            .any(|task| task.id == "bundle:x86_64-unknown-linux-gnu")
    );
    assert!(
        plan.tasks
            .iter()
            .any(|task| task.id == "verify:x86_64-unknown-linux-gnu")
    );
}

#[test]
fn duplicate_task_ids_are_rejected() {
    let workspace = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let plan = assemble(&workspace, &request(vec![Target::LinuxX86_64])).expect("plan builds");
    let mut duplicated = plan.clone();
    duplicated.tasks.push(plan.tasks[0].clone());
    assert!(duplicated.validate().is_err());
}

#[test]
fn bundle_tasks_share_one_cargo_lock_and_claim_the_whole_budget() {
    let workspace = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let plan = assemble(
        &workspace,
        &request(vec![Target::LinuxX86_64, Target::MacAarch64]),
    )
    .expect("plan builds");
    let mut seen = 0;
    for task in &plan.tasks {
        if task.id.starts_with("bundle:") {
            seen += 1;
            // Cargo locks the target directory for the whole build, so the
            // tasks cannot overlap; splitting the budget would only leave
            // cores idle.
            assert_eq!(task.jobs, 4);
            assert_eq!(task.exclusive.as_deref(), Some("target"));
        }
    }
    assert_eq!(seen, 2);
}

#[test]
fn development_profiles_do_not_package_artifacts() {
    let workspace = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut request = request(vec![Target::LinuxX86_64]);
    request.profile = Profile::Dev;
    assert!(assemble(&workspace, &request).is_err());
    request.profile = Profile::Dbg;
    assert!(assemble(&workspace, &request).is_err());
}

#[test]
fn linux_native_only_applies_to_linux() {
    let workspace = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut request = request(vec![Target::MacAarch64]);
    request.profile = Profile::LinuxNative;
    assert!(assemble(&workspace, &request).is_err());

    request.targets = vec![Target::LinuxX86_64];
    assert!(assemble(&workspace, &request).is_ok());
}

#[test]
fn unsupported_formats_are_rejected() {
    let workspace = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut request = request(vec![Target::MacAarch64]);
    request.formats = vec![Format::Deb];
    assert!(assemble(&workspace, &request).is_err());
}
