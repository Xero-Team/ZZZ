use gpui::{AppContext as _, BorrowAppContext, Context, TestAppContext};
use language::{AutoindentMode, Buffer};
use settings::SettingsStore;
use std::num::NonZeroU32;

use crate::python::{
    normalize_pyright_analysis_configuration, python_module_name_from_relative_path,
};

#[test]
fn test_normalize_legacy_basedpyright_analysis_configuration() {
    let mut workspace_configuration = serde_json::json!({
        "basedpyright.analysis": {
            "diagnosticMode": "workspace",
            "typeCheckingMode": "basic"
        }
    });

    normalize_pyright_analysis_configuration(&mut workspace_configuration, "basedpyright");

    assert_eq!(
        workspace_configuration,
        serde_json::json!({
            "basedpyright": {
                "analysis": {
                    "diagnosticMode": "workspace",
                    "typeCheckingMode": "basic"
                }
            },
            "basedpyright.analysis": {
                "diagnosticMode": "workspace",
                "typeCheckingMode": "basic"
            }
        })
    );
}

#[test]
fn test_normalize_nested_basedpyright_analysis_configuration() {
    let mut workspace_configuration = serde_json::json!({
        "basedpyright": {
            "analysis": {
                "diagnosticMode": "workspace"
            },
            "unrelated": true
        }
    });

    normalize_pyright_analysis_configuration(&mut workspace_configuration, "basedpyright");

    assert_eq!(
        workspace_configuration,
        serde_json::json!({
            "basedpyright": {
                "analysis": {
                    "diagnosticMode": "workspace"
                },
                "unrelated": true
            },
            "basedpyright.analysis": {
                "diagnosticMode": "workspace"
            }
        })
    );
}

#[test]
fn test_normalize_merges_both_analysis_configuration_with_conflicts() {
    let mut workspace_configuration = serde_json::json!({
        "basedpyright": {
            "analysis": {
                "diagnosticMode": "workspace",
            }
        },
        "basedpyright.analysis": {
            "typeCheckingMode": "standard",
            "diagnosticMode": "openFilesOnly"
        }
    });

    normalize_pyright_analysis_configuration(&mut workspace_configuration, "basedpyright");

    assert_eq!(
        workspace_configuration,
        serde_json::json!({
            "basedpyright": {
                "analysis": {
                    "diagnosticMode": "workspace",
                    "typeCheckingMode": "standard",
                }
            },
            "basedpyright.analysis": {
                "diagnosticMode": "workspace",
                "typeCheckingMode": "standard",
            }
        })
    );
}

#[test]
fn test_normalize_pyright_analysis_configuration() {
    let mut workspace_configuration = serde_json::json!({
        "python.analysis": {
            "diagnosticMode": "workspace",
            "typeCheckingMode": "basic"
        }
    });

    normalize_pyright_analysis_configuration(&mut workspace_configuration, "python");

    assert_eq!(
        workspace_configuration,
        serde_json::json!({
            "python": {
                "analysis": {
                    "diagnosticMode": "workspace",
                    "typeCheckingMode": "basic"
                }
            },
            "python.analysis": {
                "diagnosticMode": "workspace",
                "typeCheckingMode": "basic"
            }
        })
    );
}

#[gpui::test]
async fn test_conda_activation_script_injection(cx: &mut TestAppContext) {
    use language::{LanguageName, Toolchain, ToolchainLister};
    use settings::{CondaManager, VenvSettings};
    use task::ShellKind;

    use crate::python::PythonToolchainProvider;

    cx.executor().allow_parking();

    cx.update(|cx| {
        let test_settings = SettingsStore::test(cx);
        cx.set_global(test_settings);
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |s| {
                s.terminal
                    .get_or_insert_with(Default::default)
                    .project
                    .detect_venv = Some(VenvSettings::On {
                    activate_script: None,
                    venv_name: None,
                    directories: None,
                    conda_manager: Some(CondaManager::Conda),
                });
            });
        });
    });

    let fs = project::FakeFs::new(cx.executor());
    let provider = PythonToolchainProvider::new(fs);
    let malicious_name = "foo; rm -rf /";

    let manager_executable = std::env::current_exe().unwrap();

    let data = serde_json::json!({
        "name": malicious_name,
        "kind": "Conda",
        "executable": "/tmp/conda/bin/python",
        "version": serde_json::Value::Null,
        "prefix": serde_json::Value::Null,
        "arch": serde_json::Value::Null,
        "displayName": serde_json::Value::Null,
        "project": serde_json::Value::Null,
        "symlinks": serde_json::Value::Null,
        "manager": {
            "executable": manager_executable,
            "version": serde_json::Value::Null,
            "tool": "Conda",
        },
    });

    let toolchain = Toolchain::try_new(
        "test".into(),
        vfs::NativePath::from_unix_bytes(b"/tmp/conda").unwrap(),
        LanguageName::new_static("Python"),
        data,
    )
    .unwrap();

    let script = cx
        .update(|cx| provider.activation_script(&toolchain, ShellKind::Posix, cx))
        .await;

    assert!(
        script
            .iter()
            .any(|s| s.contains("conda activate 'foo; rm -rf /'")),
        "Script should contain quoted malicious name, actual: {:?}",
        script
    );
}

