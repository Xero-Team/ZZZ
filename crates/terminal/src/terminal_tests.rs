//! Tests for terminal.rs.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use std::time::Duration;

use super::*;
use crate::{
    IndexedCell, TerminalBounds, TerminalBuilder, TerminalContent, content_index_for_mouse,
    rgb_for_index,
};
use alacritty_terminal::{
    index::{Column, Line, Point as AlacPoint},
    term::cell::Cell,
};
use async_channel::Receiver;
use collections::HashMap;
use gpui::{
    Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    TestAppContext, bounds, point, size,
};
use parking_lot::Mutex;
use rand::{RngExt, distr, rngs::StdRng};
use task::{Shell, ShellBuilder};

#[test]
fn test_init_command_startup_marker_commands_do_not_contain_marker() {
    let marker_id = 42;
    let marker = init_command_startup_marker(marker_id);

    for shell_kind in [
        ShellKind::Posix,
        ShellKind::Csh,
        ShellKind::Tcsh,
        ShellKind::Rc,
        ShellKind::Fish,
        ShellKind::PowerShell,
        ShellKind::Pwsh,
        ShellKind::Nushell,
        ShellKind::Cmd,
        ShellKind::Xonsh,
        ShellKind::Elvish,
    ] {
        let command = init_command_startup_marker_command(shell_kind, marker_id);
        assert!(
            !command.contains(&marker),
            "startup marker command for {shell_kind:?} should not contain the full marker, got {command:?}"
        );
    }
}

#[gpui::test]
async fn test_init_command_startup_marker_ignores_echoed_command(cx: &mut TestAppContext) {
    let terminal = cx.new(|cx| {
        TerminalBuilder::new_display_only(
            CursorShape::default(),
            AlternateScroll::On,
            None,
            0,
            cx.background_executor(),
            PathStyle::local(),
        )
        .unwrap()
        .subscribe(cx)
    });
    let marker_id = 4242;
    let marker = init_command_startup_marker(marker_id);
    let command = init_command_startup_marker_command(ShellKind::Posix, marker_id);

    terminal.update(cx, |terminal, cx| {
        terminal.init_command_startup_marker = Some(marker.clone());
        terminal.pending_init_command_after_startup = Some(b"clear\r".to_vec());
        terminal.write_output(command.as_bytes(), cx);
    });
    assert!(
        terminal
            .update(cx, |terminal, _| terminal.take_input_log())
            .is_empty(),
        "echoed marker command should not satisfy the startup handshake",
    );

    terminal.update(cx, |terminal, cx| {
        terminal.write_output(marker.as_bytes(), cx);
    });
    assert_eq!(
        terminal.update(cx, |terminal, _| terminal.take_input_log()),
        vec![b"clear\r".to_vec()],
    );
}

#[cfg(not(target_os = "windows"))]
fn init_test(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let settings_store = settings::SettingsStore::test(cx);
        cx.set_global(settings_store);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
    });
}

/// Helper to build a test terminal running a shell command.
/// Returns the terminal entity and a receiver for the completion signal.
async fn build_test_terminal(
    cx: &mut TestAppContext,
    command: &str,
    args: &[&str],
) -> (Entity<Terminal>, Receiver<Option<ExitStatus>>) {
    let (completion_tx, completion_rx) = async_channel::unbounded();
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (program, args) =
        ShellBuilder::new(&Shell::System, false).build(Some(command.to_owned()), &args);
    let builder = cx
        .update(|cx| {
            TerminalBuilder::new(
                None,
                None,
                task::Shell::WithArguments {
                    program,
                    args,
                    title_override: None,
                },
                HashMap::default(),
                CursorShape::default(),
                AlternateScroll::On,
                None,
                vec![],
                Duration::ZERO,
                false,
                0,
                Some(completion_tx),
                cx,
                vec![],
                PathStyle::local(),
            )
        })
        .await
        .unwrap();
    let terminal = cx.new(|cx| builder.subscribe(cx));
    (terminal, completion_rx)
}

fn init_ctrl_click_hyperlink_test(cx: &mut TestAppContext, output: &[u8]) -> Entity<Terminal> {
    cx.update(|cx| {
        let settings_store = settings::SettingsStore::test(cx);
        cx.set_global(settings_store);
    });

    let terminal = cx.new(|cx| {
        TerminalBuilder::new_display_only(
            CursorShape::default(),
            AlternateScroll::On,
            None,
            0,
            cx.background_executor(),
            PathStyle::local(),
        )
        .unwrap()
        .subscribe(cx)
    });

    terminal.update(cx, |terminal, cx| {
        terminal.write_output(output, cx);
    });

    cx.run_until_parked();

    terminal.update(cx, |terminal, _cx| {
        let term_lock = terminal.term.lock();
        terminal.last_content = Terminal::make_content(&term_lock, &terminal.last_content);
        drop(term_lock);

        let terminal_bounds = TerminalBounds::new(
            px(20.0),
            px(10.0),
            bounds(point(px(0.0), px(0.0)), size(px(400.0), px(400.0))),
        );
        terminal.last_content.terminal_bounds = terminal_bounds;
        terminal.events.clear();
        terminal.take_pty_write_log();
    });

    terminal
}

fn ctrl_mouse_down_at(
    terminal: &mut Terminal,
    position: Point<Pixels>,
    cx: &mut Context<Terminal>,
) {
    let mouse_down = MouseDownEvent {
        button: MouseButton::Left,
        position,
        modifiers: Modifiers::secondary_key(),
        click_count: 1,
        first_mouse: true,
    };
    terminal.mouse_down(&mouse_down, cx);
}

fn ctrl_mouse_move_to(
    terminal: &mut Terminal,
    position: Point<Pixels>,
    cx: &mut Context<Terminal>,
) {
    let terminal_bounds = terminal.last_content.terminal_bounds.bounds;
    let drag_event = MouseMoveEvent {
        position,
        pressed_button: Some(MouseButton::Left),
        modifiers: Modifiers::secondary_key(),
    };
    terminal.mouse_drag(&drag_event, terminal_bounds, cx);
}

