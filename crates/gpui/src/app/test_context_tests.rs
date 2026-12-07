use crate::{PathPromptOptions, TestAppContext};
use std::path::PathBuf;

#[gpui::test]
async fn test_open_with_system_and_register_url_scheme(cx: &mut TestAppContext) {
    let path = PathBuf::from("/tmp/zed-test-platform");
    cx.update(|cx| cx.open_with_system(&path));
    assert_eq!(cx.opened_path(), Some(path));

    cx.update(|cx| cx.register_url_scheme("zed-test-platform"))
        .await
        .expect("register_url_scheme should be a no-op in tests");
}

#[gpui::test]
async fn test_simulate_path_prompt_response(cx: &mut TestAppContext) {
    assert!(!cx.did_prompt_for_paths());

    let receiver = cx.update(|cx| {
        cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: None,
        })
    });
    assert!(cx.did_prompt_for_paths());

    let selected = vec![PathBuf::from("/a"), PathBuf::from("/b")];
    cx.simulate_path_prompt_response({
        let selected = selected.clone();
        move |options| {
            assert!(options.multiple);
            Some(selected)
        }
    });
    assert!(!cx.did_prompt_for_paths());

    let response = receiver.await.unwrap().unwrap();
    assert_eq!(response, Some(selected));
}

#[gpui::test]
async fn test_simulate_path_prompt_cancellation(cx: &mut TestAppContext) {
    let receiver = cx.update(|cx| {
        cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        })
    });

    cx.simulate_path_prompt_response(|_options| None);

    let response = receiver.await.unwrap().unwrap();
    assert_eq!(response, None);
}