#[gpui::test]
async fn test_conda_activation_skips_when_name_missing(cx: &mut TestAppContext) {
    use language::{LanguageName, Toolchain, ToolchainLister};
    use settings::{CondaManager, VenvSettings};
    use task::ShellKind;

    use crate::python::PythonToolchainProvider;

    cx.executor().allow_parking();

    cx.update(|cx| {
        let test_settings = SettingsStore::test(cx);
        cx.set_global(test_settings);
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |s| {
                s.terminal
                    .get_or_insert_with(Default::default)
                    .project
                    .detect_venv = Some(VenvSettings::On {
                    activate_script: None,
                    venv_name: None,
                    directories: None,
                    conda_manager: Some(CondaManager::Conda),
                });
            });
        });
    });

    let fs = project::FakeFs::new(cx.executor());
    let provider = PythonToolchainProvider::new(fs);
    let manager_executable = std::env::current_exe().unwrap();

    let data = serde_json::json!({
        "name": serde_json::Value::Null,
        "kind": "Conda",
        "executable": "/tmp/conda/bin/python",
        "version": serde_json::Value::Null,
        "prefix": serde_json::Value::Null,
        "arch": serde_json::Value::Null,
        "displayName": serde_json::Value::Null,
        "project": serde_json::Value::Null,
        "symlinks": serde_json::Value::Null,
        "manager": {
            "executable": manager_executable,
            "version": serde_json::Value::Null,
            "tool": "Conda",
        },
    });

    let toolchain = Toolchain::try_new(
        "test".into(),
        vfs::NativePath::from_unix_bytes(b"/tmp/conda").unwrap(),
        LanguageName::new_static("Python"),
        data,
    )
    .unwrap();

    let script = cx
        .update(|cx| provider.activation_script(&toolchain, ShellKind::Posix, cx))
        .await;

    assert!(
        script.is_empty(),
        "Nameless conda toolchains must not fall back to `conda activate base`, actual: {:?}",
        script
    );
}

#[gpui::test]
async fn test_conda_activation_skips_unquotable_name(cx: &mut TestAppContext) {
    use language::{LanguageName, Toolchain, ToolchainLister};
    use settings::{CondaManager, VenvSettings};
    use task::ShellKind;

    use crate::python::PythonToolchainProvider;

    cx.executor().allow_parking();

    cx.update(|cx| {
        let test_settings = SettingsStore::test(cx);
        cx.set_global(test_settings);
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |s| {
                s.terminal
                    .get_or_insert_with(Default::default)
                    .project
                    .detect_venv = Some(VenvSettings::On {
                    activate_script: None,
                    venv_name: None,
                    directories: None,
                    conda_manager: Some(CondaManager::Conda),
                });
            });
        });
    });

    let fs = project::FakeFs::new(cx.executor());
    let provider = PythonToolchainProvider::new(fs);
    let unquotable_name = "foo\0bar";
    let manager_executable = std::env::current_exe().unwrap();

    let data = serde_json::json!({
        "name": unquotable_name,
        "kind": "Conda",
        "executable": "/tmp/conda/bin/python",
        "version": serde_json::Value::Null,
        "prefix": serde_json::Value::Null,
        "arch": serde_json::Value::Null,
        "displayName": serde_json::Value::Null,
        "project": serde_json::Value::Null,
        "symlinks": serde_json::Value::Null,
        "manager": {
            "executable": manager_executable,
            "version": serde_json::Value::Null,
            "tool": "Conda",
        },
    });

    let toolchain = Toolchain::try_new(
        "test".into(),
        vfs::NativePath::from_unix_bytes(b"/tmp/conda").unwrap(),
        LanguageName::new_static("Python"),
        data,
    )
    .unwrap();

    let script = cx
        .update(|cx| provider.activation_script(&toolchain, ShellKind::Posix, cx))
        .await;

    assert!(
        !script.iter().any(|line| line.contains("conda activate")),
        "Unquotable conda env names must not emit any `conda activate` line, actual: {:?}",
        script
    );
}