fn ctrl_mouse_up_at(terminal: &mut Terminal, position: Point<Pixels>, cx: &mut Context<Terminal>) {
    let mouse_up = MouseUpEvent {
        button: MouseButton::Left,
        position,
        modifiers: Modifiers::secondary_key(),
        click_count: 1,
    };
    terminal.mouse_up(&mouse_up, cx);
}

fn left_mouse_down_at(
    terminal: &mut Terminal,
    position: Point<Pixels>,
    cx: &mut Context<Terminal>,
) {
    let mouse_down = MouseDownEvent {
        button: MouseButton::Left,
        position,
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: true,
    };
    terminal.mouse_down(&mouse_down, cx);
}

fn left_mouse_up_at(terminal: &mut Terminal, position: Point<Pixels>, cx: &mut Context<Terminal>) {
    let mouse_up = MouseUpEvent {
        button: MouseButton::Left,
        position,
        modifiers: Modifiers::none(),
        click_count: 1,
    };
    terminal.mouse_up(&mouse_up, cx);
}

/// With mouse tracking active (e.g. htop), Shift is the escape hatch to
/// select terminal text. Shift+drag must start a selection rather than being
/// swallowed as an "extend existing selection" no-op.
#[gpui::test]
async fn test_terminal_shift_drag_selects_while_mouse_tracking(cx: &mut TestAppContext) {
    // `?1002h` enables button-event mouse tracking, `?1006h` selects SGR encoding.
    let terminal = init_ctrl_click_hyperlink_test(cx, b"\x1b[?1002h\x1b[?1006hhello world\r\n");

    terminal.update(cx, |terminal, cx| {
        assert!(
            terminal.last_content.mode.intersects(TermMode::MOUSE_MODE),
            "mouse tracking should be active"
        );

        let shift = Modifiers {
            shift: true,
            ..Modifiers::none()
        };
        terminal.mouse_down(
            &MouseDownEvent {
                button: MouseButton::Left,
                position: point(px(50.0), px(10.0)),
                modifiers: shift,
                click_count: 1,
                first_mouse: true,
            },
            cx,
        );

        // With no selection yet, the shift press must anchor a new selection
        // so the following drag has something to extend.
        assert!(
            terminal
                .events
                .iter()
                .any(|event| matches!(event, InternalEvent::SetSelection(Some(_)))),
            "shift+click with no existing selection should anchor a selection"
        );
        terminal.events.clear();

        let region = terminal.last_content.terminal_bounds.bounds;
        terminal.mouse_drag(
            &MouseMoveEvent {
                position: point(px(90.0), px(10.0)),
                pressed_button: Some(MouseButton::Left),
                modifiers: shift,
            },
            region,
            cx,
        );

        assert!(
            terminal
                .events
                .iter()
                .any(|event| matches!(event, InternalEvent::UpdateSelection(_))),
            "shift+drag should extend the selection while mouse tracking is active"
        );
        assert!(terminal.selection_phase == SelectionPhase::Selecting);
    });
}

/// Shift+click with a selection already on screen must keep extending it,
/// not re-anchor a fresh one.
#[gpui::test]
async fn test_terminal_shift_click_extends_existing_selection(cx: &mut TestAppContext) {
    let terminal = init_ctrl_click_hyperlink_test(cx, b"hello world\r\n");

    terminal.update(cx, |terminal, cx| {
        // A visible selection, as a sync would have populated in production.
        terminal.last_content.selection = Some(SelectionRange {
            start: AlacPoint::new(Line(0), Column(0)),
            end: AlacPoint::new(Line(0), Column(5)),
            is_block: false,
        });
        terminal.events.clear();

        terminal.mouse_down(
            &MouseDownEvent {
                button: MouseButton::Left,
                position: point(px(90.0), px(10.0)),
                modifiers: Modifiers {
                    shift: true,
                    ..Modifiers::none()
                },
                click_count: 1,
                first_mouse: true,
            },
            cx,
        );

        assert!(
            terminal
                .events
                .iter()
                .any(|event| matches!(event, InternalEvent::UpdateSelection(_))),
            "shift+click with an existing selection should extend it"
        );
        assert!(
            !terminal
                .events
                .iter()
                .any(|event| matches!(event, InternalEvent::SetSelection(Some(_)))),
            "shift+click should extend, not re-anchor, an existing selection"
        );
    });
}

#[gpui::test]
async fn test_basic_terminal(cx: &mut TestAppContext) {
    cx.executor().allow_parking();

    let (terminal, completion_rx) = build_test_terminal(cx, "echo", &["hello"]).await;
    assert_eq!(
        completion_rx.recv().await.unwrap(),
        Some(ExitStatus::default())
    );
    assert_content_eventually(&terminal, "hello", cx).await;

    // Inject additional output directly into the emulator (display-only path)
    terminal.update(cx, |term, cx| {
        term.write_output(b"\nfrom_injection", cx);
    });

    let content_after = terminal.update(cx, |term, _| term.get_content());
    assert!(
        content_after.contains("from_injection"),
        "expected injected output to appear, got: {content_after}"
    );
}

