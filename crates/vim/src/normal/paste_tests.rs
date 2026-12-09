//! Tests for paste.rs.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use crate::{
    state::{Mode, Register},
    test::{NeovimBackedTestContext, VimTestContext},
};
use gpui::ClipboardItem;
use indoc::indoc;
use language::{LanguageName, language_settings::LanguageSettingsContent};
use settings::{SettingsStore, UseSystemClipboard};

#[gpui::test]
async fn test_paste(cx: &mut gpui::TestAppContext) {
    let mut cx = NeovimBackedTestContext::new(cx).await;

    // single line
    cx.set_shared_state(indoc! {"
            The quick brown
            fox ˇjumps over
            the lazy dog"})
        .await;
    cx.simulate_shared_keystrokes("v w y").await;
    cx.shared_clipboard().await.assert_eq("jumps o");
    cx.set_shared_state(indoc! {"
            The quick brown
            fox jumps oveˇr
            the lazy dog"})
        .await;
    cx.simulate_shared_keystrokes("p").await;
    cx.shared_state().await.assert_eq(indoc! {"
            The quick brown
            fox jumps overjumps ˇo
            the lazy dog"});

    cx.set_shared_state(indoc! {"
            The quick brown
            fox jumps oveˇr
            the lazy dog"})
        .await;
    cx.simulate_shared_keystrokes("shift-p").await;
    cx.shared_state().await.assert_eq(indoc! {"
            The quick brown
            fox jumps ovejumps ˇor
            the lazy dog"});

    // line mode
    cx.set_shared_state(indoc! {"
            The quick brown
            fox juˇmps over
            the lazy dog"})
        .await;
    cx.simulate_shared_keystrokes("d d").await;
    cx.shared_clipboard().await.assert_eq("fox jumps over\n");
    cx.shared_state().await.assert_eq(indoc! {"
            The quick brown
            the laˇzy dog"});
    cx.simulate_shared_keystrokes("p").await;
    cx.shared_state().await.assert_eq(indoc! {"
            The quick brown
            the lazy dog
            ˇfox jumps over"});
    cx.simulate_shared_keystrokes("k shift-p").await;
    cx.shared_state().await.assert_eq(indoc! {"
            The quick brown
            ˇfox jumps over
            the lazy dog
            fox jumps over"});

    // multiline, cursor to first character of pasted text.
    cx.set_shared_state(indoc! {"
            The quick brown
            fox jumps ˇover
            the lazy dog"})
        .await;
    cx.simulate_shared_keystrokes("v j y").await;
    cx.shared_clipboard().await.assert_eq("over\nthe lazy do");

    cx.simulate_shared_keystrokes("p").await;
    cx.shared_state().await.assert_eq(indoc! {"
            The quick brown
            fox jumps oˇover
            the lazy dover
            the lazy dog"});
    cx.simulate_shared_keystrokes("u shift-p").await;
    cx.shared_state().await.assert_eq(indoc! {"
            The quick brown
            fox jumps ˇover
            the lazy doover
            the lazy dog"});
}

#[gpui::test]
async fn test_yank_system_clipboard_never(cx: &mut gpui::TestAppContext) {
    let mut cx = VimTestContext::new(cx, true).await;

    cx.update_global(|store: &mut SettingsStore, cx| {
        store.update_user_settings(cx, |s| {
            s.vim.get_or_insert_default().use_system_clipboard = Some(UseSystemClipboard::Never)
        });
    });

    cx.set_state(
        indoc! {"
                The quick brown
                fox jˇumps over
                the lazy dog"},
        Mode::Normal,
    );
    cx.simulate_keystrokes("v i w y");
    cx.assert_state(
        indoc! {"
                The quick brown
                fox ˇjumps over
                the lazy dog"},
        Mode::Normal,
    );
    cx.simulate_keystrokes("p");
    cx.assert_state(
        indoc! {"
                The quick brown
                fox jjumpˇsumps over
                the lazy dog"},
        Mode::Normal,
    );
    assert_eq!(cx.read_from_clipboard(), None);
}

#[gpui::test]
async fn test_yank_system_clipboard_on_yank(cx: &mut gpui::TestAppContext) {
    let mut cx = VimTestContext::new(cx, true).await;

    cx.update_global(|store: &mut SettingsStore, cx| {
        store.update_user_settings(cx, |s| {
            s.vim.get_or_insert_default().use_system_clipboard = Some(UseSystemClipboard::OnYank)
        });
    });

    // copy in visual mode
    cx.set_state(
        indoc! {"
                The quick brown
                fox jˇumps over
                the lazy dog"},
        Mode::Normal,
    );
    cx.simulate_keystrokes("v i w y");
    cx.assert_state(
        indoc! {"
                The quick brown
                fox ˇjumps over
                the lazy dog"},
        Mode::Normal,
    );
    cx.simulate_keystrokes("p");
    cx.assert_state(
        indoc! {"
                The quick brown
                fox jjumpˇsumps over
                the lazy dog"},
        Mode::Normal,
    );
    assert_eq!(
        cx.read_from_clipboard().map(|item| item.text().unwrap()),
        Some("jumps".into())
    );
    cx.simulate_keystrokes("d d p");
    cx.assert_state(
        indoc! {"
                The quick brown
                the lazy dog
                ˇfox jjumpsumps over"},
        Mode::Normal,
    );
    assert_eq!(
        cx.read_from_clipboard().map(|item| item.text().unwrap()),
        Some("jumps".into())
    );
    cx.write_to_clipboard(ClipboardItem::new_string("test-copy".to_string()));
    cx.simulate_keystrokes("shift-p");
    cx.assert_state(
        indoc! {"
                The quick brown
                the lazy dog
                test-copˇyfox jjumpsumps over"},
        Mode::Normal,
    );
}

#[gpui::test]
async fn test_paste_visual(cx: &mut gpui::TestAppContext) {
    let mut cx = NeovimBackedTestContext::new(cx).await;

    // copy in visual mode
    cx.set_shared_state(indoc! {"
                The quick brown
                fox jˇumps over
                the lazy dog"})
        .await;
    cx.simulate_shared_keystrokes("v i w y").await;
    cx.shared_state().await.assert_eq(indoc! {"
                The quick brown
                fox ˇjumps over
                the lazy dog"});
    // paste in visual mode
    cx.simulate_shared_keystrokes("w v i w p").await;
    cx.shared_state().await.assert_eq(indoc! {"
                The quick brown
                fox jumps jumpˇs
                the lazy dog"});
    cx.shared_clipboard().await.assert_eq("over");
    // paste in visual line mode
    cx.simulate_shared_keystrokes("up shift-v shift-p").await;
    cx.shared_state().await.assert_eq(indoc! {"
            ˇover
            fox jumps jumps
            the lazy dog"});
    cx.shared_clipboard().await.assert_eq("over");
    // paste in visual block mode
    cx.simulate_shared_keystrokes("ctrl-v down down p").await;
    cx.shared_state().await.assert_eq(indoc! {"
            oveˇrver
            overox jumps jumps
            overhe lazy dog"});

    // copy in visual line mode
    cx.set_shared_state(indoc! {"
                The quick brown
                fox juˇmps over
                the lazy dog"})
        .await;
    cx.simulate_shared_keystrokes("shift-v d").await;
    cx.shared_state().await.assert_eq(indoc! {"
                The quick brown
                the laˇzy dog"});
    // paste in visual mode
    cx.simulate_shared_keystrokes("v i w p").await;
    cx.shared_state().await.assert_eq(indoc! {"
                The quick brown
                the•
                ˇfox jumps over
                 dog"});
    cx.shared_clipboard().await.assert_eq("lazy");
    cx.set_shared_state(indoc! {"
            The quick brown
            fox juˇmps over
            the lazy dog"})
        .await;
    cx.simulate_shared_keystrokes("shift-v d").await;
    cx.shared_state().await.assert_eq(indoc! {"
            The quick brown
            the laˇzy dog"});
    cx.shared_clipboard().await.assert_eq("fox jumps over\n");
    // paste in visual line mode
    cx.simulate_shared_keystrokes("k shift-v p").await;
    cx.shared_state().await.assert_eq(indoc! {"
            ˇfox jumps over
            the lazy dog"});
    cx.shared_clipboard().await.assert_eq("The quick brown\n");

    // Copy line and paste in visual mode, with cursor on newline character.
    cx.set_shared_state(indoc! {"
            ˇThe quick brown
            fox jumps over
            the lazy dog"})
        .await;
    cx.simulate_shared_keystrokes("y y shift-v j $ p").await;
    cx.shared_state().await.assert_eq(indoc! {"
            ˇThe quick brown
            the lazy dog"});
}

#[gpui::test]
async fn test_paste_visual_block(cx: &mut gpui::TestAppContext) {
    let mut cx = NeovimBackedTestContext::new(cx).await;
    // copy in visual block mode
    cx.set_shared_state(indoc! {"
            The ˇquick brown
            fox jumps over
            the lazy dog"})
        .await;
    cx.simulate_shared_keystrokes("ctrl-v 2 j y").await;
    cx.shared_clipboard().await.assert_eq("q\nj\nl");
    cx.simulate_shared_keystrokes("p").await;
    cx.shared_state().await.assert_eq(indoc! {"
            The qˇquick brown
            fox jjumps over
            the llazy dog"});
    cx.simulate_shared_keystrokes("v i w shift-p").await;
    cx.shared_state().await.assert_eq(indoc! {"
            The ˇq brown
            fox jjjumps over
            the lllazy dog"});
    cx.simulate_shared_keystrokes("v i w shift-p").await;

    cx.set_shared_state(indoc! {"
            The ˇquick brown
            fox jumps over
            the lazy dog"})
        .await;
    cx.simulate_shared_keystrokes("ctrl-v j y").await;
    cx.shared_clipboard().await.assert_eq("q\nj");
    cx.simulate_shared_keystrokes("l ctrl-v 2 j shift-p").await;
    cx.shared_state().await.assert_eq(indoc! {"
            The qˇqick brown
            fox jjmps over
            the lzy dog"});

    cx.simulate_shared_keystrokes("shift-v p").await;
    cx.shared_state().await.assert_eq(indoc! {"
            ˇq
            j
            fox jjmps over
            the lzy dog"});
}

#[gpui::test]
async fn test_paste_indent(cx: &mut gpui::TestAppContext) {
    let mut cx = VimTestContext::new_typescript(cx).await;

    cx.set_state(
        indoc! {"
            class A {ˇ
            }
        "},
        Mode::Normal,
    );
    cx.simulate_keystrokes("o a ( ) { escape");
    cx.assert_state(
        indoc! {"
            class A {
                a()ˇ{}
            }
            "},
        Mode::Normal,
    );
    // cursor goes to the first non-blank character in the line;
    cx.simulate_keystrokes("y y p");
    cx.assert_state(
        indoc! {"
            class A {
                a(){}
                ˇa(){}
            }
            "},
        Mode::Normal,
    );
    // indentation is preserved when pasting
    cx.simulate_keystrokes("u shift-v up y shift-p");
    cx.assert_state(
        indoc! {"
                ˇclass A {
                    a(){}
                class A {
                    a(){}
                }
            "},
        Mode::Normal,
    );
}

#[gpui::test]
async fn test_paste_auto_indent(cx: &mut gpui::TestAppContext) {
    let mut cx = VimTestContext::new(cx, true).await;

    cx.set_state(
        indoc! {"
            mod some_module {
                ˇfn main() {
                }
            }
            "},
        Mode::Normal,
    );
    // default auto indentation
    cx.simulate_keystrokes("y y p");
    cx.assert_state(
        indoc! {"
                mod some_module {
                    fn main() {
                        ˇfn main() {
                    }
                }
                "},
        Mode::Normal,
    );
    // back to previous state
    cx.simulate_keystrokes("u u");
    cx.assert_state(
        indoc! {"
                mod some_module {
                    ˇfn main() {
                    }
                }
                "},
        Mode::Normal,
    );
    cx.update_global(|store: &mut SettingsStore, cx| {
        store.update_user_settings(cx, |settings| {
            settings.project.all_languages.languages.0.insert(
                LanguageName::new_static("Rust").0.to_string(),
                LanguageSettingsContent {
                    auto_indent_on_paste: Some(false),
                    ..Default::default()
                },
            );
        });
    });
    // auto indentation turned off
    cx.simulate_keystrokes("y y p");
    cx.assert_state(
        indoc! {"
                mod some_module {
                    fn main() {
                    ˇfn main() {
                    }
                }
                "},
        Mode::Normal,
    );
}

#[gpui::test]
async fn test_paste_auto_indent_blank_first_line(cx: &mut gpui::TestAppContext) {
    let mut cx = VimTestContext::new(cx, true).await;

    cx.set_state(
        indoc! {"
                fn main() {
                ˇ
                    a();
                }
                "},
        Mode::Normal,
    );
    // See https://github.com/zed-industries/zed/issues/55881
    cx.simulate_keystrokes("shift-v j y p");
    cx.assert_state(
        indoc! {"
                fn main() {

                ˇ
                    a();
                    a();
                }
                "},
        Mode::Normal,
    );
}

#[gpui::test]
async fn test_paste_count(cx: &mut gpui::TestAppContext) {
    let mut cx = NeovimBackedTestContext::new(cx).await;

    cx.set_shared_state(indoc! {"
            onˇe
            two
            three
        "})
        .await;
    cx.simulate_shared_keystrokes("y y 3 p").await;
    cx.shared_state().await.assert_eq(indoc! {"
            one
            ˇone
            one
            one
            two
            three
        "});

    cx.set_shared_state(indoc! {"
            one
            ˇtwo
            three
        "})
        .await;
    cx.simulate_shared_keystrokes("y $ $ 3 p").await;
    cx.shared_state().await.assert_eq(indoc! {"
            one
            twotwotwotwˇo
            three
        "});
}

#[gpui::test]
async fn test_paste_system_clipboard_never(cx: &mut gpui::TestAppContext) {
    let mut cx = VimTestContext::new(cx, true).await;

    cx.update_global(|store: &mut SettingsStore, cx| {
        store.update_user_settings(cx, |s| {
            s.vim.get_or_insert_default().use_system_clipboard = Some(UseSystemClipboard::Never)
        });
    });

    cx.set_state(
        indoc! {"
                ˇThe quick brown
                fox jumps over
                the lazy dog"},
        Mode::Normal,
    );

    cx.write_to_clipboard(ClipboardItem::new_string("something else".to_string()));

    cx.simulate_keystrokes("d d");
    cx.assert_state(
        indoc! {"
                ˇfox jumps over
                the lazy dog"},
        Mode::Normal,
    );

    cx.simulate_keystrokes("shift-v p");
    cx.assert_state(
        indoc! {"
                ˇThe quick brown
                the lazy dog"},
        Mode::Normal,
    );

    cx.simulate_keystrokes("shift-v");
    cx.dispatch_action(editor::actions::Paste);
    cx.assert_state(
        indoc! {"
                ˇsomething else
                the lazy dog"},
        Mode::Normal,
    );
}

#[gpui::test]
async fn test_editor_paste_visual_preserves_system_clipboard(cx: &mut gpui::TestAppContext) {
    let mut cx = VimTestContext::new(cx, true).await;

    cx.set_state(
        indoc! {"
                The quick brown
                fox ˇjumps over
                the lazy dog"},
        Mode::Normal,
    );

    // Put known content on the system clipboard
    cx.write_to_clipboard(ClipboardItem::new_string("from clipboard".to_string()));

    // Select "jumps" in visual mode, then editor::Paste (Cmd-V / Ctrl-V)
    cx.simulate_keystrokes("v i w");
    cx.dispatch_action(editor::actions::Paste);

    // The selected text should be replaced with clipboard content
    cx.assert_state(
        indoc! {"
                The quick brown
                fox from clipboarˇd over
                the lazy dog"},
        Mode::Normal,
    );

    // System clipboard must still hold the original value, not "jumps"
    assert_eq!(
        cx.read_from_clipboard().map(|item| item.text().unwrap()),
        Some("from clipboard".into()),
    );
}

#[gpui::test]
async fn test_numbered_registers(cx: &mut gpui::TestAppContext) {
    let mut cx = NeovimBackedTestContext::new(cx).await;

    cx.update_global(|store: &mut SettingsStore, cx| {
        store.update_user_settings(cx, |s| {
            s.vim.get_or_insert_default().use_system_clipboard = Some(UseSystemClipboard::Never)
        });
    });

    cx.set_shared_state(indoc! {"
                The quick brown
                fox jˇumps over
                the lazy dog"})
        .await;
    cx.simulate_shared_keystrokes("y y \" 0 p").await;
    cx.shared_register('0').await.assert_eq("fox jumps over\n");
    cx.shared_register('"').await.assert_eq("fox jumps over\n");

    cx.shared_state().await.assert_eq(indoc! {"
                The quick brown
                fox jumps over
                ˇfox jumps over
                the lazy dog"});
    cx.simulate_shared_keystrokes("k k d d").await;
    cx.shared_register('0').await.assert_eq("fox jumps over\n");
    cx.shared_register('1').await.assert_eq("The quick brown\n");
    cx.shared_register('"').await.assert_eq("The quick brown\n");

    cx.simulate_shared_keystrokes("d d shift-g d d").await;
    cx.shared_register('0').await.assert_eq("fox jumps over\n");
    cx.shared_register('3').await.assert_eq("The quick brown\n");
    cx.shared_register('2').await.assert_eq("fox jumps over\n");
    cx.shared_register('1').await.assert_eq("the lazy dog\n");

    cx.shared_state().await.assert_eq(indoc! {"
    ˇfox jumps over"});

    cx.simulate_shared_keystrokes("d d \" 3 p p \" 1 p").await;
    cx.set_shared_state(indoc! {"
                The quick brown
                fox jumps over
                ˇthe lazy dog"})
        .await;
}

#[gpui::test]
async fn test_named_registers(cx: &mut gpui::TestAppContext) {
    let mut cx = NeovimBackedTestContext::new(cx).await;

    cx.update_global(|store: &mut SettingsStore, cx| {
        store.update_user_settings(cx, |s| {
            s.vim.get_or_insert_default().use_system_clipboard = Some(UseSystemClipboard::Never)
        });
    });

    cx.set_shared_state(indoc! {"
                The quick brown
                fox jˇumps over
                the lazy dog"})
        .await;
    cx.simulate_shared_keystrokes("\" a d a w").await;
    cx.shared_register('a').await.assert_eq("jumps ");
    cx.simulate_shared_keystrokes("\" shift-a d i w").await;
    cx.shared_register('a').await.assert_eq("jumps over");
    cx.shared_register('"').await.assert_eq("jumps over");
    cx.simulate_shared_keystrokes("\" a p").await;
    cx.shared_state().await.assert_eq(indoc! {"
                The quick brown
                fox jumps oveˇr
                the lazy dog"});
    cx.simulate_shared_keystrokes("\" a d a w").await;
    cx.shared_register('a').await.assert_eq(" over");
}

#[gpui::test]
async fn test_special_registers(cx: &mut gpui::TestAppContext) {
    let mut cx = NeovimBackedTestContext::new(cx).await;

    cx.update_global(|store: &mut SettingsStore, cx| {
        store.update_user_settings(cx, |s| {
            s.vim.get_or_insert_default().use_system_clipboard = Some(UseSystemClipboard::Never)
        });
    });

    cx.set_shared_state(indoc! {"
                The quick brown
                fox jˇumps over
                the lazy dog"})
        .await;
    cx.simulate_shared_keystrokes("d i w").await;
    cx.shared_register('-').await.assert_eq("jumps");
    cx.simulate_shared_keystrokes("\" _ d d").await;
    cx.shared_register('_').await.assert_eq("");

    cx.simulate_shared_keystrokes("shift-v \" _ y w").await;
    cx.shared_register('"').await.assert_eq("jumps");

    cx.shared_state().await.assert_eq(indoc! {"
                The quick brown
                the ˇlazy dog"});
    cx.simulate_shared_keystrokes("\" \" d ^").await;
    cx.shared_register('0').await.assert_eq("the ");
    cx.shared_register('"').await.assert_eq("the ");

    cx.simulate_shared_keystrokes("^ \" + d $").await;
    cx.shared_clipboard().await.assert_eq("lazy dog");
    cx.shared_register('"').await.assert_eq("lazy dog");

    cx.simulate_shared_keystrokes("/ d o g enter").await;
    cx.shared_register('/').await.assert_eq("dog");
    cx.simulate_shared_keystrokes("\" / shift-p").await;
    cx.shared_state().await.assert_eq(indoc! {"
                The quick brown
                doˇg"});

    // not testing nvim as it doesn't have a filename
    cx.simulate_keystrokes("\" % p");
    #[cfg(not(target_os = "windows"))]
    cx.assert_state(
        indoc! {"
                    The quick brown
                    dogdir/file.rˇs"},
        Mode::Normal,
    );
    #[cfg(target_os = "windows")]
    cx.assert_state(
        indoc! {"
                    The quick brown
                    dogdir\\file.rˇs"},
        Mode::Normal,
    );
}

#[gpui::test]
async fn test_multicursor_paste(cx: &mut gpui::TestAppContext) {
    let mut cx = VimTestContext::new(cx, true).await;

    cx.update_global(|store: &mut SettingsStore, cx| {
        store.update_user_settings(cx, |s| {
            s.vim.get_or_insert_default().use_system_clipboard = Some(UseSystemClipboard::Never)
        });
    });

    cx.set_state(
        indoc! {"
               ˇfish one
               fish two
               fish red
               fish blue
                "},
        Mode::Normal,
    );
    cx.simulate_keystrokes("4 g l w escape d i w 0 shift-p");
    cx.assert_state(
        indoc! {"
               onˇefish•
               twˇofish•
               reˇdfish•
               bluˇefish•
                "},
        Mode::Normal,
    );
}

#[gpui::test]
async fn test_replace_with_register(cx: &mut gpui::TestAppContext) {
    let mut cx = VimTestContext::new(cx, true).await;

    cx.set_state(
        indoc! {"
                   ˇfish one
                   two three
                   "},
        Mode::Normal,
    );
    cx.simulate_keystrokes("y i w");
    cx.simulate_keystrokes("w");
    cx.simulate_keystrokes("g shift-r i w");
    cx.assert_state(
        indoc! {"
                fish fisˇh
                two three
                "},
        Mode::Normal,
    );
    cx.simulate_keystrokes("j b g shift-r e");
    cx.assert_state(
        indoc! {"
            fish fish
            two fisˇh
            "},
        Mode::Normal,
    );
    let clipboard: Register = cx.read_from_clipboard().unwrap().into();
    assert_eq!(clipboard.text, "fish");

    cx.set_state(
        indoc! {"
                   ˇfish one
                   two three
                   "},
        Mode::Normal,
    );
    cx.simulate_keystrokes("y i w");
    cx.simulate_keystrokes("w");
    cx.simulate_keystrokes("v i w g shift-r");
    cx.assert_state(
        indoc! {"
                fish fisˇh
                two three
                "},
        Mode::Normal,
    );
    cx.simulate_keystrokes("g shift-r r");
    cx.assert_state(
        indoc! {"
                fisˇh
                two three
                "},
        Mode::Normal,
    );
    cx.simulate_keystrokes("j w g shift-r $");
    cx.assert_state(
        indoc! {"
                fish
                two fisˇh
            "},
        Mode::Normal,
    );
    let clipboard: Register = cx.read_from_clipboard().unwrap().into();
    assert_eq!(clipboard.text, "fish");
}

#[gpui::test]
async fn test_replace_with_register_dot_repeat(cx: &mut gpui::TestAppContext) {
    let mut cx = VimTestContext::new(cx, true).await;

    cx.set_state(
        indoc! {"
                   ˇfish one
                   two three
                   "},
        Mode::Normal,
    );
    cx.simulate_keystrokes("y i w");
    cx.simulate_keystrokes("w");
    cx.simulate_keystrokes("g shift-r i w");
    cx.assert_state(
        indoc! {"
                fish fisˇh
                two three
                "},
        Mode::Normal,
    );
    cx.simulate_keystrokes("j .");
    cx.assert_state(
        indoc! {"
                fish fish
                two fisˇh
                "},
        Mode::Normal,
    );
}

#[gpui::test]
async fn test_paste_entire_line_from_editor_copy(cx: &mut gpui::TestAppContext) {
    let mut cx = VimTestContext::new(cx, true).await;

    cx.set_state(
        indoc! {"
                ˇline one
                line two
                line three"},
        Mode::Normal,
    );

    // Simulate what the editor's do_copy produces for two entire-line selections:
    // entire-line selections are NOT separated by an extra newline in the clipboard text.
    let clipboard_text = "line one\nline two\n".to_string();
    let clipboard_selections = vec![
        editor::ClipboardSelection {
            len: "line one\n".len(),
            is_entire_line: true,
            first_line_indent: 0,
            file_path: None,
            line_range: None,
        },
        editor::ClipboardSelection {
            len: "line two\n".len(),
            is_entire_line: true,
            first_line_indent: 0,
            file_path: None,
            line_range: None,
        },
    ];
    cx.write_to_clipboard(ClipboardItem::new_string_with_json_metadata(
        clipboard_text,
        clipboard_selections,
    ));

    cx.simulate_keystrokes("p");
    cx.assert_state(
        indoc! {"
                line one
                ˇline one
                line two
                line two
                line three"},
        Mode::Normal,
    );
}

#[gpui::test]
async fn test_paste_multiple_clipboard_selections_at_end_of_file(cx: &mut gpui::TestAppContext) {
    let mut cx = VimTestContext::new(cx, true).await;
    cx.set_state("012345678901234567890ˇ", Mode::Normal);

    let clipboard_selections = [6, 3]
        .into_iter()
        .map(|len| editor::ClipboardSelection {
            len,
            is_entire_line: false,
            first_line_indent: 0,
            file_path: None,
            line_range: None,
        })
        .collect::<Vec<_>>();
    cx.write_to_clipboard(ClipboardItem::new_string_with_json_metadata(
        "abcdef\nxyz".to_string(),
        clipboard_selections,
    ));

    cx.simulate_keystrokes("p");
    assert_eq!(cx.buffer_text(), "012345678901234567890abcdefxyz");
}

#[gpui::test]
async fn test_paste_marks(cx: &mut gpui::TestAppContext) {
    let mut cx = VimTestContext::new(cx, true).await;

    // Yank a word, paste it elsewhere, then verify `[ and `] point to pasted text.
    cx.set_state(
        indoc! {"
                ˇhello world
                foo bar"},
        Mode::Normal,
    );
    cx.simulate_keystrokes("y i w");
    cx.simulate_keystrokes("j w");
    cx.simulate_keystrokes("p");
    cx.assert_state(
        indoc! {"
                hello world
                foo bhellˇoar"},
        Mode::Normal,
    );
    // `[ should go to start of pasted text
    cx.simulate_keystrokes("` [");
    cx.assert_state(
        indoc! {"
                hello world
                foo bˇhelloar"},
        Mode::Normal,
    );
    // `] should go to end of pasted text
    cx.simulate_keystrokes("` ]");
    cx.assert_state(
        indoc! {"
                hello world
                foo bhellˇoar"},
        Mode::Normal,
    );

    // Line-mode paste: yank a line, paste below, verify marks.
    cx.set_state(
        indoc! {"
                ˇfirst line
                second line
                third line"},
        Mode::Normal,
    );
    cx.simulate_keystrokes("y y j p");
    cx.assert_state(
        indoc! {"
                first line
                second line
                ˇfirst line
                third line"},
        Mode::Normal,
    );
    cx.simulate_keystrokes("` [");
    cx.assert_state(
        indoc! {"
                first line
                second line
                ˇfirst line
                third line"},
        Mode::Normal,
    );
    cx.simulate_keystrokes("` ]");
    cx.assert_state(
        indoc! {"
                first line
                second line
                first linˇe
                third line"},
        Mode::Normal,
    );
}

#[gpui::test]
async fn test_paste_marks_unicode(cx: &mut gpui::TestAppContext) {
    let mut cx = VimTestContext::new(cx, true).await;
    cx.set_state("ˇxy", Mode::Normal);
    cx.write_to_clipboard(ClipboardItem::new_string("é".to_string()));

    cx.simulate_keystrokes("p");
    cx.simulate_keystrokes("` ]");

    cx.assert_state("xˇéy", Mode::Normal);
}

#[gpui::test]
async fn test_paste_marks_normalize_line_endings(cx: &mut gpui::TestAppContext) {
    let mut cx = VimTestContext::new(cx, true).await;
    cx.set_state("ˇxy", Mode::Normal);
    cx.write_to_clipboard(ClipboardItem::new_string("a\r\nb".to_string()));

    cx.simulate_keystrokes("p");
    cx.simulate_keystrokes("` ]");

    cx.assert_state("xa\nˇby", Mode::Normal);
}

#[gpui::test]
async fn test_paste_marks_read_only(cx: &mut gpui::TestAppContext) {
    let mut cx = VimTestContext::new(cx, true).await;
    cx.set_state("ˇx", Mode::Normal);
    cx.write_to_clipboard(ClipboardItem::new_string("long text".to_string()));
    cx.update_editor(|editor, _window, _cx| editor.set_read_only(true));

    cx.simulate_keystrokes("p");

    cx.assert_state("ˇx", Mode::Normal);
}

#[gpui::test]
async fn test_paste_marks_linewise_before(cx: &mut gpui::TestAppContext) {
    let mut cx = VimTestContext::new(cx, true).await;
    cx.set_state(
        indoc! {"
                ˇfirst line
                second line
                third line"},
        Mode::Normal,
    );

    cx.simulate_keystrokes("y y j shift-p");
    cx.simulate_keystrokes("` [ v ` ]");

    cx.assert_state(
        indoc! {"
                first line
                «first lineˇ»
                second line
                third line"},
        Mode::Visual,
    );
}