#[gpui::test]
async fn test_python_autoindent(cx: &mut TestAppContext) {
    cx.executor().set_block_on_ticks(usize::MAX..=usize::MAX);
    let language = crate::language("python", tree_sitter_python::LANGUAGE.into());
    cx.update(|cx| {
        let test_settings = SettingsStore::test(cx);
        cx.set_global(test_settings);
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |s| {
                s.project.all_languages.defaults.tab_size = NonZeroU32::new(2);
            });
        });
    });

    cx.new(|cx| {
        let mut buffer = Buffer::local("", cx).with_language(language, cx);
        let append = |buffer: &mut Buffer, text: &str, cx: &mut Context<Buffer>| {
            let ix = buffer.len();
            buffer.edit([(ix..ix, text)], Some(AutoindentMode::EachLine), cx);
        };

        // indent after "def():"
        append(&mut buffer, "def a():\n", cx);
        assert_eq!(buffer.text(), "def a():\n  ");

        // preserve indent after blank line
        append(&mut buffer, "\n  ", cx);
        assert_eq!(buffer.text(), "def a():\n  \n  ");

        // indent after "if"
        append(&mut buffer, "if a:\n  ", cx);
        assert_eq!(buffer.text(), "def a():\n  \n  if a:\n    ");

        // preserve indent after statement
        append(&mut buffer, "b()\n", cx);
        assert_eq!(buffer.text(), "def a():\n  \n  if a:\n    b()\n    ");

        // preserve indent after statement
        append(&mut buffer, "else", cx);
        assert_eq!(buffer.text(), "def a():\n  \n  if a:\n    b()\n    else");

        // dedent "else""
        append(&mut buffer, ":", cx);
        assert_eq!(buffer.text(), "def a():\n  \n  if a:\n    b()\n  else:");

        // indent lines after else
        append(&mut buffer, "\n", cx);
        assert_eq!(
            buffer.text(),
            "def a():\n  \n  if a:\n    b()\n  else:\n    "
        );

        // indent after an open paren. the closing paren is not indented
        // because there is another token before it on the same line.
        append(&mut buffer, "foo(\n1)", cx);
        assert_eq!(
            buffer.text(),
            "def a():\n  \n  if a:\n    b()\n  else:\n    foo(\n      1)"
        );

        // dedent the closing paren if it is shifted to the beginning of the line
        let argument_ix = buffer.text().find('1').unwrap();
        buffer.edit(
            [(argument_ix..argument_ix + 1, "")],
            Some(AutoindentMode::EachLine),
            cx,
        );
        assert_eq!(
            buffer.text(),
            "def a():\n  \n  if a:\n    b()\n  else:\n    foo(\n    )"
        );

        // preserve indent after the close paren
        append(&mut buffer, "\n", cx);
        assert_eq!(
            buffer.text(),
            "def a():\n  \n  if a:\n    b()\n  else:\n    foo(\n    )\n    "
        );

        // manually outdent the last line
        let end_whitespace_ix = buffer.len() - 4;
        buffer.edit(
            [(end_whitespace_ix..buffer.len(), "")],
            Some(AutoindentMode::EachLine),
            cx,
        );
        assert_eq!(
            buffer.text(),
            "def a():\n  \n  if a:\n    b()\n  else:\n    foo(\n    )\n"
        );

        // preserve the newly reduced indentation on the next newline
        append(&mut buffer, "\n", cx);
        assert_eq!(
            buffer.text(),
            "def a():\n  \n  if a:\n    b()\n  else:\n    foo(\n    )\n\n"
        );

        // reset to a for loop statement
        let statement = "for i in range(10):\n  print(i)\n";
        buffer.edit([(0..buffer.len(), statement)], None, cx);

        // insert single line comment after each line
        let eol_ixs = statement
            .char_indices()
            .filter_map(|(ix, c)| if c == '\n' { Some(ix) } else { None })
            .collect::<Vec<usize>>();
        let editions = eol_ixs
            .iter()
            .enumerate()
            .map(|(i, &eol_ix)| (eol_ix..eol_ix, format!(" # comment {}", i + 1)))
            .collect::<Vec<(std::ops::Range<usize>, String)>>();
        buffer.edit(editions, Some(AutoindentMode::EachLine), cx);
        assert_eq!(
            buffer.text(),
            "for i in range(10): # comment 1\n  print(i) # comment 2\n"
        );

        // reset to a simple if statement
        buffer.edit([(0..buffer.len(), "if a:\n  b(\n  )")], None, cx);

        // dedent "else" on the line after a closing paren
        append(&mut buffer, "\n  else:\n", cx);
        assert_eq!(buffer.text(), "if a:\n  b(\n  )\nelse:\n  ");

        buffer
    });
}