// TODO should be tested on Linux too, but does not work there well
#[cfg(target_os = "macos")]
#[gpui::test(iterations = 10)]
async fn test_terminal_eof(cx: &mut TestAppContext) {
    init_test(cx);

    cx.executor().allow_parking();

    let (completion_tx, completion_rx) = async_channel::unbounded();
    let builder = cx
        .update(|cx| {
            TerminalBuilder::new(
                None,
                None,
                task::Shell::System,
                HashMap::default(),
                CursorShape::default(),
                AlternateScroll::On,
                None,
                vec![],
                Duration::ZERO,
                false,
                0,
                Some(completion_tx),
                cx,
                Vec::new(),
                PathStyle::local(),
            )
        })
        .await
        .unwrap();
    // Build an empty command, which will result in a tty shell spawned.
    let terminal = cx.new(|cx| builder.subscribe(cx));

    let (event_tx, event_rx) = async_channel::unbounded::<Event>();
    cx.update(|cx| {
        cx.subscribe(&terminal, move |_, e, _| {
            event_tx.send_blocking(e.clone()).unwrap();
        })
    })
    .detach();
    cx.background_spawn(async move {
        assert_eq!(
            completion_rx.recv().await.unwrap(),
            Some(ExitStatus::default()),
            "EOF should result in the tty shell exiting successfully",
        );
    })
    .detach();

    let first_event = event_rx.recv().await.expect("No wakeup event received");

    terminal.update(cx, |terminal, _| {
        let success = terminal.try_keystroke(&Keystroke::parse("ctrl-c").unwrap(), false);
        assert!(success, "Should have registered ctrl-c sequence");
    });
    terminal.update(cx, |terminal, _| {
        let success = terminal.try_keystroke(&Keystroke::parse("ctrl-d").unwrap(), false);
        assert!(success, "Should have registered ctrl-d sequence");
    });

    let mut all_events = vec![first_event];
    while let Ok(new_event) = event_rx.recv().await {
        all_events.push(new_event.clone());
        if new_event == Event::CloseTerminal {
            break;
        }
    }
    assert!(
        all_events.contains(&Event::CloseTerminal),
        "EOF command sequence should have triggered a TTY terminal exit, but got events: {all_events:?}",
    );
}

#[cfg(not(target_os = "windows"))]
#[gpui::test(iterations = 10)]
async fn test_terminal_closes_after_nonzero_exit(cx: &mut TestAppContext) {
    init_test(cx);

    cx.executor().allow_parking();

    let builder = cx
        .update(|cx| {
            TerminalBuilder::new(
                None,
                None,
                task::Shell::System,
                HashMap::default(),
                CursorShape::default(),
                AlternateScroll::On,
                None,
                vec![],
                Duration::ZERO,
                false,
                0,
                None,
                cx,
                Vec::new(),
                PathStyle::local(),
            )
        })
        .await
        .unwrap();
    let terminal = cx.new(|cx| builder.subscribe(cx));

    let (event_tx, event_rx) = async_channel::unbounded::<Event>();
    cx.update(|cx| {
        cx.subscribe(&terminal, move |_, e, _| {
            event_tx.send_blocking(e.clone()).unwrap();
        })
    })
    .detach();

    let first_event = event_rx.recv().await.expect("No wakeup event received");

    terminal.update(cx, |terminal, _| {
        terminal.input(b"false\r".to_vec());
    });
    cx.executor().timer(Duration::from_millis(500)).await;
    terminal.update(cx, |terminal, _| {
        terminal.input(b"exit\r".to_vec());
    });

    let mut all_events = vec![first_event];
    while let Ok(new_event) = event_rx.recv().await {
        all_events.push(new_event.clone());
        if new_event == Event::CloseTerminal {
            break;
        }
    }
    assert!(
        all_events.contains(&Event::CloseTerminal),
        "Shell exiting after `false && exit` should close terminal, but got events: {all_events:?}",
    );
}

#[gpui::test(iterations = 10)]
async fn test_terminal_no_exit_on_spawn_failure(cx: &mut TestAppContext) {
    cx.executor().allow_parking();

    let (completion_tx, completion_rx) = async_channel::unbounded();
    let (program, args) = ShellBuilder::new(&Shell::System, false)
        .build(Some("asdasdasdasd".to_owned()), &["@@@@@".to_owned()]);
    let builder = cx
        .update(|cx| {
            TerminalBuilder::new(
                None,
                None,
                task::Shell::WithArguments {
                    program,
                    args,
                    title_override: None,
                },
                HashMap::default(),
                CursorShape::default(),
                AlternateScroll::On,
                None,
                Vec::new(),
                Duration::ZERO,
                false,
                0,
                Some(completion_tx),
                cx,
                Vec::new(),
                PathStyle::local(),
            )
        })
        .await
        .unwrap();
    let terminal = cx.new(|cx| builder.subscribe(cx));

    let all_events: Arc<Mutex<Vec<Event>>> = Arc::new(Mutex::new(Vec::new()));
    cx.update({
        let all_events = all_events.clone();
        |cx| {
            cx.subscribe(&terminal, move |_, e, _| {
                all_events.lock().push(e.clone());
            })
        }
    })
    .detach();
    let completion_check_task = cx.background_spawn(async move {
        // The channel may be closed if the terminal is dropped before sending
        // the completion signal, which can happen with certain task scheduling orders.
        let exit_status = completion_rx.recv().await.ok().flatten();
        if let Some(exit_status) = exit_status {
            assert!(
                !exit_status.success(),
                "Wrong shell command should result in a failure"
            );
            #[cfg(target_os = "windows")]
            assert_eq!(exit_status.code(), Some(1));
            #[cfg(not(target_os = "windows"))]
            assert_eq!(exit_status.code(), Some(127)); // code 127 means "command not found" on Unix
        }
    });

    completion_check_task.await;
    cx.executor().timer(Duration::from_millis(500)).await;

    assert!(
        !all_events
            .lock()
            .iter()
            .any(|event| event == &Event::CloseTerminal),
        "Wrong shell command should update the title but not should not close the terminal to show the error message, but got events: {all_events:?}",
    );
}

#[test]
fn test_rgb_for_index() {
    // Test every possible value in the color cube.
    for i in 16..=231 {
        let (r, g, b) = rgb_for_index(i);
        assert_eq!(i, 16 + 36 * r + 6 * g + b);
    }
}

#[gpui::test]
fn test_mouse_to_cell_test(mut rng: StdRng) {
    const ITERATIONS: usize = 10;
    const PRECISION: usize = 1000;

    for _ in 0..ITERATIONS {
        let viewport_cells = rng.random_range(15..20);
        let cell_size = rng.random_range(5 * PRECISION..20 * PRECISION) as f32 / PRECISION as f32;

        let size = crate::TerminalBounds {
            cell_width: Pixels::from(cell_size),
            line_height: Pixels::from(cell_size),
            bounds: bounds(
                Point::default(),
                size(
                    Pixels::from(cell_size * (viewport_cells as f32)),
                    Pixels::from(cell_size * (viewport_cells as f32)),
                ),
            ),
        };

        let cells = get_cells(size, &mut rng);
        let content = convert_cells_to_content(size, &cells);

        for row in 0..(viewport_cells - 1) {
            let row = row as usize;
            for col in 0..(viewport_cells - 1) {
                let col = col as usize;

                let row_offset = rng.random_range(0..PRECISION) as f32 / PRECISION as f32;
                let col_offset = rng.random_range(0..PRECISION) as f32 / PRECISION as f32;

                let mouse_pos = point(
                    Pixels::from(col as f32 * cell_size + col_offset),
                    Pixels::from(row as f32 * cell_size + row_offset),
                );

                let content_index = content_index_for_mouse(mouse_pos, &content.terminal_bounds);
                let mouse_cell = content.cells[content_index].c;
                let real_cell = cells[row][col];

                assert_eq!(mouse_cell, real_cell);
            }
        }
    }
}

#[gpui::test]
fn test_mouse_to_cell_clamp(mut rng: StdRng) {
    let size = crate::TerminalBounds {
        cell_width: Pixels::from(10.),
        line_height: Pixels::from(10.),
        bounds: bounds(
            Point::default(),
            size(Pixels::from(100.), Pixels::from(100.)),
        ),
    };

    let cells = get_cells(size, &mut rng);
    let content = convert_cells_to_content(size, &cells);

    assert_eq!(
        content.cells[content_index_for_mouse(
            point(Pixels::from(-10.), Pixels::from(-10.)),
            &content.terminal_bounds,
        )]
        .c,
        cells[0][0]
    );
    assert_eq!(
        content.cells[content_index_for_mouse(
            point(Pixels::from(1000.), Pixels::from(1000.)),
            &content.terminal_bounds,
        )]
        .c,
        cells[9][9]
    );
}

#[gpui::test]
async fn test_set_size_coalesces_pixel_only_changes(cx: &mut TestAppContext) {
    let builder = cx.update(|cx| {
        TerminalBuilder::new_display_only(
            CursorShape::Block,
            AlternateScroll::On,
            None,
            0,
            cx.background_executor(),
            PathStyle::local(),
        )
        .unwrap()
    });
    let mut terminal = builder.terminal;

    let base_bounds = TerminalBounds {
        cell_width: Pixels::from(10.),
        line_height: Pixels::from(10.),
        bounds: bounds(
            Point::default(),
            size(Pixels::from(100.), Pixels::from(100.)),
        ),
    };

    terminal.set_size(base_bounds);
    terminal.events.clear();
    assert_eq!(terminal.last_content.terminal_bounds, base_bounds);

    // Pixel-only change: height grows by 1px but still the same number of rows/cols.
    let mut pixel_changed = base_bounds;
    pixel_changed.bounds.size.height = Pixels::from(101.);
    terminal.set_size(pixel_changed);
    assert!(terminal.events.is_empty());
    assert_eq!(terminal.last_content.terminal_bounds, pixel_changed);

    // Grid change: height increases enough to add a row.
    let mut grid_changed = base_bounds;
    grid_changed.bounds.size.height = Pixels::from(110.);
    terminal.set_size(grid_changed);
    assert!(matches!(
        terminal.events.back(),
        Some(InternalEvent::Resize(_))
    ));
}

#[gpui::test]
async fn test_write_init_command_after_startup_clears_without_shell_command(
    cx: &mut TestAppContext,
) {
    let terminal = cx.new(|cx| {
        TerminalBuilder::new_display_only(
            CursorShape::default(),
            AlternateScroll::On,
            None,
            0,
            cx.background_executor(),
            PathStyle::local(),
        )
        .unwrap()
        .subscribe(cx)
    });

    terminal.update(cx, |terminal, cx| {
        terminal.write_output(b"startup output\nprompt", cx);
        terminal.pending_init_command_after_startup = Some(b"clear\r".to_vec());
    });

    let wrote = terminal.update(cx, |terminal, cx| {
        terminal.write_init_command_after_startup(cx)
    });
    assert!(wrote);
    let content = terminal.update(cx, |terminal, _| terminal.get_content());
    assert!(
        !content.contains("startup output"),
        "startup output should be cleared internally before writing the init command"
    );
    let input_log = terminal.update(cx, |terminal, _| terminal.take_input_log());
    assert_eq!(input_log, vec![b"clear\r".to_vec()]);
}

#[gpui::test]
async fn test_write_init_command_after_startup_skips_after_keyboard_input(cx: &mut TestAppContext) {
    let terminal = cx.new(|cx| {
        TerminalBuilder::new_display_only(
            CursorShape::default(),
            AlternateScroll::On,
            None,
            0,
            cx.background_executor(),
            PathStyle::local(),
        )
        .unwrap()
        .subscribe(cx)
    });

    let wrote = terminal.update(cx, |terminal, cx| {
        terminal.write_output(b"startup output\nprompt", cx);
        terminal.pending_init_command_after_startup = Some(b"clear\r".to_vec());
        terminal.input(b"user input".to_vec());
        terminal.write_init_command_after_startup(cx)
    });
    assert!(!wrote);
    let content = terminal.update(cx, |terminal, _| terminal.get_content());
    assert!(
        content.contains("startup output"),
        "startup output should be left alone when the init command is skipped"
    );
    let input_log = terminal.update(cx, |terminal, _| terminal.take_input_log());
    assert_eq!(input_log, vec![b"user input".to_vec()]);
}