#[test]
fn test_python_module_name_from_relative_path() {
    assert_eq!(
        python_module_name_from_relative_path("foo/bar.py"),
        Some("foo.bar".to_string())
    );
    assert_eq!(
        python_module_name_from_relative_path("foo/bar"),
        Some("foo.bar".to_string())
    );
    if cfg!(windows) {
        assert_eq!(
            python_module_name_from_relative_path("foo\\bar.py"),
            Some("foo.bar".to_string())
        );
        assert_eq!(
            python_module_name_from_relative_path("foo\\bar"),
            Some("foo.bar".to_string())
        );
    } else {
        assert_eq!(
            python_module_name_from_relative_path("foo\\bar.py"),
            Some("foo\\bar".to_string())
        );
        assert_eq!(
            python_module_name_from_relative_path("foo\\bar"),
            Some("foo\\bar".to_string())
        );
    }
}

#[test]
fn test_convert_ruff_schema() {
    use super::RuffLspAdapter;

    let raw_schema = serde_json::json!({
        "line-length": {
            "doc": "The line length to use when enforcing long-lines violations",
            "default": "88",
            "value_type": "int",
            "scope": null,
            "example": "line-length = 120",
            "deprecated": null
        },
        "lint.select": {
            "doc": "A list of rule codes or prefixes to enable",
            "default": "[\"E4\", \"E7\", \"E9\", \"F\"]",
            "value_type": "list[RuleSelector]",
            "scope": null,
            "example": "select = [\"E4\", \"E7\", \"E9\", \"F\", \"B\", \"Q\"]",
            "deprecated": null
        },
        "lint.isort.case-sensitive": {
            "doc": "Sort imports taking into account case sensitivity.",
            "default": "false",
            "value_type": "bool",
            "scope": null,
            "example": "case-sensitive = true",
            "deprecated": null
        },
        "format.quote-style": {
            "doc": "Configures the preferred quote character for strings.",
            "default": "\"double\"",
            "value_type": "\"double\" | \"single\" | \"preserve\"",
            "scope": null,
            "example": "quote-style = \"single\"",
            "deprecated": null
        }
    });

    let converted = RuffLspAdapter::convert_ruff_schema(&raw_schema);

    assert!(converted.is_object());
    assert_eq!(
        converted.get("type").and_then(|v| v.as_str()),
        Some("object")
    );

    let properties = converted
        .get("properties")
        .expect("should have properties")
        .as_object()
        .expect("properties should be an object");

    assert!(properties.contains_key("line-length"));
    assert!(properties.contains_key("lint"));
    assert!(properties.contains_key("format"));

    let line_length = properties
        .get("line-length")
        .expect("should have line-length")
        .as_object()
        .expect("line-length should be an object");

    assert_eq!(
        line_length.get("type").and_then(|v| v.as_str()),
        Some("integer")
    );
    assert_eq!(
        line_length.get("default").and_then(|v| v.as_str()),
        Some("88")
    );

    let lint = properties
        .get("lint")
        .expect("should have lint")
        .as_object()
        .expect("lint should be an object");

    let lint_props = lint
        .get("properties")
        .expect("lint should have properties")
        .as_object()
        .expect("lint properties should be an object");

    assert!(lint_props.contains_key("select"));
    assert!(lint_props.contains_key("isort"));

    let select = lint_props.get("select").expect("should have select");
    assert_eq!(select.get("type").and_then(|v| v.as_str()), Some("array"));

    let isort = lint_props
        .get("isort")
        .expect("should have isort")
        .as_object()
        .expect("isort should be an object");

    let isort_props = isort
        .get("properties")
        .expect("isort should have properties")
        .as_object()
        .expect("isort properties should be an object");

    let case_sensitive = isort_props
        .get("case-sensitive")
        .expect("should have case-sensitive");

    assert_eq!(
        case_sensitive.get("type").and_then(|v| v.as_str()),
        Some("boolean")
    );
    assert!(case_sensitive.get("markdownDescription").is_some());

    let format = properties
        .get("format")
        .expect("should have format")
        .as_object()
        .expect("format should be an object");

    let format_props = format
        .get("properties")
        .expect("format should have properties")
        .as_object()
        .expect("format properties should be an object");

    let quote_style = format_props
        .get("quote-style")
        .expect("should have quote-style");

    assert_eq!(
        quote_style.get("type").and_then(|v| v.as_str()),
        Some("string")
    );

    let enum_values = quote_style
        .get("enum")
        .expect("should have enum")
        .as_array()
        .expect("enum should be an array");

    assert_eq!(enum_values.len(), 3);
    assert!(enum_values.contains(&serde_json::json!("double")));
    assert!(enum_values.contains(&serde_json::json!("single")));
    assert!(enum_values.contains(&serde_json::json!("preserve")));
}