#[gpui::test]
async fn test_write_init_command_after_startup_skips_after_child_exit(cx: &mut TestAppContext) {
    let terminal = cx.new(|cx| {
        TerminalBuilder::new_display_only(
            CursorShape::default(),
            AlternateScroll::On,
            None,
            0,
            cx.background_executor(),
            PathStyle::local(),
        )
        .unwrap()
        .subscribe(cx)
    });
    #[cfg(unix)]
    let raw_status = Some(1 << 8);
    #[cfg(windows)]
    let raw_status = Some(1);

    terminal.update(cx, |terminal, cx| {
        terminal.write_output(b"shell failed to start\nprompt", cx);
        terminal.pending_init_command_after_startup = Some(b"clear\r".to_vec());
        terminal.register_task_finished(raw_status, cx);
    });

    let content = terminal.update(cx, |terminal, _| terminal.get_content());
    assert!(
        content.contains("shell failed to start"),
        "startup failure output should be preserved when the init command is skipped"
    );
    let input_log = terminal.update(cx, |terminal, _| terminal.take_input_log());
    assert!(
        input_log.is_empty(),
        "init command should not be written after the child has exited, got {input_log:?}"
    );
}

fn get_cells(size: TerminalBounds, rng: &mut StdRng) -> Vec<Vec<char>> {
    let mut cells = Vec::new();

    for _ in 0..size.num_lines() {
        let mut row_vec = Vec::new();
        for _ in 0..size.num_columns() {
            let cell_char = rng.sample(distr::Alphanumeric) as char;
            row_vec.push(cell_char)
        }
        cells.push(row_vec)
    }

    cells
}

fn convert_cells_to_content(
    terminal_bounds: TerminalBounds,
    cells: &[Vec<char>],
) -> TerminalContent {
    let mut ic = Vec::new();

    for (index, row) in cells.iter().enumerate() {
        for (cell_index, cell_char) in row.iter().enumerate() {
            ic.push(IndexedCell {
                point: AlacPoint::new(Line(index as i32), Column(cell_index)),
                cell: Cell {
                    c: *cell_char,
                    ..Default::default()
                },
            });
        }
    }

    TerminalContent {
        cells: ic,
        terminal_bounds,
        ..Default::default()
    }
}

#[gpui::test]
async fn test_write_output_converts_lf_to_crlf(cx: &mut TestAppContext) {
    let terminal = cx.new(|cx| {
        TerminalBuilder::new_display_only(
            CursorShape::default(),
            AlternateScroll::On,
            None,
            0,
            cx.background_executor(),
            PathStyle::local(),
        )
        .unwrap()
        .subscribe(cx)
    });

    // Test simple LF conversion
    terminal.update(cx, |terminal, cx| {
        terminal.write_output(b"line1\nline2\n", cx);
    });

    // Get the content by directly accessing the term
    let content = terminal.update(cx, |terminal, _cx| {
        let term = terminal.term.lock_unfair();
        Terminal::make_content(&term, &terminal.last_content)
    });

    // If LF is properly converted to CRLF, each line should start at column 0
    // The diagonal staircase bug would cause increasing column positions

    // Get the cells and check that lines start at column 0
    let cells = &content.cells;
    let mut line1_col0 = false;
    let mut line2_col0 = false;

    for cell in cells {
        if cell.c == 'l' && cell.point.column.0 == 0 {
            if cell.point.line.0 == 0 && !line1_col0 {
                line1_col0 = true;
            } else if cell.point.line.0 == 1 && !line2_col0 {
                line2_col0 = true;
            }
        }
    }

    assert!(line1_col0, "First line should start at column 0");
    assert!(line2_col0, "Second line should start at column 0");
}

#[gpui::test]
async fn test_write_output_preserves_existing_crlf(cx: &mut TestAppContext) {
    let terminal = cx.new(|cx| {
        TerminalBuilder::new_display_only(
            CursorShape::default(),
            AlternateScroll::On,
            None,
            0,
            cx.background_executor(),
            PathStyle::local(),
        )
        .unwrap()
        .subscribe(cx)
    });

    // Test that existing CRLF doesn't get doubled
    terminal.update(cx, |terminal, cx| {
        terminal.write_output(b"line1\r\nline2\r\n", cx);
    });

    // Get the content by directly accessing the term
    let content = terminal.update(cx, |terminal, _cx| {
        let term = terminal.term.lock_unfair();
        Terminal::make_content(&term, &terminal.last_content)
    });

    let cells = &content.cells;

    // Check that both lines start at column 0
    let mut found_lines_at_column_0 = 0;
    for cell in cells {
        if cell.c == 'l' && cell.point.column.0 == 0 {
            found_lines_at_column_0 += 1;
        }
    }

    assert!(
        found_lines_at_column_0 >= 2,
        "Both lines should start at column 0"
    );
}

#[gpui::test]
async fn test_write_output_preserves_bare_cr(cx: &mut TestAppContext) {
    let terminal = cx.new(|cx| {
        TerminalBuilder::new_display_only(
            CursorShape::default(),
            AlternateScroll::On,
            None,
            0,
            cx.background_executor(),
            PathStyle::local(),
        )
        .unwrap()
        .subscribe(cx)
    });

    // Test that bare CR (without LF) is preserved
    terminal.update(cx, |terminal, cx| {
        terminal.write_output(b"hello\rworld", cx);
    });

    // Get the content by directly accessing the term
    let content = terminal.update(cx, |terminal, _cx| {
        let term = terminal.term.lock_unfair();
        Terminal::make_content(&term, &terminal.last_content)
    });

    let cells = &content.cells;

    // Check that we have "world" at the beginning of the line
    let mut text = String::new();
    for cell in cells.iter().take(5) {
        if cell.point.line.0 == 0 {
            text.push(cell.c);
        }
    }

    assert!(
        text.starts_with("world"),
        "Bare CR should allow overwriting: got '{}'",
        text
    );
}

#[gpui::test]
async fn test_hyperlink_ctrl_click_same_position(cx: &mut TestAppContext) {
    let terminal = init_ctrl_click_hyperlink_test(cx, b"Visit https://zed.dev/ for more\r\n");

    terminal.update(cx, |terminal, cx| {
        let click_position = point(px(80.0), px(10.0));
        ctrl_mouse_down_at(terminal, click_position, cx);
        ctrl_mouse_up_at(terminal, click_position, cx);

        assert!(
            terminal
                .events
                .iter()
                .any(|event| matches!(event, InternalEvent::ProcessHyperlink(_, true))),
            "Should have ProcessHyperlink event when ctrl+clicking on same hyperlink position"
        );
    });
}

#[gpui::test]
async fn test_hyperlink_ctrl_click_same_position_in_mouse_mode(cx: &mut TestAppContext) {
    let terminal = init_ctrl_click_hyperlink_test(cx, b"Visit https://zed.dev/ for more\r\n");

    terminal.update(cx, |terminal, cx| {
        terminal.last_content.mode = TermMode::MOUSE_MODE;

        let click_position = point(px(80.0), px(10.0));
        ctrl_mouse_down_at(terminal, click_position, cx);
        ctrl_mouse_up_at(terminal, click_position, cx);

        assert!(
            terminal
                .events
                .iter()
                .any(|event| matches!(event, InternalEvent::ProcessHyperlink(_, true))),
            "ctrl-clicking a hyperlink in mouse mode should open it"
        );
        assert!(
            terminal.take_pty_write_log().is_empty(),
            "a consumed link click must not be reported to the PTY"
        );
    });
}

#[gpui::test]
async fn test_ctrl_hover_in_mouse_mode(cx: &mut TestAppContext) {
    let terminal = init_ctrl_click_hyperlink_test(cx, b"Visit https://zed.dev/ for more\r\n");

    terminal.update(cx, |terminal, cx| {
        terminal.last_content.mode = TermMode::MOUSE_MODE;
        terminal.last_hyperlink_search_position = None;
        terminal.events.clear();

        // Hovering with the secondary modifier under mouse reporting now
        // runs the link lookup that a plain hover already did.
        terminal.mouse_move(
            &MouseMoveEvent {
                position: point(px(80.0), px(10.0)),
                pressed_button: None,
                modifiers: Modifiers::secondary_key(),
            },
            cx,
        );
        assert!(
            terminal
                .events
                .iter()
                .any(|event| matches!(event, InternalEvent::FindHyperlink(..))),
            "ctrl-hover in mouse mode should look up the link"
        );
    });

    // With the setting off, the same hover must neither look the link up nor
    // keep a stale highlight around.
    cx.update_global(|store: &mut settings::SettingsStore, cx| {
        store.update_user_settings(cx, |settings| {
            settings
                .terminal
                .get_or_insert_default()
                .open_links_in_mouse_mode = Some(false);
        });
    });

    terminal.update(cx, |terminal, cx| {
        terminal.last_hyperlink_search_position = None;
        terminal.events.clear();
        terminal.last_content.last_hovered_word = Some(HoveredWord {
            word: "https://zed.dev/".into(),
            word_match: AlacPoint::new(Line(0), Column(1))..=AlacPoint::new(Line(0), Column(5)),
            id: 0,
        });

        terminal.mouse_move(
            &MouseMoveEvent {
                position: point(px(80.0), px(10.0)),
                pressed_button: None,
                modifiers: Modifiers::secondary_key(),
            },
            cx,
        );
        assert!(
            !terminal
                .events
                .iter()
                .any(|event| matches!(event, InternalEvent::FindHyperlink(..))),
            "ctrl-hover in mouse mode must not look up links when the setting is off"
        );
        assert!(
            terminal.last_content.last_hovered_word.is_none(),
            "the stale highlight should clear when links cannot be opened"
        );
    });
}

#[gpui::test]
async fn test_hyperlink_ctrl_click_mismatch_in_mouse_mode_consumes_gesture(
    cx: &mut TestAppContext,
) {
    let terminal = init_ctrl_click_hyperlink_test(
        cx,
        b"Visit https://zed.dev/ for more\r\nThis is another line\r\n",
    );

    terminal.update(cx, |terminal, cx| {
            terminal.last_content.mode = TermMode::MOUSE_MODE;
            terminal.take_pty_write_log();

            let down_position = point(px(80.0), px(10.0));
            let up_position = point(px(10.0), px(30.0));

            ctrl_mouse_down_at(terminal, down_position, cx);
            terminal.mouse_move(
                &MouseMoveEvent {
                    position: up_position,
                    pressed_button: Some(MouseButton::Left),
                    modifiers: Modifiers::secondary_key(),
                },
                cx,
            );
            ctrl_mouse_up_at(terminal, up_position, cx);

            assert!(
                !terminal
                    .events
                    .iter()
                    .any(|event| matches!(event, InternalEvent::ProcessHyperlink(_, _))),
                "pressing and releasing on different hyperlinks must not open either link"
            );
            let pty_writes = terminal.take_pty_write_log();
            assert!(
                pty_writes.is_empty(),
                "a captured press must consume the whole gesture, but reports leaked to the PTY: {pty_writes:?}"
            );
        });
}