mod pyproject_manifest_tests {
    use std::collections::HashSet;
    use std::sync::Arc;

    use language::{ManifestDelegate, ManifestProvider, ManifestQuery};
    use settings::WorktreeId;
    use util::rel_path::RelPath;

    use crate::python::PyprojectTomlManifestProvider;

    struct FakeManifestDelegate {
        existing_files: HashSet<&'static str>,
    }

    impl ManifestDelegate for FakeManifestDelegate {
        fn worktree_id(&self) -> WorktreeId {
            WorktreeId::from_usize(0)
        }

        fn exists(&self, path: &RelPath, _is_dir: Option<bool>) -> bool {
            self.existing_files.contains(path.as_unix_str())
        }
    }

    fn search(files: &[&'static str], query_path: &str) -> Option<Arc<RelPath>> {
        let delegate = Arc::new(FakeManifestDelegate {
            existing_files: files.iter().copied().collect(),
        });
        let provider = PyprojectTomlManifestProvider;
        provider.search(ManifestQuery {
            path: RelPath::unix(query_path).unwrap().into(),
            depth: 10,
            delegate,
        })
    }

    #[test]
    fn test_simple_project_no_lockfile() {
        let result = search(&["project/pyproject.toml"], "project/src/main.py");
        assert_eq!(result.as_deref(), RelPath::unix("project").ok());
    }

    #[test]
    fn test_uv_workspace_returns_root() {
        let result = search(
            &[
                "pyproject.toml",
                "uv.lock",
                "packages/subproject/pyproject.toml",
            ],
            "packages/subproject/src/main.py",
        );
        assert_eq!(result.as_deref(), RelPath::unix("").ok());
    }

    #[test]
    fn test_poetry_workspace_returns_root() {
        let result = search(
            &["pyproject.toml", "poetry.lock", "libs/mylib/pyproject.toml"],
            "libs/mylib/src/main.py",
        );
        assert_eq!(result.as_deref(), RelPath::unix("").ok());
    }

    #[test]
    fn test_pdm_workspace_returns_root() {
        let result = search(
            &[
                "pyproject.toml",
                "pdm.lock",
                "packages/mypackage/pyproject.toml",
            ],
            "packages/mypackage/src/main.py",
        );
        assert_eq!(result.as_deref(), RelPath::unix("").ok());
    }

    #[test]
    fn test_independent_subprojects_no_lockfile_at_root() {
        let result_a = search(
            &["project-a/pyproject.toml", "project-b/pyproject.toml"],
            "project-a/src/main.py",
        );
        assert_eq!(result_a.as_deref(), RelPath::unix("project-a").ok());

        let result_b = search(
            &["project-a/pyproject.toml", "project-b/pyproject.toml"],
            "project-b/src/main.py",
        );
        assert_eq!(result_b.as_deref(), RelPath::unix("project-b").ok());
    }

    #[test]
    fn test_no_pyproject_returns_none() {
        let result = search(&[], "src/main.py");
        assert_eq!(result, None);
    }

    #[test]
    fn test_subproject_with_own_lockfile_and_workspace_root() {
        // Both root and subproject have lockfiles; should return root (outermost)
        let result = search(
            &[
                "pyproject.toml",
                "uv.lock",
                "packages/sub/pyproject.toml",
                "packages/sub/uv.lock",
            ],
            "packages/sub/src/main.py",
        );
        assert_eq!(result.as_deref(), RelPath::unix("").ok());
    }

    #[test]
    fn test_depth_limits_search() {
        let delegate = Arc::new(FakeManifestDelegate {
            existing_files: ["pyproject.toml", "uv.lock", "deep/nested/pyproject.toml"]
                .into_iter()
                .collect(),
        });
        let provider = PyprojectTomlManifestProvider;
        // depth=3 from "deep/nested/src/main.py" searches:
        //   "deep/nested/src/main.py", "deep/nested/src", and "deep/nested"
        // It won't reach "deep" or root ""
        let result = provider.search(ManifestQuery {
            path: RelPath::unix("deep/nested/src/main.py").unwrap().into(),
            depth: 3,
            delegate,
        });
        assert_eq!(result.as_deref(), RelPath::unix("deep/nested").ok());
    }
}