#[gpui::test]
async fn test_plain_click_on_hyperlink_in_mouse_mode_is_reported(cx: &mut TestAppContext) {
    let terminal = init_ctrl_click_hyperlink_test(cx, b"Visit https://zed.dev/ for more\r\n");

    terminal.update(cx, |terminal, cx| {
        terminal.last_content.mode = TermMode::MOUSE_MODE;
        terminal.take_pty_write_log();

        let click_position = point(px(80.0), px(10.0));
        left_mouse_down_at(terminal, click_position, cx);
        left_mouse_up_at(terminal, click_position, cx);

        assert!(
            !terminal
                .events
                .iter()
                .any(|event| matches!(event, InternalEvent::ProcessHyperlink(_, _))),
            "a plain click must not open a link"
        );
        let pty_writes = terminal.take_pty_write_log();
        assert_eq!(
            pty_writes.len(),
            2,
            "expected press and release reports, got {pty_writes:?}"
        );
    });
}

#[gpui::test]
async fn test_ctrl_click_on_non_hyperlink_in_mouse_mode_is_reported(cx: &mut TestAppContext) {
    let terminal = init_ctrl_click_hyperlink_test(cx, b"Visit https://zed.dev/ for more\r\n");

    terminal.update(cx, |terminal, cx| {
        terminal.last_content.mode = TermMode::MOUSE_MODE;
        terminal.take_pty_write_log();

        let click_position = point(px(370.0), px(10.0));
        ctrl_mouse_down_at(terminal, click_position, cx);
        ctrl_mouse_up_at(terminal, click_position, cx);

        assert!(
            !terminal
                .events
                .iter()
                .any(|event| matches!(event, InternalEvent::ProcessHyperlink(_, _))),
            "a secondary click off a link must not open anything"
        );
        let pty_writes = terminal.take_pty_write_log();
        assert_eq!(
            pty_writes.len(),
            2,
            "expected press and release reports, got {pty_writes:?}"
        );
    });
}

#[gpui::test]
async fn test_ctrl_click_in_mouse_mode_forwards_when_setting_disabled(cx: &mut TestAppContext) {
    let terminal = init_ctrl_click_hyperlink_test(cx, b"Visit https://zed.dev/ for more\r\n");

    cx.update_global(|store: &mut settings::SettingsStore, cx| {
        store.update_user_settings(cx, |settings| {
            settings
                .terminal
                .get_or_insert_default()
                .open_links_in_mouse_mode = Some(false);
        });
    });

    terminal.update(cx, |terminal, cx| {
        terminal.last_content.mode = TermMode::MOUSE_MODE;

        let click_position = point(px(80.0), px(10.0));
        ctrl_mouse_down_at(terminal, click_position, cx);
        ctrl_mouse_up_at(terminal, click_position, cx);

        assert!(
            !terminal
                .events
                .iter()
                .any(|event| matches!(event, InternalEvent::ProcessHyperlink(_, _))),
            "with the setting disabled, ctrl-click must not open links in mouse mode"
        );
        let pty_writes = terminal.take_pty_write_log();
        assert_eq!(
            pty_writes.len(),
            2,
            "expected press and release reports, got {pty_writes:?}"
        );
    });
}

#[gpui::test]
async fn test_hyperlink_ctrl_click_drag_outside_bounds(cx: &mut TestAppContext) {
    let terminal = init_ctrl_click_hyperlink_test(
        cx,
        b"Visit https://zed.dev/ for more\r\nThis is another line\r\n",
    );

    terminal.update(cx, |terminal, cx| {
        let down_position = point(px(80.0), px(10.0));
        let up_position = point(px(10.0), px(50.0));

        ctrl_mouse_down_at(terminal, down_position, cx);
        ctrl_mouse_move_to(terminal, up_position, cx);
        ctrl_mouse_up_at(terminal, up_position, cx);

        assert!(
            !terminal
                .events
                .iter()
                .any(|event| matches!(event, InternalEvent::ProcessHyperlink(_, _))),
            "Should NOT have ProcessHyperlink event when dragging outside the hyperlink"
        );
    });
}

#[gpui::test]
async fn test_hyperlink_ctrl_click_drag_within_bounds(cx: &mut TestAppContext) {
    let terminal = init_ctrl_click_hyperlink_test(cx, b"Visit https://zed.dev/ for more\r\n");

    terminal.update(cx, |terminal, cx| {
        let down_position = point(px(70.0), px(10.0));
        let up_position = point(px(130.0), px(10.0));

        ctrl_mouse_down_at(terminal, down_position, cx);
        ctrl_mouse_move_to(terminal, up_position, cx);
        ctrl_mouse_up_at(terminal, up_position, cx);

        assert!(
            terminal
                .events
                .iter()
                .any(|event| matches!(event, InternalEvent::ProcessHyperlink(_, true))),
            "Should have ProcessHyperlink event when dragging within hyperlink bounds"
        );
    });
}

/// Polls the terminal content until `expected` appears, or panics after ~1s.
/// The PTY IO thread writes into the terminal grid independently of the
/// GPUI executor, so we need a real-time polling loop to synchronize.
async fn assert_content_eventually(
    terminal: &Entity<Terminal>,
    expected: &str,
    cx: &mut TestAppContext,
) {
    let mut content = String::new();
    for _ in 0..100 {
        content = terminal.update(cx, |term, _| term.get_content());
        if content.contains(expected) {
            return;
        }
        cx.background_executor
            .timer(Duration::from_millis(10))
            .await;
    }
    panic!("Expected terminal content to contain {expected:?}, got: {content}");
}

/// Test that kill_active_task properly terminates both the foreground process
/// and the shell, allowing wait_for_completed_task to complete and output to be captured.
#[cfg(unix)]
#[gpui::test]
async fn test_kill_active_task_completes_and_captures_output(cx: &mut TestAppContext) {
    cx.executor().allow_parking();

    // Run a command that prints output then sleeps for a long time
    // The echo ensures we have output to capture before killing
    let (terminal, completion_rx) =
        build_test_terminal(cx, "echo", &["test_output_before_kill; sleep 60"]).await;

    assert_content_eventually(&terminal, "test_output_before_kill", cx).await;

    // Kill the active task
    terminal.update(cx, |term, _cx| {
        term.kill_active_task();
    });

    // wait_for_completed_task should complete within a reasonable time (not hang)
    let completion_result = completion_rx.recv().await;
    assert!(
        completion_result.is_ok(),
        "wait_for_completed_task should complete after kill_active_task, but it timed out"
    );

    // The exit status should indicate the process was killed (not a clean exit)
    let exit_status = completion_result.unwrap();
    assert!(
        exit_status.is_some(),
        "Should have received an exit status after killing"
    );

    // Verify that output captured before killing is still available
    let content = terminal.update(cx, |term, _| term.get_content());
    assert!(
        content.contains("test_output_before_kill"),
        "Output from before kill should be captured, got: {content}"
    );
}

/// Test that kill_active_task on a task that's not running is a no-op
#[gpui::test]
async fn test_kill_active_task_on_completed_task_is_noop(cx: &mut TestAppContext) {
    cx.executor().allow_parking();

    // Run a command that exits immediately
    let (terminal, completion_rx) = build_test_terminal(cx, "echo", &["done"]).await;

    // Wait for the command to complete naturally
    let exit_status = completion_rx
        .recv()
        .await
        .expect("Should receive exit status");
    assert_eq!(exit_status, Some(ExitStatus::default()));

    assert_content_eventually(&terminal, "done", cx).await;

    // Now try to kill - should be a no-op since task already completed
    terminal.update(cx, |term, _cx| {
        term.kill_active_task();
    });

    // Content should still be there
    let content = terminal.update(cx, |term, _| term.get_content());
    assert!(
        content.contains("done"),
        "Output should still be present after no-op kill, got: {content}"
    );
}

mod perf {
    use super::super::*;
    use gpui::{
        Entity, Point, ScrollDelta, ScrollWheelEvent, TestAppContext, VisualContext,
        VisualTestContext, point,
    };
    use util::default;
    use util_macros::perf;

    async fn init_scroll_perf_test(
        cx: &mut TestAppContext,
    ) -> (Entity<Terminal>, &mut VisualTestContext) {
        cx.update(|cx| {
            let settings_store = settings::SettingsStore::test(cx);
            cx.set_global(settings_store);
        });

        cx.executor().allow_parking();

        let window = cx.add_empty_window();
        let builder = window
            .update(|window, cx| {
                let settings = TerminalSettings::get_global(cx);
                let test_path_hyperlink_timeout = Duration::from_millis(100);
                TerminalBuilder::new(
                    None,
                    None,
                    task::Shell::System,
                    HashMap::default(),
                    CursorShape::default(),
                    AlternateScroll::On,
                    None,
                    settings.path_hyperlink_regexes.clone(),
                    test_path_hyperlink_timeout,
                    false,
                    window.window_handle().window_id().as_u64(),
                    None,
                    cx,
                    vec![],
                    PathStyle::local(),
                )
            })
            .await
            .unwrap();
        let terminal = window.new(|cx| builder.subscribe(cx));

        terminal.update(window, |term, cx| {
            term.write_output("long line ".repeat(1000).as_bytes(), cx);
        });

        (terminal, window)
    }

    #[perf]
    #[gpui::test]
    async fn scroll_long_line_benchmark(cx: &mut TestAppContext) {
        let (terminal, window) = init_scroll_perf_test(cx).await;
        let wobble = point(FIND_HYPERLINK_THROTTLE_PX, px(0.0));
        let mut scroll_by = |lines: i32| {
            window.update_window_entity(&terminal, |terminal, window, cx| {
                let bounds = terminal.last_content.terminal_bounds.bounds;
                let center = bounds.origin + bounds.center();
                let position = center + wobble * lines as f32;

                terminal.mouse_move(
                    &MouseMoveEvent {
                        position,
                        ..default()
                    },
                    cx,
                );

                terminal.scroll_wheel(
                    &ScrollWheelEvent {
                        position,
                        delta: ScrollDelta::Lines(Point::new(0.0, lines as f32)),
                        ..default()
                    },
                    1.0,
                );

                assert!(
                    terminal
                        .events
                        .iter()
                        .any(|event| matches!(event, InternalEvent::Scroll(_))),
                    "Should have Scroll event when scrolling within terminal bounds"
                );
                terminal.sync(window, cx);
            });
        };

        for _ in 0..20000 {
            scroll_by(1);
            scroll_by(-1);
        }
    }

    #[test]
    fn test_num_lines_float_precision() {
        let line_heights = [
            20.1f32, 16.7, 18.3, 22.9, 14.1, 15.6, 17.8, 19.4, 21.3, 23.7,
        ];
        for &line_height in &line_heights {
            for n in 1..=100 {
                let height = n as f32 * line_height;
                let bounds = TerminalBounds::new(
                    px(line_height),
                    px(8.0),
                    Bounds {
                        origin: Point::default(),
                        size: Size {
                            width: px(800.0),
                            height: px(height),
                        },
                    },
                );
                assert_eq!(
                    bounds.num_lines(),
                    n,
                    "num_lines() should be {n} for height={height}, line_height={line_height}"
                );
            }
        }
    }

    #[test]
    fn test_num_columns_float_precision() {
        let cell_widths = [8.1f32, 7.3, 9.7, 6.9, 10.1];
        for &cell_width in &cell_widths {
            for n in 1..=200 {
                let width = n as f32 * cell_width;
                let bounds = TerminalBounds::new(
                    px(20.0),
                    px(cell_width),
                    Bounds {
                        origin: Point::default(),
                        size: Size {
                            width: px(width),
                            height: px(400.0),
                        },
                    },
                );
                assert_eq!(
                    bounds.num_columns(),
                    n,
                    "num_columns() should be {n} for width={width}, cell_width={cell_width}"
                );
            }
        }
    }
}
