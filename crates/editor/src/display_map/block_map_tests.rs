//! Tests for block_map.rs.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use super::*;
use crate::{
    display_map::{
        Companion, fold_map::FoldMap, fold_map::FoldPlaceholder, inlay_map::InlayMap,
        tab_map::TabMap, wrap_map::WrapMap,
    },
    test::test_font,
};
use buffer_diff::BufferDiff;
use gpui::{App, AppContext as _, Element, div, font, px};
use itertools::Itertools;
use language::{Buffer, Capability, Point};
use multi_buffer::{MultiBuffer, PathKey};
use rand::prelude::*;
use settings::SettingsStore;
use std::env;
use util::RandomCharIter;

#[gpui::test]
fn test_offset_for_row() {
    assert_eq!(offset_for_row("", RowDelta(0)), (RowDelta(0), 0));
    assert_eq!(offset_for_row("", RowDelta(1)), (RowDelta(0), 0));
    assert_eq!(offset_for_row("abcd", RowDelta(0)), (RowDelta(0), 0));
    assert_eq!(offset_for_row("abcd", RowDelta(1)), (RowDelta(0), 4));
    assert_eq!(offset_for_row("\n", RowDelta(0)), (RowDelta(0), 0));
    assert_eq!(offset_for_row("\n", RowDelta(1)), (RowDelta(1), 1));
    assert_eq!(
        offset_for_row("abc\ndef\nghi", RowDelta(0)),
        (RowDelta(0), 0)
    );
    assert_eq!(
        offset_for_row("abc\ndef\nghi", RowDelta(1)),
        (RowDelta(1), 4)
    );
    assert_eq!(
        offset_for_row("abc\ndef\nghi", RowDelta(2)),
        (RowDelta(2), 8)
    );
    assert_eq!(
        offset_for_row("abc\ndef\nghi", RowDelta(3)),
        (RowDelta(2), 11)
    );
}

#[gpui::test]
fn test_basic_blocks(cx: &mut gpui::TestAppContext) {
    cx.update(init_test);

    let text = "aaa\nbbb\nccc\nddd";

    let buffer = cx.update(|cx| MultiBuffer::build_simple(text, cx));
    let buffer_snapshot = cx.update(|cx| buffer.read(cx).snapshot(cx));
    let subscription = buffer.update(cx, |buffer, _| buffer.subscribe());
    let (mut inlay_map, inlay_snapshot) = InlayMap::new(buffer_snapshot.clone());
    let (mut fold_map, fold_snapshot) = FoldMap::new(inlay_snapshot);
    let (mut tab_map, tab_snapshot) = TabMap::new(fold_snapshot, 1.try_into().unwrap());
    let (wrap_map, wraps_snapshot) =
        cx.update(|cx| WrapMap::new(tab_snapshot, font("Helvetica"), px(14.0), None, cx));
    let mut block_map = BlockMap::new(wraps_snapshot.clone(), 1, 1);

    let mut writer = block_map.write(wraps_snapshot.clone(), Default::default(), None);
    let block_ids = writer.insert(vec![
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Above(buffer_snapshot.anchor_after(Point::new(1, 0))),
            height: Some(1),
            render: Arc::new(|_| div().into_any()),
            priority: 0,
        },
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Above(buffer_snapshot.anchor_after(Point::new(1, 2))),
            height: Some(2),
            render: Arc::new(|_| div().into_any()),
            priority: 0,
        },
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Below(buffer_snapshot.anchor_after(Point::new(3, 3))),
            height: Some(3),
            render: Arc::new(|_| div().into_any()),
            priority: 0,
        },
    ]);

    let snapshot = block_map.read(wraps_snapshot, Default::default(), None);
    assert_eq!(snapshot.text(), "aaa\n\n\n\nbbb\nccc\nddd\n\n\n");

    let blocks = snapshot
        .blocks_in_range(BlockRow(0)..BlockRow(8))
        .map(|(start_row, block)| {
            let block = block.as_custom().unwrap();
            (start_row.0..start_row.0 + block.height.unwrap(), block.id)
        })
        .collect::<Vec<_>>();

    // When multiple blocks are on the same line, the newer blocks appear first.
    assert_eq!(
        blocks,
        &[
            (1..2, block_ids[0]),
            (2..4, block_ids[1]),
            (7..10, block_ids[2]),
        ]
    );

    assert_eq!(
        snapshot.to_block_point(WrapPoint::new(WrapRow(0), 3)),
        BlockPoint::new(BlockRow(0), 3)
    );
    assert_eq!(
        snapshot.to_block_point(WrapPoint::new(WrapRow(1), 0)),
        BlockPoint::new(BlockRow(4), 0)
    );
    assert_eq!(
        snapshot.to_block_point(WrapPoint::new(WrapRow(3), 3)),
        BlockPoint::new(BlockRow(6), 3)
    );

    assert_eq!(
        snapshot.to_wrap_point(BlockPoint::new(BlockRow(0), 3), Bias::Left),
        WrapPoint::new(WrapRow(0), 3)
    );
    assert_eq!(
        snapshot.to_wrap_point(BlockPoint::new(BlockRow(1), 0), Bias::Left),
        WrapPoint::new(WrapRow(1), 0)
    );
    assert_eq!(
        snapshot.to_wrap_point(BlockPoint::new(BlockRow(3), 0), Bias::Left),
        WrapPoint::new(WrapRow(1), 0)
    );
    assert_eq!(
        snapshot.to_wrap_point(BlockPoint::new(BlockRow(7), 0), Bias::Left),
        WrapPoint::new(WrapRow(3), 3)
    );

    assert_eq!(
        snapshot.clip_point(BlockPoint::new(BlockRow(1), 0), Bias::Left),
        BlockPoint::new(BlockRow(0), 3)
    );
    assert_eq!(
        snapshot.clip_point(BlockPoint::new(BlockRow(1), 0), Bias::Right),
        BlockPoint::new(BlockRow(4), 0)
    );
    assert_eq!(
        snapshot.clip_point(BlockPoint::new(BlockRow(1), 1), Bias::Left),
        BlockPoint::new(BlockRow(0), 3)
    );
    assert_eq!(
        snapshot.clip_point(BlockPoint::new(BlockRow(1), 1), Bias::Right),
        BlockPoint::new(BlockRow(4), 0)
    );
    assert_eq!(
        snapshot.clip_point(BlockPoint::new(BlockRow(4), 0), Bias::Left),
        BlockPoint::new(BlockRow(4), 0)
    );
    assert_eq!(
        snapshot.clip_point(BlockPoint::new(BlockRow(4), 0), Bias::Right),
        BlockPoint::new(BlockRow(4), 0)
    );
    assert_eq!(
        snapshot.clip_point(BlockPoint::new(BlockRow(6), 3), Bias::Left),
        BlockPoint::new(BlockRow(6), 3)
    );
    assert_eq!(
        snapshot.clip_point(BlockPoint::new(BlockRow(6), 3), Bias::Right),
        BlockPoint::new(BlockRow(6), 3)
    );
    assert_eq!(
        snapshot.clip_point(BlockPoint::new(BlockRow(7), 0), Bias::Left),
        BlockPoint::new(BlockRow(6), 3)
    );
    assert_eq!(
        snapshot.clip_point(BlockPoint::new(BlockRow(7), 0), Bias::Right),
        BlockPoint::new(BlockRow(6), 3)
    );

    assert_eq!(
        snapshot
            .row_infos(BlockRow(0))
            .map(|row_info| row_info.buffer_row)
            .collect::<Vec<_>>(),
        &[
            Some(0),
            None,
            None,
            None,
            Some(1),
            Some(2),
            Some(3),
            None,
            None,
            None
        ]
    );

    // Insert a line break, separating two block decorations into separate lines.
    let buffer_snapshot = buffer.update(cx, |buffer, cx| {
        buffer.edit([(Point::new(1, 1)..Point::new(1, 1), "!!!\n")], None, cx);
        buffer.snapshot(cx)
    });

    let (inlay_snapshot, inlay_edits) =
        inlay_map.sync(buffer_snapshot, subscription.consume().into_inner());
    let (fold_snapshot, fold_edits) = fold_map.read(inlay_snapshot, inlay_edits);
    let (tab_snapshot, tab_edits) = tab_map.sync(fold_snapshot, fold_edits, 4.try_into().unwrap());
    let (wraps_snapshot, wrap_edits) = wrap_map.update(cx, |wrap_map, cx| {
        wrap_map.sync(tab_snapshot, tab_edits, cx)
    });
    let snapshot = block_map.read(wraps_snapshot, wrap_edits, None);
    assert_eq!(snapshot.text(), "aaa\n\nb!!!\n\n\nbb\nccc\nddd\n\n\n");
}

#[gpui::test]
fn test_blocks_hidden_in_folds(cx: &mut gpui::TestAppContext) {
    cx.update(init_test);

    let text = "line0\nline1\nline2\nline3\nline4";

    let buffer = cx.update(|cx| MultiBuffer::build_simple(text, cx));
    let buffer_snapshot = cx.update(|cx| buffer.read(cx).snapshot(cx));
    let tab_size = 1.try_into().unwrap();
    let (mut inlay_map, inlay_snapshot) = InlayMap::new(buffer_snapshot.clone());
    let (mut fold_map, fold_snapshot) = FoldMap::new(inlay_snapshot);
    let (mut tab_map, tab_snapshot) = TabMap::new(fold_snapshot, tab_size);
    let (wrap_map, wraps_snapshot) =
        cx.update(|cx| WrapMap::new(tab_snapshot, font("Helvetica"), px(14.0), None, cx));
    let mut block_map = BlockMap::new(wraps_snapshot.clone(), 1, 1);

    let above = |row| BlockProperties {
        style: BlockStyle::Fixed,
        placement: BlockPlacement::Above(buffer_snapshot.anchor_after(Point::new(row, 0))),
        height: Some(1),
        render: Arc::new(|_| div().into_any()),
        priority: 0,
    };
    let below = |row| BlockProperties {
        placement: BlockPlacement::Below(buffer_snapshot.anchor_after(Point::new(row, 0))),
        ..above(row)
    };

    let mut writer = block_map.write(wraps_snapshot.clone(), Default::default(), None);
    let block_ids = writer.insert(vec![above(1), above(2), below(2), above(4)]);
    let (block_a, block_b, block_c, block_d) =
        (block_ids[0], block_ids[1], block_ids[2], block_ids[3]);

    let present_blocks =
        |block_map: &mut BlockMap, wraps_snapshot: WrapSnapshot, wrap_edits: WrapPatch| {
            let snapshot = block_map.read(wraps_snapshot, wrap_edits, None);
            let max_row = snapshot.max_point().row;
            snapshot
                .blocks_in_range(BlockRow(0)..BlockRow(max_row + 1))
                .filter_map(|(_, block)| Some(block.as_custom()?.id))
                .collect::<HashSet<_>>()
        };

    assert_eq!(
        present_blocks(&mut block_map, wraps_snapshot, Default::default()),
        HashSet::from_iter([block_a, block_b, block_c, block_d]),
        "every block is present before folding",
    );

    // Fold lines 2 and 3 entirely, leaving line1 (the fold start) visible.
    let (inlay_snapshot, inlay_edits) = inlay_map.sync(buffer_snapshot.clone(), vec![]);
    let (mut fold_writer, _, _) = fold_map.write(inlay_snapshot, inlay_edits);
    let (fold_snapshot, fold_edits) = fold_writer.fold(vec![(
        Point::new(1, 5)..Point::new(3, 5),
        FoldPlaceholder::test(),
    )]);
    let (tab_snapshot, tab_edits) = tab_map.sync(fold_snapshot, fold_edits, tab_size);
    let (wraps_snapshot, wrap_edits) = wrap_map.update(cx, |wrap_map, cx| {
        wrap_map.sync(tab_snapshot, tab_edits, cx)
    });

    assert_eq!(
        present_blocks(&mut block_map, wraps_snapshot, wrap_edits),
        HashSet::from_iter([block_a, block_d]),
        "blocks B and C anchored to folded lines are dropped, A (fold-start line) and D (past the fold) stay",
    );
}

#[gpui::test]
fn test_multibuffer_headers_and_footers(cx: &mut App) {
    init_test(cx);

    let buffer1 = cx.new(|cx| Buffer::local("Buffer 1", cx));
    let buffer2 = cx.new(|cx| Buffer::local("Buffer 2", cx));
    let buffer3 = cx.new(|cx| Buffer::local("Buffer 3", cx));

    let multi_buffer = cx.new(|cx| {
        let mut multi_buffer = MultiBuffer::new(Capability::ReadWrite);
        multi_buffer.set_excerpts_for_path(
            PathKey::sorted(0),
            buffer1.clone(),
            [Point::zero()..buffer1.read(cx).max_point()],
            0,
            cx,
        );
        multi_buffer.set_excerpts_for_path(
            PathKey::sorted(1),
            buffer2.clone(),
            [Point::zero()..buffer2.read(cx).max_point()],
            0,
            cx,
        );
        multi_buffer.set_excerpts_for_path(
            PathKey::sorted(2),
            buffer3.clone(),
            [Point::zero()..buffer3.read(cx).max_point()],
            0,
            cx,
        );
        multi_buffer
    });
    let excerpt_start_anchors = multi_buffer.read_with(cx, |mb, _| {
        let snapshot = mb.snapshot(cx);
        snapshot
            .excerpts()
            .map(|e| snapshot.anchor_in_excerpt(e.context.start).unwrap())
            .collect::<Vec<_>>()
    });

    let font = test_font();
    let font_size = px(14.);
    let font_id = cx.text_system().resolve_font(&font);
    let mut wrap_width = px(0.);
    for c in "Buff".chars() {
        wrap_width += cx
            .text_system()
            .advance(font_id, font_size, c)
            .unwrap()
            .width;
    }

    let multi_buffer_snapshot = multi_buffer.read(cx).snapshot(cx);
    let (_, inlay_snapshot) = InlayMap::new(multi_buffer_snapshot);
    let (_, fold_snapshot) = FoldMap::new(inlay_snapshot);
    let (_, tab_snapshot) = TabMap::new(fold_snapshot, 4.try_into().unwrap());
    let (_, wraps_snapshot) = WrapMap::new(tab_snapshot, font, font_size, Some(wrap_width), cx);

    let block_map = BlockMap::new(wraps_snapshot.clone(), 1, 1);
    let snapshot = block_map.read(wraps_snapshot, Default::default(), None);

    // Each excerpt has a header above and footer below. Excerpts are also *separated* by a newline.
    assert_eq!(snapshot.text(), "\nBuff\ner 1\n\nBuff\ner 2\n\nBuff\ner 3");

    let blocks: Vec<_> = snapshot
        .blocks_in_range(BlockRow(0)..BlockRow(u32::MAX))
        .map(|(row, block)| (row.0..row.0 + block.height(), block.id()))
        .collect();
    assert_eq!(
        blocks,
        vec![
            (0..1, BlockId::ExcerptBoundary(excerpt_start_anchors[0])), // path, header
            (3..4, BlockId::ExcerptBoundary(excerpt_start_anchors[1])), // path, header
            (6..7, BlockId::ExcerptBoundary(excerpt_start_anchors[2])), // path, header
        ]
    );
}

#[gpui::test]
fn test_replace_with_heights(cx: &mut gpui::TestAppContext) {
    cx.update(init_test);

    let text = "aaa\nbbb\nccc\nddd";

    let buffer = cx.update(|cx| MultiBuffer::build_simple(text, cx));
    let buffer_snapshot = cx.update(|cx| buffer.read(cx).snapshot(cx));
    let _subscription = buffer.update(cx, |buffer, _| buffer.subscribe());
    let (_inlay_map, inlay_snapshot) = InlayMap::new(buffer_snapshot.clone());
    let (_fold_map, fold_snapshot) = FoldMap::new(inlay_snapshot);
    let (_tab_map, tab_snapshot) = TabMap::new(fold_snapshot, 1.try_into().unwrap());
    let (_wrap_map, wraps_snapshot) =
        cx.update(|cx| WrapMap::new(tab_snapshot, font("Helvetica"), px(14.0), None, cx));
    let mut block_map = BlockMap::new(wraps_snapshot.clone(), 1, 1);

    let mut writer = block_map.write(wraps_snapshot.clone(), Default::default(), None);
    let block_ids = writer.insert(vec![
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Above(buffer_snapshot.anchor_after(Point::new(1, 0))),
            height: Some(1),
            render: Arc::new(|_| div().into_any()),
            priority: 0,
        },
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Above(buffer_snapshot.anchor_after(Point::new(1, 2))),
            height: Some(2),
            render: Arc::new(|_| div().into_any()),
            priority: 0,
        },
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Below(buffer_snapshot.anchor_after(Point::new(3, 3))),
            height: Some(3),
            render: Arc::new(|_| div().into_any()),
            priority: 0,
        },
    ]);

    {
        let snapshot = block_map.read(wraps_snapshot.clone(), Default::default(), None);
        assert_eq!(snapshot.text(), "aaa\n\n\n\nbbb\nccc\nddd\n\n\n");

        let mut block_map_writer =
            block_map.write(wraps_snapshot.clone(), Default::default(), None);

        let mut new_heights = HashMap::default();
        new_heights.insert(block_ids[0], 2);
        block_map_writer.resize(new_heights);
        let snapshot = block_map.read(wraps_snapshot.clone(), Default::default(), None);
        assert_eq!(snapshot.text(), "aaa\n\n\n\n\nbbb\nccc\nddd\n\n\n");
    }

    {
        let mut block_map_writer =
            block_map.write(wraps_snapshot.clone(), Default::default(), None);

        let mut new_heights = HashMap::default();
        new_heights.insert(block_ids[0], 1);
        block_map_writer.resize(new_heights);

        let snapshot = block_map.read(wraps_snapshot.clone(), Default::default(), None);
        assert_eq!(snapshot.text(), "aaa\n\n\n\nbbb\nccc\nddd\n\n\n");
    }

    {
        let mut block_map_writer =
            block_map.write(wraps_snapshot.clone(), Default::default(), None);

        let mut new_heights = HashMap::default();
        new_heights.insert(block_ids[0], 0);
        block_map_writer.resize(new_heights);

        let snapshot = block_map.read(wraps_snapshot.clone(), Default::default(), None);
        assert_eq!(snapshot.text(), "aaa\n\n\nbbb\nccc\nddd\n\n\n");
    }

    {
        let mut block_map_writer =
            block_map.write(wraps_snapshot.clone(), Default::default(), None);

        let mut new_heights = HashMap::default();
        new_heights.insert(block_ids[0], 3);
        block_map_writer.resize(new_heights);

        let snapshot = block_map.read(wraps_snapshot.clone(), Default::default(), None);
        assert_eq!(snapshot.text(), "aaa\n\n\n\n\n\nbbb\nccc\nddd\n\n\n");
    }

    {
        let mut block_map_writer =
            block_map.write(wraps_snapshot.clone(), Default::default(), None);

        let mut new_heights = HashMap::default();
        new_heights.insert(block_ids[0], 3);
        block_map_writer.resize(new_heights);

        let snapshot = block_map.read(wraps_snapshot, Default::default(), None);
        // Same height as before, should remain the same
        assert_eq!(snapshot.text(), "aaa\n\n\n\n\n\nbbb\nccc\nddd\n\n\n");
    }
}

#[gpui::test]
fn test_blocks_on_wrapped_lines(cx: &mut gpui::TestAppContext) {
    cx.update(init_test);

    let text = "one two three\nfour five six\nseven eight";

    let buffer = cx.update(|cx| MultiBuffer::build_simple(text, cx));
    let buffer_snapshot = cx.update(|cx| buffer.read(cx).snapshot(cx));
    let (_, inlay_snapshot) = InlayMap::new(buffer_snapshot.clone());
    let (_, fold_snapshot) = FoldMap::new(inlay_snapshot);
    let (_, tab_snapshot) = TabMap::new(fold_snapshot, 4.try_into().unwrap());
    let (_, wraps_snapshot) =
        cx.update(|cx| WrapMap::new(tab_snapshot, font("Helvetica"), px(14.0), Some(px(90.)), cx));
    let mut block_map = BlockMap::new(wraps_snapshot.clone(), 1, 1);

    let mut writer = block_map.write(wraps_snapshot.clone(), Default::default(), None);
    writer.insert(vec![
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Above(buffer_snapshot.anchor_after(Point::new(1, 12))),
            render: Arc::new(|_| div().into_any()),
            height: Some(1),
            priority: 0,
        },
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Below(buffer_snapshot.anchor_after(Point::new(1, 1))),
            render: Arc::new(|_| div().into_any()),
            height: Some(1),
            priority: 0,
        },
    ]);

    // Blocks with an 'above' disposition go above their corresponding buffer line.
    // Blocks with a 'below' disposition go below their corresponding buffer line.
    let snapshot = block_map.read(wraps_snapshot, Default::default(), None);
    assert_eq!(
        snapshot.text(),
        "one two \nthree\n\nfour five \nsix\n\nseven \neight"
    );
}

#[gpui::test]
fn test_insert_and_remove_block_anchored_past_soft_wrap(cx: &mut gpui::TestAppContext) {
    cx.update(init_test);

    let text = "one two three\nfour\nfive";

    let buffer = cx.update(|cx| MultiBuffer::build_simple(text, cx));
    let buffer_snapshot = cx.update(|cx| buffer.read(cx).snapshot(cx));
    let (_, inlay_snapshot) = InlayMap::new(buffer_snapshot.clone());
    let (_, fold_snapshot) = FoldMap::new(inlay_snapshot);
    let (_, tab_snapshot) = TabMap::new(fold_snapshot, 4.try_into().unwrap());
    let (_, wraps_snapshot) =
        cx.update(|cx| WrapMap::new(tab_snapshot, font("Helvetica"), px(14.0), Some(px(90.)), cx));
    let mut block_map = BlockMap::new(wraps_snapshot.clone(), 1, 1);

    let mut writer = block_map.write(wraps_snapshot.clone(), Default::default(), None);
    let block_id = writer.insert(vec![BlockProperties {
        style: BlockStyle::Fixed,
        placement: BlockPlacement::Above(buffer_snapshot.anchor_after(Point::new(0, 12))),
        render: Arc::new(|_| div().into_any()),
        height: Some(2),
        priority: 0,
    }])[0];

    let snapshot = block_map.read(wraps_snapshot.clone(), Default::default(), None);
    assert_eq!(snapshot.text(), "\n\none two \nthree\nfour\nfive");

    let mut writer = block_map.write(wraps_snapshot.clone(), Default::default(), None);
    writer.remove(HashSet::from_iter([block_id]));

    let snapshot = block_map.read(wraps_snapshot, Default::default(), None);
    assert_eq!(snapshot.text(), "one two \nthree\nfour\nfive");
}

#[gpui::test]
fn test_replace_lines(cx: &mut gpui::TestAppContext) {
    cx.update(init_test);

    let text = "line1\nline2\nline3\nline4\nline5";

    let buffer = cx.update(|cx| MultiBuffer::build_simple(text, cx));
    let buffer_subscription = buffer.update(cx, |buffer, _cx| buffer.subscribe());
    let buffer_snapshot = cx.update(|cx| buffer.read(cx).snapshot(cx));
    let (mut inlay_map, inlay_snapshot) = InlayMap::new(buffer_snapshot.clone());
    let (mut fold_map, fold_snapshot) = FoldMap::new(inlay_snapshot);
    let tab_size = 1.try_into().unwrap();
    let (mut tab_map, tab_snapshot) = TabMap::new(fold_snapshot, tab_size);
    let (wrap_map, wraps_snapshot) =
        cx.update(|cx| WrapMap::new(tab_snapshot, font("Helvetica"), px(14.0), None, cx));
    let mut block_map = BlockMap::new(wraps_snapshot.clone(), 1, 1);

    let mut writer = block_map.write(wraps_snapshot.clone(), Default::default(), None);
    let replace_block_id = writer.insert(vec![BlockProperties {
        style: BlockStyle::Fixed,
        placement: BlockPlacement::Replace(
            buffer_snapshot.anchor_after(Point::new(1, 3))
                ..=buffer_snapshot.anchor_before(Point::new(3, 1)),
        ),
        height: Some(4),
        render: Arc::new(|_| div().into_any()),
        priority: 0,
    }])[0];

    let blocks_snapshot = block_map.read(wraps_snapshot, Default::default(), None);
    assert_eq!(blocks_snapshot.text(), "line1\n\n\n\n\nline5");

    let buffer_snapshot = buffer.update(cx, |buffer, cx| {
        buffer.edit([(Point::new(2, 0)..Point::new(3, 0), "")], None, cx);
        buffer.snapshot(cx)
    });
    let (inlay_snapshot, inlay_edits) =
        inlay_map.sync(buffer_snapshot, buffer_subscription.consume().into_inner());
    let (fold_snapshot, fold_edits) = fold_map.read(inlay_snapshot, inlay_edits);
    let (tab_snapshot, tab_edits) = tab_map.sync(fold_snapshot, fold_edits, tab_size);
    let (wraps_snapshot, wrap_edits) = wrap_map.update(cx, |wrap_map, cx| {
        wrap_map.sync(tab_snapshot, tab_edits, cx)
    });
    let blocks_snapshot = block_map.read(wraps_snapshot, wrap_edits, None);
    assert_eq!(blocks_snapshot.text(), "line1\n\n\n\n\nline5");

    let buffer_snapshot = buffer.update(cx, |buffer, cx| {
        buffer.edit(
            [(
                Point::new(1, 5)..Point::new(1, 5),
                "\nline 2.1\nline2.2\nline 2.3\nline 2.4",
            )],
            None,
            cx,
        );
        buffer.snapshot(cx)
    });
    let (inlay_snapshot, inlay_edits) = inlay_map.sync(
        buffer_snapshot.clone(),
        buffer_subscription.consume().into_inner(),
    );
    let (fold_snapshot, fold_edits) = fold_map.read(inlay_snapshot, inlay_edits);
    let (tab_snapshot, tab_edits) = tab_map.sync(fold_snapshot, fold_edits, tab_size);
    let (wraps_snapshot, wrap_edits) = wrap_map.update(cx, |wrap_map, cx| {
        wrap_map.sync(tab_snapshot, tab_edits, cx)
    });
    let blocks_snapshot = block_map.read(wraps_snapshot.clone(), wrap_edits, None);
    assert_eq!(blocks_snapshot.text(), "line1\n\n\n\n\nline5");

    // Blocks inserted right above the start or right below the end of the replaced region are hidden.
    let mut writer = block_map.write(wraps_snapshot.clone(), Default::default(), None);
    writer.insert(vec![
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Above(buffer_snapshot.anchor_after(Point::new(0, 3))),
            height: Some(1),
            render: Arc::new(|_| div().into_any()),
            priority: 0,
        },
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Above(buffer_snapshot.anchor_after(Point::new(1, 3))),
            height: Some(1),
            render: Arc::new(|_| div().into_any()),
            priority: 0,
        },
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Below(buffer_snapshot.anchor_after(Point::new(6, 2))),
            height: Some(1),
            render: Arc::new(|_| div().into_any()),
            priority: 0,
        },
    ]);
    let blocks_snapshot = block_map.read(wraps_snapshot.clone(), Default::default(), None);
    assert_eq!(blocks_snapshot.text(), "\nline1\n\n\n\n\nline5");

    // Ensure blocks inserted *inside* replaced region are hidden.
    let mut writer = block_map.write(wraps_snapshot.clone(), Default::default(), None);
    writer.insert(vec![
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Below(buffer_snapshot.anchor_after(Point::new(1, 3))),
            height: Some(1),
            render: Arc::new(|_| div().into_any()),
            priority: 0,
        },
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Above(buffer_snapshot.anchor_after(Point::new(2, 1))),
            height: Some(1),
            render: Arc::new(|_| div().into_any()),
            priority: 0,
        },
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Above(buffer_snapshot.anchor_after(Point::new(6, 1))),
            height: Some(1),
            render: Arc::new(|_| div().into_any()),
            priority: 0,
        },
    ]);
    let blocks_snapshot = block_map.read(wraps_snapshot.clone(), Default::default(), None);
    assert_eq!(blocks_snapshot.text(), "\nline1\n\n\n\n\nline5");

    // Removing the replace block shows all the hidden blocks again.
    let mut writer = block_map.write(wraps_snapshot.clone(), Default::default(), None);
    writer.remove(HashSet::from_iter([replace_block_id]));
    let blocks_snapshot = block_map.read(wraps_snapshot, Default::default(), None);
    assert_eq!(
        blocks_snapshot.text(),
        "\nline1\n\nline2\n\n\nline 2.1\nline2.2\nline 2.3\nline 2.4\n\nline4\n\nline5"
    );
}

#[gpui::test]
fn test_custom_blocks_inside_buffer_folds(cx: &mut gpui::TestAppContext) {
    cx.update(init_test);

    let text = "111\n\n222\n\n333\n\n444\n\n555\n\n666";

    let buffer = cx.update(|cx| {
        let multibuffer = MultiBuffer::build_multi(
            [
                (text, vec![Point::new(0, 0)..Point::new(0, 3)]),
                (
                    text,
                    vec![
                        Point::new(2, 0)..Point::new(2, 3),
                        Point::new(4, 0)..Point::new(4, 3),
                        Point::new(6, 0)..Point::new(6, 3),
                    ],
                ),
                (
                    text,
                    vec![
                        Point::new(8, 0)..Point::new(8, 3),
                        Point::new(10, 0)..Point::new(10, 3),
                    ],
                ),
            ],
            cx,
        );
        assert_eq!(multibuffer.read(cx).snapshot(cx).excerpts().count(), 6);
        multibuffer
    });
    let buffer_snapshot = cx.update(|cx| buffer.read(cx).snapshot(cx));
    let buffer_ids = buffer_snapshot
        .excerpts()
        .map(|excerpt| excerpt.context.start.buffer_id)
        .dedup()
        .collect::<Vec<_>>();
    assert_eq!(buffer_ids.len(), 3);
    let buffer_id_1 = buffer_ids[0];
    let buffer_id_2 = buffer_ids[1];
    let buffer_id_3 = buffer_ids[2];

    let (_, inlay_snapshot) = InlayMap::new(buffer_snapshot.clone());
    let (_, fold_snapshot) = FoldMap::new(inlay_snapshot);
    let (_, tab_snapshot) = TabMap::new(fold_snapshot, 4.try_into().unwrap());
    let (_, wrap_snapshot) =
        cx.update(|cx| WrapMap::new(tab_snapshot, font("Helvetica"), px(14.0), None, cx));
    let mut block_map = BlockMap::new(wrap_snapshot.clone(), 2, 1);
    let blocks_snapshot = block_map.read(wrap_snapshot.clone(), Patch::default(), None);

    assert_eq!(
        blocks_snapshot.text(),
        "\n\n111\n\n\n222\n\n333\n\n444\n\n\n555\n\n666"
    );
    assert_eq!(
        blocks_snapshot
            .row_infos(BlockRow(0))
            .map(|i| i.buffer_row)
            .collect::<Vec<_>>(),
        vec![
            None,
            None,
            Some(0),
            None,
            None,
            Some(2),
            None,
            Some(4),
            None,
            Some(6),
            None,
            None,
            Some(8),
            None,
            Some(10),
        ]
    );

    let mut writer = block_map.write(wrap_snapshot.clone(), Patch::default(), None);
    let excerpt_blocks_2 = writer.insert(vec![
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Above(buffer_snapshot.anchor_after(Point::new(1, 0))),
            height: Some(1),
            render: Arc::new(|_| div().into_any()),
            priority: 0,
        },
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Above(buffer_snapshot.anchor_after(Point::new(2, 0))),
            height: Some(1),
            render: Arc::new(|_| div().into_any()),
            priority: 0,
        },
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Below(buffer_snapshot.anchor_after(Point::new(3, 0))),
            height: Some(1),
            render: Arc::new(|_| div().into_any()),
            priority: 0,
        },
    ]);
    let excerpt_blocks_3 = writer.insert(vec![
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Above(buffer_snapshot.anchor_after(Point::new(4, 0))),
            height: Some(1),
            render: Arc::new(|_| div().into_any()),
            priority: 0,
        },
        BlockProperties {
            style: BlockStyle::Fixed,
            placement: BlockPlacement::Below(buffer_snapshot.anchor_after(Point::new(5, 0))),
            height: Some(1),
            render: Arc::new(|_| div().into_any()),
            priority: 0,
        },
    ]);

    let blocks_snapshot = block_map.read(wrap_snapshot.clone(), Patch::default(), None);
    assert_eq!(
        blocks_snapshot.text(),
        "\n\n111\n\n\n\n222\n\n\n333\n\n444\n\n\n\n\n555\n\n666\n"
    );
    assert_eq!(
        blocks_snapshot
            .row_infos(BlockRow(0))
            .map(|i| i.buffer_row)
            .collect::<Vec<_>>(),
        vec![
            None,
            None,
            Some(0),
            None,
            None,
            None,
            Some(2),
            None,
            None,
            Some(4),
            None,
            Some(6),
            None,
            None,
            None,
            None,
            Some(8),
            None,
            Some(10),
            None,
        ]
    );

    let mut writer = block_map.write(wrap_snapshot.clone(), Patch::default(), None);
    buffer.read_with(cx, |buffer, cx| {
        writer.fold_buffers([buffer_id_1], buffer, cx);
    });
    let excerpt_blocks_1 = writer.insert(vec![BlockProperties {
        style: BlockStyle::Fixed,
        placement: BlockPlacement::Above(buffer_snapshot.anchor_after(Point::new(0, 0))),
        height: Some(1),
        render: Arc::new(|_| div().into_any()),
        priority: 0,
    }]);
    let blocks_snapshot = block_map.read(wrap_snapshot.clone(), Patch::default(), None);
    let blocks = blocks_snapshot
        .blocks_in_range(BlockRow(0)..BlockRow(u32::MAX))
        .collect::<Vec<_>>();
    for (_, block) in &blocks {
        if let BlockId::Custom(custom_block_id) = block.id() {
            assert!(
                !excerpt_blocks_1.contains(&custom_block_id),
                "Should have no blocks from the folded buffer"
            );
            assert!(
                excerpt_blocks_2.contains(&custom_block_id)
                    || excerpt_blocks_3.contains(&custom_block_id),
                "Should have only blocks from unfolded buffers"
            );
        }
    }
    assert_eq!(
        1,
        blocks
            .iter()
            .filter(|(_, block)| matches!(block, Block::FoldedBuffer { .. }))
            .count(),
        "Should have one folded block, producing a header of the second buffer"
    );
    assert_eq!(
        blocks_snapshot.text(),
        "\n\n\n\n\n222\n\n\n333\n\n444\n\n\n\n\n555\n\n666\n"
    );
    assert_eq!(
        blocks_snapshot
            .row_infos(BlockRow(0))
            .map(|i| i.buffer_row)
            .collect::<Vec<_>>(),
        vec![
            None,
            None,
            None,
            None,
            None,
            Some(2),
            None,
            None,
            Some(4),
            None,
            Some(6),
            None,
            None,
            None,
            None,
            Some(8),
            None,
            Some(10),
            None,
        ]
    );

    let mut writer = block_map.write(wrap_snapshot.clone(), Patch::default(), None);
    buffer.read_with(cx, |buffer, cx| {
        writer.fold_buffers([buffer_id_2], buffer, cx);
    });
    let blocks_snapshot = block_map.read(wrap_snapshot.clone(), Patch::default(), None);
    let blocks = blocks_snapshot
        .blocks_in_range(BlockRow(0)..BlockRow(u32::MAX))
        .collect::<Vec<_>>();
    for (_, block) in &blocks {
        if let BlockId::Custom(custom_block_id) = block.id() {
            assert!(
                !excerpt_blocks_1.contains(&custom_block_id),
                "Should have no blocks from the folded buffer_1"
            );
            assert!(
                !excerpt_blocks_2.contains(&custom_block_id),
                "Should have no blocks from the folded buffer_2"
            );
            assert!(
                excerpt_blocks_3.contains(&custom_block_id),
                "Should have only blocks from unfolded buffers"
            );
        }
    }
    assert_eq!(
        2,
        blocks
            .iter()
            .filter(|(_, block)| matches!(block, Block::FoldedBuffer { .. }))
            .count(),
        "Should have two folded blocks, producing headers"
    );
    assert_eq!(blocks_snapshot.text(), "\n\n\n\n\n\n\n555\n\n666\n");
    assert_eq!(
        blocks_snapshot
            .row_infos(BlockRow(0))
            .map(|i| i.buffer_row)
            .collect::<Vec<_>>(),
        vec![
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(8),
            None,
            Some(10),
            None,
        ]
    );

    let mut writer = block_map.write(wrap_snapshot.clone(), Patch::default(), None);
    buffer.read_with(cx, |buffer, cx| {
        writer.unfold_buffers([buffer_id_1], buffer, cx);
    });
    let blocks_snapshot = block_map.read(wrap_snapshot.clone(), Patch::default(), None);
    let blocks = blocks_snapshot
        .blocks_in_range(BlockRow(0)..BlockRow(u32::MAX))
        .collect::<Vec<_>>();
    for (_, block) in &blocks {
        if let BlockId::Custom(custom_block_id) = block.id() {
            assert!(
                !excerpt_blocks_2.contains(&custom_block_id),
                "Should have no blocks from the folded buffer_2"
            );
            assert!(
                excerpt_blocks_1.contains(&custom_block_id)
                    || excerpt_blocks_3.contains(&custom_block_id),
                "Should have only blocks from unfolded buffers"
            );
        }
    }
    assert_eq!(
        1,
        blocks
            .iter()
            .filter(|(_, block)| matches!(block, Block::FoldedBuffer { .. }))
            .count(),
        "Should be back to a single folded buffer, producing a header for buffer_2"
    );
    assert_eq!(
        blocks_snapshot.text(),
        "\n\n\n111\n\n\n\n\n\n555\n\n666\n",
        "Should have extra newline for 111 buffer, due to a new block added when it was folded"
    );
    assert_eq!(
        blocks_snapshot
            .row_infos(BlockRow(0))
            .map(|i| i.buffer_row)
            .collect::<Vec<_>>(),
        vec![
            None,
            None,
            None,
            Some(0),
            None,
            None,
            None,
            None,
            None,
            Some(8),
            None,
            Some(10),
            None,
        ]
    );

    let mut writer = block_map.write(wrap_snapshot.clone(), Patch::default(), None);
    buffer.read_with(cx, |buffer, cx| {
        writer.fold_buffers([buffer_id_3], buffer, cx);
    });
    let blocks_snapshot = block_map.read(wrap_snapshot, Patch::default(), None);
    let blocks = blocks_snapshot
        .blocks_in_range(BlockRow(0)..BlockRow(u32::MAX))
        .collect::<Vec<_>>();
    for (_, block) in &blocks {
        if let BlockId::Custom(custom_block_id) = block.id() {
            assert!(
                excerpt_blocks_1.contains(&custom_block_id),
                "Should have no blocks from the folded buffer_1"
            );
            assert!(
                !excerpt_blocks_2.contains(&custom_block_id),
                "Should have only blocks from unfolded buffers"
            );
            assert!(
                !excerpt_blocks_3.contains(&custom_block_id),
                "Should have only blocks from unfolded buffers"
            );
        }
    }

    assert_eq!(
        blocks_snapshot.text(),
        "\n\n\n111\n\n\n\n",
        "Should have a single, first buffer left after folding"
    );
    assert_eq!(
        blocks_snapshot
            .row_infos(BlockRow(0))
            .map(|i| i.buffer_row)
            .collect::<Vec<_>>(),
        vec![None, None, None, Some(0), None, None, None, None,]
    );
}

#[gpui::test]
fn test_basic_buffer_fold(cx: &mut gpui::TestAppContext) {
    cx.update(init_test);

    let text = "111";

    let buffer = cx.update(|cx| {
        MultiBuffer::build_multi([(text, vec![Point::new(0, 0)..Point::new(0, 3)])], cx)
    });
    let buffer_snapshot = cx.update(|cx| buffer.read(cx).snapshot(cx));
    let buffer_ids = buffer_snapshot
        .excerpts()
        .map(|excerpt| excerpt.context.start.buffer_id)
        .dedup()
        .collect::<Vec<_>>();
    assert_eq!(buffer_ids.len(), 1);
    let buffer_id = buffer_ids[0];

    let (_, inlay_snapshot) = InlayMap::new(buffer_snapshot);
    let (_, fold_snapshot) = FoldMap::new(inlay_snapshot);
    let (_, tab_snapshot) = TabMap::new(fold_snapshot, 4.try_into().unwrap());
    let (_, wrap_snapshot) =
        cx.update(|cx| WrapMap::new(tab_snapshot, font("Helvetica"), px(14.0), None, cx));
    let mut block_map = BlockMap::new(wrap_snapshot.clone(), 2, 1);
    let blocks_snapshot = block_map.read(wrap_snapshot.clone(), Patch::default(), None);

    assert_eq!(blocks_snapshot.text(), "\n\n111");

    let transforms = block_map.transforms.borrow().clone();
    let mut writer = block_map.write(wrap_snapshot.clone(), Patch::default(), None);
    buffer.read_with(cx, |buffer, cx| {
        writer.unfold_buffers([buffer_id], buffer, cx);
    });
    assert!(
        std::ptr::eq(
            transforms.first().unwrap(),
            block_map.transforms.borrow().first().unwrap()
        ),
        "Unfolding a buffer that isn't folded should not rebuild its transforms"
    );

    let mut writer = block_map.write(wrap_snapshot.clone(), Patch::default(), None);
    buffer.read_with(cx, |buffer, cx| {
        writer.fold_buffers([buffer_id], buffer, cx);
    });
    let blocks_snapshot = block_map.read(wrap_snapshot, Patch::default(), None);
    let blocks = blocks_snapshot
        .blocks_in_range(BlockRow(0)..BlockRow(u32::MAX))
        .collect::<Vec<_>>();
    assert_eq!(
        1,
        blocks
            .iter()
            .filter(|(_, block)| { matches!(block, Block::FoldedBuffer { .. }) })
            .count(),
        "Should have one folded block, producing a header of the second buffer"
    );
    assert_eq!(blocks_snapshot.text(), "\n");
    assert_eq!(
        blocks_snapshot
            .row_infos(BlockRow(0))
            .map(|i| i.buffer_row)
            .collect::<Vec<_>>(),
        vec![None, None],
        "When fully folded, should be no buffer rows"
    );
}

#[gpui::test(iterations = 60)]
fn test_random_blocks(cx: &mut gpui::TestAppContext, mut rng: StdRng) {
    cx.update(init_test);

    let operations =
        env::var("OPERATIONS").map_or(10, |i| i.parse().expect("invalid `OPERATIONS` variable"));

    let wrap_width = if rng.random_bool(0.2) {
        None
    } else {
        Some(px(rng.random_range(0.0..=100.0)))
    };
    let tab_size = 1.try_into().unwrap();
    let font_size = px(14.0);
    let buffer_start_header_height = rng.random_range(1..=5);
    let excerpt_header_height = rng.random_range(1..=5);

    log::info!("Wrap width: {:?}", wrap_width);
    log::info!("Excerpt Header Height: {:?}", excerpt_header_height);
    let is_singleton = rng.random();
    let buffer = if is_singleton {
        let len = rng.random_range(0..10);
        let text = RandomCharIter::new(&mut rng).take(len).collect::<String>();
        log::info!("initial singleton buffer text: {:?}", text);
        cx.update(|cx| MultiBuffer::build_simple(&text, cx))
    } else {
        cx.update(|cx| {
            let multibuffer = MultiBuffer::build_random(&mut rng, cx);
            log::info!(
                "initial multi-buffer text: {:?}",
                multibuffer.read(cx).read(cx).text()
            );
            multibuffer
        })
    };

    let mut buffer_snapshot = cx.update(|cx| buffer.read(cx).snapshot(cx));
    let (mut inlay_map, inlay_snapshot) = InlayMap::new(buffer_snapshot.clone());
    let (mut fold_map, fold_snapshot) = FoldMap::new(inlay_snapshot);
    let (mut tab_map, tab_snapshot) = TabMap::new(fold_snapshot, 4.try_into().unwrap());
    let font = test_font();
    let (wrap_map, wraps_snapshot) =
        cx.update(|cx| WrapMap::new(tab_snapshot, font, font_size, wrap_width, cx));
    let mut block_map = BlockMap::new(
        wraps_snapshot,
        buffer_start_header_height,
        excerpt_header_height,
    );

    for _ in 0..operations {
        let mut buffer_edits = Vec::new();
        match rng.random_range(0..=100) {
            0..=19 => {
                let wrap_width = if rng.random_bool(0.2) {
                    None
                } else {
                    Some(px(rng.random_range(0.0..=100.0)))
                };
                log::info!("Setting wrap width to {:?}", wrap_width);
                wrap_map.update(cx, |map, cx| map.set_wrap_width(wrap_width, cx));
            }
            20..=39 => {
                let block_count = rng.random_range(1..=5);
                let block_properties = (0..block_count)
                    .map(|_| {
                        let buffer = cx.update(|cx| buffer.read(cx).read(cx).clone());
                        let offset = buffer.clip_offset(
                            rng.random_range(MultiBufferOffset(0)..=buffer.len()),
                            Bias::Left,
                        );
                        let mut min_height = 0;
                        let placement = match rng.random_range(0..3) {
                            0 => {
                                min_height = 1;
                                let start = buffer.anchor_after(offset);
                                let end = buffer.anchor_after(buffer.clip_offset(
                                    rng.random_range(offset..=buffer.len()),
                                    Bias::Left,
                                ));
                                BlockPlacement::Replace(start..=end)
                            }
                            1 => BlockPlacement::Above(buffer.anchor_after(offset)),
                            _ => BlockPlacement::Below(buffer.anchor_after(offset)),
                        };

                        let height = rng.random_range(min_height..512);
                        BlockProperties {
                            style: BlockStyle::Fixed,
                            placement,
                            height: Some(height),
                            render: Arc::new(|_| div().into_any()),
                            priority: 0,
                        }
                    })
                    .collect::<Vec<_>>();

                let (inlay_snapshot, inlay_edits) = inlay_map.sync(buffer_snapshot.clone(), vec![]);
                let (fold_snapshot, fold_edits) = fold_map.read(inlay_snapshot, inlay_edits);
                let (tab_snapshot, tab_edits) = tab_map.sync(fold_snapshot, fold_edits, tab_size);
                let (wraps_snapshot, wrap_edits) = wrap_map.update(cx, |wrap_map, cx| {
                    wrap_map.sync(tab_snapshot, tab_edits, cx)
                });
                let mut block_map = block_map.write(wraps_snapshot, wrap_edits, None);
                let block_ids =
                    block_map.insert(block_properties.iter().map(|props| BlockProperties {
                        placement: props.placement.clone(),
                        height: props.height,
                        style: props.style,
                        render: Arc::new(|_| div().into_any()),
                        priority: 0,
                    }));

                for (block_properties, block_id) in block_properties.iter().zip(block_ids) {
                    log::info!(
                        "inserted block {:?} with height {:?} and id {:?}",
                        block_properties
                            .placement
                            .as_ref()
                            .map(|p| p.to_point(&buffer_snapshot)),
                        block_properties.height,
                        block_id
                    );
                }
            }
            40..=59 if !block_map.custom_blocks.is_empty() => {
                let block_count = rng.random_range(1..=4.min(block_map.custom_blocks.len()));
                let block_ids_to_remove = block_map
                    .custom_blocks
                    .sample(&mut rng, block_count)
                    .map(|block| block.id)
                    .collect::<HashSet<_>>();

                let (inlay_snapshot, inlay_edits) = inlay_map.sync(buffer_snapshot.clone(), vec![]);
                let (fold_snapshot, fold_edits) = fold_map.read(inlay_snapshot, inlay_edits);
                let (tab_snapshot, tab_edits) = tab_map.sync(fold_snapshot, fold_edits, tab_size);
                let (wraps_snapshot, wrap_edits) = wrap_map.update(cx, |wrap_map, cx| {
                    wrap_map.sync(tab_snapshot, tab_edits, cx)
                });
                let mut block_map = block_map.write(wraps_snapshot, wrap_edits, None);
                log::info!(
                    "removing {} blocks: {:?}",
                    block_ids_to_remove.len(),
                    block_ids_to_remove
                );
                block_map.remove(block_ids_to_remove);
            }
            60..=79 => {
                if buffer.read_with(cx, |buffer, _| buffer.is_singleton()) {
                    log::info!("Noop fold/unfold operation on a singleton buffer");
                    continue;
                }
                let (inlay_snapshot, inlay_edits) = inlay_map.sync(buffer_snapshot.clone(), vec![]);
                let (fold_snapshot, fold_edits) = fold_map.read(inlay_snapshot, inlay_edits);
                let (tab_snapshot, tab_edits) = tab_map.sync(fold_snapshot, fold_edits, tab_size);
                let (wraps_snapshot, wrap_edits) = wrap_map.update(cx, |wrap_map, cx| {
                    wrap_map.sync(tab_snapshot, tab_edits, cx)
                });
                let mut block_map = block_map.write(wraps_snapshot, wrap_edits, None);
                let folded_buffers: Vec<_> =
                    block_map.block_map.folded_buffers.iter().cloned().collect();
                let mut unfolded_buffers = buffer_snapshot
                    .buffer_ids_for_range(Anchor::Min..Anchor::Max)
                    .collect::<Vec<_>>();
                unfolded_buffers.dedup();
                log::debug!("All buffers {unfolded_buffers:?}");
                log::debug!("Folded buffers {folded_buffers:?}");
                unfolded_buffers
                    .retain(|buffer_id| !block_map.block_map.folded_buffers.contains(buffer_id));
                let mut folded_count = folded_buffers.len();
                let mut unfolded_count = unfolded_buffers.len();

                let fold = !unfolded_buffers.is_empty() && rng.random_bool(0.5);
                let unfold = !folded_buffers.is_empty() && rng.random_bool(0.5);
                if !fold && !unfold {
                    log::info!(
                        "Noop fold/unfold operation. Unfolded buffers: {unfolded_count}, folded buffers: {folded_count}"
                    );
                    continue;
                }

                buffer.update(cx, |buffer, cx| {
                    if fold {
                        let buffer_to_fold =
                            unfolded_buffers[rng.random_range(0..unfolded_buffers.len())];
                        log::info!("Folding {buffer_to_fold:?}");
                        let related_excerpts = buffer_snapshot
                            .excerpts()
                            .filter_map(|excerpt| {
                                if excerpt.context.start.buffer_id == buffer_to_fold {
                                    Some((
                                        excerpt.context.start,
                                        buffer_snapshot
                                            .buffer_for_id(buffer_to_fold)
                                            .unwrap()
                                            .text_for_range(excerpt.context)
                                            .collect::<String>(),
                                    ))
                                } else {
                                    None
                                }
                            })
                            .collect::<Vec<_>>();
                        log::info!(
                            "Folding {buffer_to_fold:?}, related excerpts: {related_excerpts:?}"
                        );
                        folded_count += 1;
                        unfolded_count -= 1;
                        block_map.fold_buffers([buffer_to_fold], buffer, cx);
                    }
                    if unfold {
                        let buffer_to_unfold =
                            folded_buffers[rng.random_range(0..folded_buffers.len())];
                        log::info!("Unfolding {buffer_to_unfold:?}");
                        unfolded_count += 1;
                        folded_count -= 1;
                        block_map.unfold_buffers([buffer_to_unfold], buffer, cx);
                    }
                    log::info!(
                        "Unfolded buffers: {unfolded_count}, folded buffers: {folded_count}"
                    );
                });
            }
            _ => {
                buffer.update(cx, |buffer, cx| {
                    let mutation_count = rng.random_range(1..=5);
                    let subscription = buffer.subscribe();
                    buffer.randomly_mutate(&mut rng, mutation_count, cx);
                    buffer_snapshot = buffer.snapshot(cx);
                    buffer_edits.extend(subscription.consume());
                    log::info!("buffer text: {:?}", buffer_snapshot.text());
                });
            }
        }

        let (inlay_snapshot, inlay_edits) = inlay_map.sync(buffer_snapshot.clone(), buffer_edits);
        let (fold_snapshot, fold_edits) = fold_map.read(inlay_snapshot, inlay_edits);
        let (tab_snapshot, tab_edits) = tab_map.sync(fold_snapshot, fold_edits, tab_size);
        let (wraps_snapshot, wrap_edits) = wrap_map.update(cx, |wrap_map, cx| {
            wrap_map.sync(tab_snapshot, tab_edits, cx)
        });
        let blocks_snapshot = block_map.read(wraps_snapshot.clone(), wrap_edits, None);
        assert_eq!(
            blocks_snapshot.transforms.summary().input_rows,
            wraps_snapshot.max_point().row() + RowDelta(1)
        );
        log::info!("wrapped text: {:?}", wraps_snapshot.text());
        log::info!("blocks text: {:?}", blocks_snapshot.text());

        let mut expected_blocks = Vec::new();
        expected_blocks.extend(block_map.custom_blocks.iter().filter_map(|block| {
            Some((
                block.placement.to_wrap_row(&wraps_snapshot)?,
                Block::Custom(block.clone()),
            ))
        }));

        let mut inlay_point_cursor = wraps_snapshot.inlay_point_cursor();
        let mut tab_point_cursor = wraps_snapshot.tab_point_cursor();
        let mut fold_point_cursor = wraps_snapshot.fold_point_cursor();
        let mut wrap_point_cursor = wraps_snapshot.wrap_point_cursor();

        // Note that this needs to be synced with the related section in BlockMap::sync
        expected_blocks.extend(block_map.header_and_footer_blocks(
            &buffer_snapshot,
            MultiBufferOffset(0)..,
            |point, bias| {
                wrap_point_cursor
                    .map(
                        tab_point_cursor
                            .map(fold_point_cursor.map(inlay_point_cursor.map(point, bias), bias)),
                    )
                    .row()
            },
        ));

        BlockMap::sort_blocks(&mut expected_blocks);

        for (placement, block) in &expected_blocks {
            log::info!(
                "Block {:?} placement: {:?} Height: {:?}",
                block.id(),
                placement,
                block.height()
            );
        }

        let mut sorted_blocks_iter = expected_blocks.into_iter().peekable();

        let input_buffer_rows = buffer_snapshot
            .row_infos(MultiBufferRow(0))
            .map(|row| row.buffer_row)
            .collect::<Vec<_>>();
        let mut expected_buffer_rows = Vec::new();
        let mut expected_text = String::new();
        let mut expected_block_positions = Vec::new();
        let mut expected_replaced_buffer_rows = HashSet::default();
        let input_text = wraps_snapshot.text();

        // Loop over the input lines, creating (N - 1) empty lines for
        // blocks of height N.
        //
        // It's important to note that output *starts* as one empty line,
        // so we special case row 0 to assume a leading '\n'.
        //
        // Linehood is the birthright of strings.
        let input_text_lines = input_text.split('\n').enumerate();
        let mut block_row = 0;
        for (wrap_row, input_line) in input_text_lines {
            let wrap_row = WrapRow(wrap_row as u32);
            let multibuffer_row = wraps_snapshot
                .to_point(WrapPoint::new(wrap_row, 0), Bias::Left)
                .row;

            // Create empty lines for the above block
            while let Some((placement, block)) = sorted_blocks_iter.peek() {
                if *placement.start() == wrap_row && block.place_above() {
                    let (_, block) = sorted_blocks_iter.next().unwrap();
                    expected_block_positions.push((block_row, block.id()));
                    if block.height() > 0 {
                        let text = "\n".repeat((block.height() - 1) as usize);
                        if block_row > 0 {
                            expected_text.push('\n')
                        }
                        expected_text.push_str(&text);
                        for _ in 0..block.height() {
                            expected_buffer_rows.push(None);
                        }
                        block_row += block.height();
                    }
                } else {
                    break;
                }
            }

            // Skip lines within replace blocks, then create empty lines for the replace block's height
            let mut is_in_replace_block = false;
            if let Some((BlockPlacement::Replace(replace_range), block)) = sorted_blocks_iter.peek()
                && wrap_row >= *replace_range.start()
            {
                is_in_replace_block = true;

                if wrap_row == *replace_range.start() {
                    if matches!(block, Block::FoldedBuffer { .. }) {
                        expected_buffer_rows.push(None);
                    } else {
                        expected_buffer_rows.push(input_buffer_rows[multibuffer_row as usize]);
                    }
                }

                if wrap_row == *replace_range.end() {
                    expected_block_positions.push((block_row, block.id()));
                    let text = "\n".repeat((block.height() - 1) as usize);
                    if block_row > 0 {
                        expected_text.push('\n');
                    }
                    expected_text.push_str(&text);

                    for _ in 1..block.height() {
                        expected_buffer_rows.push(None);
                    }
                    block_row += block.height();

                    sorted_blocks_iter.next();
                }
            }

            if is_in_replace_block {
                expected_replaced_buffer_rows.insert(MultiBufferRow(multibuffer_row));
            } else {
                let buffer_row = input_buffer_rows[multibuffer_row as usize];
                let soft_wrapped = wraps_snapshot
                    .to_tab_point(WrapPoint::new(wrap_row, 0))
                    .column()
                    > 0;
                expected_buffer_rows.push(if soft_wrapped { None } else { buffer_row });
                if block_row > 0 {
                    expected_text.push('\n');
                }
                expected_text.push_str(input_line);
                block_row += 1;
            }

            while let Some((placement, block)) = sorted_blocks_iter.peek() {
                if *placement.end() == wrap_row && block.place_below() {
                    let (_, block) = sorted_blocks_iter.next().unwrap();
                    expected_block_positions.push((block_row, block.id()));
                    if block.height() > 0 {
                        let text = "\n".repeat((block.height() - 1) as usize);
                        if block_row > 0 {
                            expected_text.push('\n')
                        }
                        expected_text.push_str(&text);
                        for _ in 0..block.height() {
                            expected_buffer_rows.push(None);
                        }
                        block_row += block.height();
                    }
                } else {
                    break;
                }
            }
        }

        let expected_lines = expected_text.split('\n').collect::<Vec<_>>();
        let expected_row_count = expected_lines.len();
        log::info!("expected text: {expected_text:?}");

        assert_eq!(
            blocks_snapshot.max_point().row + 1,
            expected_row_count as u32,
            "actual row count != expected row count",
        );
        assert_eq!(
            blocks_snapshot.text(),
            expected_text,
            "actual text != expected text",
        );

        for start_row in 0..expected_row_count {
            let end_row = rng.random_range(start_row + 1..=expected_row_count);
            let mut expected_text = expected_lines[start_row..end_row].join("\n");
            if end_row < expected_row_count {
                expected_text.push('\n');
            }

            let actual_text = blocks_snapshot
                .chunks(
                    BlockRow(start_row as u32)..BlockRow(end_row as u32),
                    LanguageAwareStyling {
                        tree_sitter: false,
                        diagnostics: false,
                    },
                    false,
                    Highlights::default(),
                )
                .map(|chunk| chunk.text)
                .collect::<String>();
            assert_eq!(
                actual_text,
                expected_text,
                "incorrect text starting row row range {:?}",
                start_row..end_row
            );
            assert_eq!(
                blocks_snapshot
                    .row_infos(BlockRow(start_row as u32))
                    .map(|row_info| row_info.buffer_row)
                    .collect::<Vec<_>>(),
                &expected_buffer_rows[start_row..],
                "incorrect buffer_rows starting at row {:?}",
                start_row
            );
        }

        assert_eq!(
            blocks_snapshot
                .blocks_in_range(BlockRow(0)..BlockRow(expected_row_count as u32))
                .map(|(row, block)| (row.0, block.id()))
                .collect::<Vec<_>>(),
            expected_block_positions,
            "invalid blocks_in_range({:?})",
            0..expected_row_count
        );

        for (_, expected_block) in
            blocks_snapshot.blocks_in_range(BlockRow(0)..BlockRow(expected_row_count as u32))
        {
            let actual_block = blocks_snapshot.block_for_id(expected_block.id());
            assert_eq!(
                actual_block.map(|block| block.id()),
                Some(expected_block.id())
            );
        }

        for (block_row, block_id) in expected_block_positions {
            if let BlockId::Custom(block_id) = block_id {
                assert_eq!(
                    blocks_snapshot.row_for_block(block_id),
                    Some(BlockRow(block_row))
                );
            }
        }

        let mut expected_longest_rows = Vec::new();
        let mut longest_line_len = -1_isize;
        for (row, line) in expected_lines.iter().enumerate() {
            let row = row as u32;

            assert_eq!(
                blocks_snapshot.line_len(BlockRow(row)),
                line.len() as u32,
                "invalid line len for row {}",
                row
            );

            let line_char_count = line.chars().count() as isize;
            match line_char_count.cmp(&longest_line_len) {
                Ordering::Less => {}
                Ordering::Equal => expected_longest_rows.push(row),
                Ordering::Greater => {
                    longest_line_len = line_char_count;
                    expected_longest_rows.clear();
                    expected_longest_rows.push(row);
                }
            }
        }

        let longest_row = blocks_snapshot.longest_row();
        assert!(
            expected_longest_rows.contains(&longest_row.0),
            "incorrect longest row {}. expected {:?} with length {}",
            longest_row.0,
            expected_longest_rows,
            longest_line_len,
        );

        for _ in 0..10 {
            let end_row = rng.random_range(1..=expected_lines.len());
            let start_row = rng.random_range(0..end_row);

            let mut expected_longest_rows_in_range = vec![];
            let mut longest_line_len_in_range = 0;

            for (row, line) in ((start_row as u32)..).zip(expected_lines[start_row..end_row].iter())
            {
                let line_char_count = line.chars().count() as isize;
                match line_char_count.cmp(&longest_line_len_in_range) {
                    Ordering::Less => {}
                    Ordering::Equal => expected_longest_rows_in_range.push(row),
                    Ordering::Greater => {
                        longest_line_len_in_range = line_char_count;
                        expected_longest_rows_in_range.clear();
                        expected_longest_rows_in_range.push(row);
                    }
                }
            }

            let longest_row_in_range = blocks_snapshot
                .longest_row_in_range(BlockRow(start_row as u32)..BlockRow(end_row as u32));
            assert!(
                expected_longest_rows_in_range.contains(&longest_row_in_range.0),
                "incorrect longest row {} in range {:?}. expected {:?} with length {}",
                longest_row.0,
                start_row..end_row,
                expected_longest_rows_in_range,
                longest_line_len_in_range,
            );
        }

        // Ensure that conversion between block points and wrap points is stable.
        for row in 0..=blocks_snapshot.wrap_snapshot.max_point().row().0 {
            let wrap_point = WrapPoint::new(WrapRow(row), 0);
            let block_point = blocks_snapshot.to_block_point(wrap_point);
            let left_wrap_point = blocks_snapshot.to_wrap_point(block_point, Bias::Left);
            let right_wrap_point = blocks_snapshot.to_wrap_point(block_point, Bias::Right);
            assert_eq!(blocks_snapshot.to_block_point(left_wrap_point), block_point);
            assert_eq!(
                blocks_snapshot.to_block_point(right_wrap_point),
                block_point
            );
        }

        let mut block_point = BlockPoint::new(BlockRow(0), 0);
        for c in expected_text.chars() {
            let left_point = blocks_snapshot.clip_point(block_point, Bias::Left);
            let left_buffer_point = blocks_snapshot.to_point(left_point, Bias::Left);
            assert_eq!(
                blocks_snapshot
                    .to_block_point(blocks_snapshot.to_wrap_point(left_point, Bias::Left)),
                left_point,
                "block point: {:?}, wrap point: {:?}",
                block_point,
                blocks_snapshot.to_wrap_point(left_point, Bias::Left)
            );
            assert_eq!(
                left_buffer_point,
                buffer_snapshot.clip_point(left_buffer_point, Bias::Right),
                "{:?} is not valid in buffer coordinates",
                left_point
            );

            let right_point = blocks_snapshot.clip_point(block_point, Bias::Right);
            let right_buffer_point = blocks_snapshot.to_point(right_point, Bias::Right);
            assert_eq!(
                blocks_snapshot
                    .to_block_point(blocks_snapshot.to_wrap_point(right_point, Bias::Right)),
                right_point,
                "block point: {:?}, wrap point: {:?}",
                block_point,
                blocks_snapshot.to_wrap_point(right_point, Bias::Right)
            );
            assert_eq!(
                right_buffer_point,
                buffer_snapshot.clip_point(right_buffer_point, Bias::Left),
                "{:?} is not valid in buffer coordinates",
                right_point
            );

            if c == '\n' {
                block_point.0 += Point::new(1, 0);
            } else {
                block_point.column += c.len_utf8() as u32;
            }
        }

        for buffer_row in 0..=buffer_snapshot.max_point().row {
            let buffer_row = MultiBufferRow(buffer_row);
            assert_eq!(
                blocks_snapshot.is_line_replaced(buffer_row),
                expected_replaced_buffer_rows.contains(&buffer_row),
                "incorrect is_line_replaced({buffer_row:?}), expected replaced rows: {expected_replaced_buffer_rows:?}",
            );
        }
    }
}

#[gpui::test]
fn test_remove_intersecting_replace_blocks_edge_case(cx: &mut gpui::TestAppContext) {
    cx.update(init_test);

    let text = "abc\ndef\nghi\njkl\nmno";
    let buffer = cx.update(|cx| MultiBuffer::build_simple(text, cx));
    let buffer_snapshot = cx.update(|cx| buffer.read(cx).snapshot(cx));
    let (_inlay_map, inlay_snapshot) = InlayMap::new(buffer_snapshot.clone());
    let (_fold_map, fold_snapshot) = FoldMap::new(inlay_snapshot);
    let (_tab_map, tab_snapshot) = TabMap::new(fold_snapshot, 4.try_into().unwrap());
    let (_wrap_map, wraps_snapshot) =
        cx.update(|cx| WrapMap::new(tab_snapshot, font("Helvetica"), px(14.0), None, cx));
    let mut block_map = BlockMap::new(wraps_snapshot.clone(), 1, 1);

    let mut writer = block_map.write(wraps_snapshot.clone(), Default::default(), None);
    let _block_id = writer.insert(vec![BlockProperties {
        style: BlockStyle::Fixed,
        placement: BlockPlacement::Above(buffer_snapshot.anchor_after(Point::new(1, 0))),
        height: Some(1),
        render: Arc::new(|_| div().into_any()),
        priority: 0,
    }])[0];

    let blocks_snapshot = block_map.read(wraps_snapshot.clone(), Default::default(), None);
    assert_eq!(blocks_snapshot.text(), "abc\n\ndef\nghi\njkl\nmno");

    let mut writer = block_map.write(wraps_snapshot.clone(), Default::default(), None);
    writer.remove_intersecting_replace_blocks(
        [buffer_snapshot
            .anchor_after(Point::new(1, 0))
            .to_offset(&buffer_snapshot)
            ..buffer_snapshot
                .anchor_after(Point::new(1, 0))
                .to_offset(&buffer_snapshot)],
        false,
    );
    let blocks_snapshot = block_map.read(wraps_snapshot, Default::default(), None);
    assert_eq!(blocks_snapshot.text(), "abc\n\ndef\nghi\njkl\nmno");
}

#[gpui::test]
fn test_folded_buffer_with_near_blocks(cx: &mut gpui::TestAppContext) {
    cx.update(init_test);

    let text = "line 1\nline 2\nline 3";
    let buffer = cx.update(|cx| {
        MultiBuffer::build_multi([(text, vec![Point::new(0, 0)..Point::new(2, 6)])], cx)
    });
    let buffer_snapshot = cx.update(|cx| buffer.read(cx).snapshot(cx));
    let buffer_ids = buffer_snapshot
        .excerpts()
        .map(|excerpt| excerpt.context.start.buffer_id)
        .dedup()
        .collect::<Vec<_>>();
    assert_eq!(buffer_ids.len(), 1);
    let buffer_id = buffer_ids[0];

    let (_, inlay_snapshot) = InlayMap::new(buffer_snapshot.clone());
    let (_, fold_snapshot) = FoldMap::new(inlay_snapshot);
    let (_, tab_snapshot) = TabMap::new(fold_snapshot, 4.try_into().unwrap());
    let (_, wrap_snapshot) =
        cx.update(|cx| WrapMap::new(tab_snapshot, font("Helvetica"), px(14.0), None, cx));
    let mut block_map = BlockMap::new(wrap_snapshot.clone(), 1, 1);

    let mut writer = block_map.write(wrap_snapshot.clone(), Patch::default(), None);
    writer.insert(vec![BlockProperties {
        style: BlockStyle::Fixed,
        placement: BlockPlacement::Near(buffer_snapshot.anchor_after(Point::new(0, 0))),
        height: Some(1),
        render: Arc::new(|_| div().into_any()),
        priority: 0,
    }]);

    let blocks_snapshot = block_map.read(wrap_snapshot.clone(), Patch::default(), None);
    assert_eq!(blocks_snapshot.text(), "\nline 1\n\nline 2\nline 3");

    let mut writer = block_map.write(wrap_snapshot.clone(), Patch::default(), None);
    buffer.read_with(cx, |buffer, cx| {
        writer.fold_buffers([buffer_id], buffer, cx);
    });

    let blocks_snapshot = block_map.read(wrap_snapshot, Patch::default(), None);
    assert_eq!(blocks_snapshot.text(), "");
}

#[gpui::test]
fn test_folded_buffer_with_near_blocks_on_last_line(cx: &mut gpui::TestAppContext) {
    cx.update(init_test);

    let text = "line 1\nline 2\nline 3\nline 4";
    let buffer = cx.update(|cx| {
        MultiBuffer::build_multi([(text, vec![Point::new(0, 0)..Point::new(3, 6)])], cx)
    });
    let buffer_snapshot = cx.update(|cx| buffer.read(cx).snapshot(cx));
    let buffer_ids = buffer_snapshot
        .excerpts()
        .map(|excerpt| excerpt.context.start.buffer_id)
        .dedup()
        .collect::<Vec<_>>();
    assert_eq!(buffer_ids.len(), 1);
    let buffer_id = buffer_ids[0];

    let (_, inlay_snapshot) = InlayMap::new(buffer_snapshot.clone());
    let (_, fold_snapshot) = FoldMap::new(inlay_snapshot);
    let (_, tab_snapshot) = TabMap::new(fold_snapshot, 4.try_into().unwrap());
    let (_, wrap_snapshot) =
        cx.update(|cx| WrapMap::new(tab_snapshot, font("Helvetica"), px(14.0), None, cx));
    let mut block_map = BlockMap::new(wrap_snapshot.clone(), 1, 1);

    let mut writer = block_map.write(wrap_snapshot.clone(), Patch::default(), None);
    writer.insert(vec![BlockProperties {
        style: BlockStyle::Fixed,
        placement: BlockPlacement::Near(buffer_snapshot.anchor_after(Point::new(3, 6))),
        height: Some(1),
        render: Arc::new(|_| div().into_any()),
        priority: 0,
    }]);

    let blocks_snapshot = block_map.read(wrap_snapshot.clone(), Patch::default(), None);
    assert_eq!(blocks_snapshot.text(), "\nline 1\nline 2\nline 3\nline 4\n");

    let mut writer = block_map.write(wrap_snapshot.clone(), Patch::default(), None);
    buffer.read_with(cx, |buffer, cx| {
        writer.fold_buffers([buffer_id], buffer, cx);
    });

    let blocks_snapshot = block_map.read(wrap_snapshot, Patch::default(), None);
    assert_eq!(blocks_snapshot.text(), "");
}

#[gpui::test]
fn test_companion_spacer_blocks(cx: &mut gpui::TestAppContext) {
    cx.update(init_test);

    let base_text = "aaa\nbbb\nccc\nddd\nddd\nddd\neee\n";
    let main_text = "aaa\nddd\nddd\nddd\nXXX\nYYY\nZZZ\neee\n";

    let rhs_buffer = cx.new(|cx| Buffer::local(main_text, cx));
    let diff = cx.new(|cx| {
        BufferDiff::new_with_base_text(base_text, &rhs_buffer.read(cx).text_snapshot(), cx)
    });
    let lhs_buffer = diff.read_with(cx, |diff, _| diff.base_text_buffer().clone());

    let lhs_multibuffer = cx.new(|cx| {
        let mut mb = MultiBuffer::new(Capability::ReadWrite);
        mb.set_excerpts_for_buffer(
            lhs_buffer.clone(),
            [Point::zero()..lhs_buffer.read(cx).max_point()],
            0,
            cx,
        );
        mb.add_inverted_diff(diff.clone(), rhs_buffer.clone(), cx);
        mb
    });
    let rhs_multibuffer = cx.new(|cx| {
        let mut mb = MultiBuffer::new(Capability::ReadWrite);
        mb.set_excerpts_for_buffer(
            rhs_buffer.clone(),
            [Point::zero()..rhs_buffer.read(cx).max_point()],
            0,
            cx,
        );
        mb.add_diff(diff.clone(), cx);
        mb
    });
    let subscription = rhs_multibuffer.update(cx, |rhs_multibuffer, _| rhs_multibuffer.subscribe());

    let lhs_buffer_snapshot = cx.update(|cx| lhs_multibuffer.read(cx).snapshot(cx));
    let (mut _lhs_inlay_map, lhs_inlay_snapshot) = InlayMap::new(lhs_buffer_snapshot);
    let (mut _lhs_fold_map, lhs_fold_snapshot) = FoldMap::new(lhs_inlay_snapshot);
    let (mut _lhs_tab_map, lhs_tab_snapshot) =
        TabMap::new(lhs_fold_snapshot, 4.try_into().unwrap());
    let (_lhs_wrap_map, lhs_wrap_snapshot) =
        cx.update(|cx| WrapMap::new(lhs_tab_snapshot, font("Helvetica"), px(14.0), None, cx));
    let lhs_block_map = BlockMap::new(lhs_wrap_snapshot.clone(), 0, 0);

    let rhs_buffer_snapshot = cx.update(|cx| rhs_multibuffer.read(cx).snapshot(cx));
    let (mut rhs_inlay_map, rhs_inlay_snapshot) = InlayMap::new(rhs_buffer_snapshot);
    let (mut rhs_fold_map, rhs_fold_snapshot) = FoldMap::new(rhs_inlay_snapshot);
    let (mut rhs_tab_map, rhs_tab_snapshot) = TabMap::new(rhs_fold_snapshot, 4.try_into().unwrap());
    let (rhs_wrap_map, rhs_wrap_snapshot) =
        cx.update(|cx| WrapMap::new(rhs_tab_snapshot, font("Helvetica"), px(14.0), None, cx));
    let rhs_block_map = BlockMap::new(rhs_wrap_snapshot.clone(), 0, 0);

    let rhs_entity_id = rhs_multibuffer.entity_id();

    let companion = cx.new(|_| Companion::new(rhs_entity_id));

    let rhs_edits = Patch::new(vec![text::Edit {
        old: WrapRow(0)..rhs_wrap_snapshot.max_point().row(),
        new: WrapRow(0)..rhs_wrap_snapshot.max_point().row(),
    }]);
    let lhs_edits = Patch::new(vec![text::Edit {
        old: WrapRow(0)..lhs_wrap_snapshot.max_point().row(),
        new: WrapRow(0)..lhs_wrap_snapshot.max_point().row(),
    }]);

    let rhs_snapshot = companion.read_with(cx, |companion, _cx| {
        rhs_block_map.read(
            rhs_wrap_snapshot.clone(),
            rhs_edits.clone(),
            Some(CompanionView::new(
                rhs_entity_id,
                &lhs_wrap_snapshot,
                &lhs_edits,
                companion,
            )),
        )
    });

    let lhs_entity_id = lhs_multibuffer.entity_id();
    let lhs_snapshot = companion.read_with(cx, |companion, _cx| {
        lhs_block_map.read(
            lhs_wrap_snapshot.clone(),
            lhs_edits.clone(),
            Some(CompanionView::new(
                lhs_entity_id,
                &rhs_wrap_snapshot,
                &rhs_edits,
                companion,
            )),
        )
    });

    // LHS:
    //   aaa
    // - bbb
    // - ccc
    //   ddd
    //   ddd
    //   ddd
    //   <extra line>
    //   <extra line>
    //   <extra line>
    //   *eee
    //
    // RHS:
    //   aaa
    //   <extra line>
    //   <extra line>
    //   ddd
    //   ddd
    //   ddd
    // + XXX
    // + YYY
    // + ZZZ
    //   eee

    assert_eq!(
        rhs_snapshot.snapshot.text(),
        "aaa\n\n\nddd\nddd\nddd\nXXX\nYYY\nZZZ\neee\n",
        "RHS should have 2 spacer lines after 'aaa' to align with LHS's deleted lines"
    );

    assert_eq!(
        lhs_snapshot.snapshot.text(),
        "aaa\nbbb\nccc\nddd\nddd\nddd\n\n\n\neee\n",
        "LHS should have 3 spacer lines in place of RHS's inserted lines"
    );

    // LHS:
    //   aaa
    // - bbb
    // - ccc
    //   ddd
    //   ddd
    //   ddd
    //   <extra line>
    //   <extra line>
    //   <extra line>
    //   eee
    //
    // RHS:
    //   aaa
    //   <extra line>
    //   <extra line>
    //   ddd
    //   foo
    //   foo
    //   foo
    //   ddd
    //   ddd
    // + XXX
    // + YYY
    // + ZZZ
    //   eee

    let rhs_buffer_snapshot = rhs_multibuffer.update(cx, |multibuffer, cx| {
        multibuffer.edit(
            [(Point::new(2, 0)..Point::new(2, 0), "foo\nfoo\nfoo\n")],
            None,
            cx,
        );
        multibuffer.snapshot(cx)
    });

    let (rhs_inlay_snapshot, rhs_inlay_edits) =
        rhs_inlay_map.sync(rhs_buffer_snapshot, subscription.consume().into_inner());
    let (rhs_fold_snapshot, rhs_fold_edits) =
        rhs_fold_map.read(rhs_inlay_snapshot, rhs_inlay_edits);
    let (rhs_tab_snapshot, rhs_tab_edits) =
        rhs_tab_map.sync(rhs_fold_snapshot, rhs_fold_edits, 4.try_into().unwrap());
    let (rhs_wrap_snapshot, rhs_wrap_edits) = rhs_wrap_map.update(cx, |wrap_map, cx| {
        wrap_map.sync(rhs_tab_snapshot, rhs_tab_edits, cx)
    });

    let rhs_snapshot = companion.read_with(cx, |companion, _cx| {
        rhs_block_map.read(
            rhs_wrap_snapshot.clone(),
            rhs_wrap_edits.clone(),
            Some(CompanionView::new(
                rhs_entity_id,
                &lhs_wrap_snapshot,
                &Default::default(),
                companion,
            )),
        )
    });

    let lhs_snapshot = companion.read_with(cx, |companion, _cx| {
        lhs_block_map.read(
            lhs_wrap_snapshot.clone(),
            Default::default(),
            Some(CompanionView::new(
                lhs_entity_id,
                &rhs_wrap_snapshot,
                &rhs_wrap_edits,
                companion,
            )),
        )
    });

    assert_eq!(
        rhs_snapshot.snapshot.text(),
        "aaa\n\n\nddd\nfoo\nfoo\nfoo\nddd\nddd\nXXX\nYYY\nZZZ\neee\n",
        "RHS should have the insertion"
    );

    assert_eq!(
        lhs_snapshot.snapshot.text(),
        "aaa\nbbb\nccc\nddd\n\n\n\nddd\nddd\n\n\n\neee\n",
        "LHS should have 3 more spacer lines to balance the insertion"
    );
}

// Regression test for ZZZ-9V4: `BlockMap::sync` walks the (old) transform
// tree with a `WrapRow` cursor and used to `cursor.item().unwrap()` for
// every edit, assuming each edit's `old.start` lands strictly inside the
// tree. The companion (split-diff) branch of `sync` can compose an edit
// anchored at the trailing boundary of the old transforms
// (`old.start == input_rows`), at which point the cursor is past the end of
// the tree and `item()` is `None`. That used to abort the process.
#[gpui::test]
fn test_sync_edit_anchored_at_end_of_transforms(cx: &mut gpui::TestAppContext) {
    cx.update(init_test);

    let buffer = cx.update(|cx| MultiBuffer::build_simple("aaa\nbbb\nccc\n", cx));
    let buffer_snapshot = cx.update(|cx| buffer.read(cx).snapshot(cx));
    let subscription = buffer.update(cx, |buffer, _| buffer.subscribe());

    let (mut inlay_map, inlay_snapshot) = InlayMap::new(buffer_snapshot);
    let (mut fold_map, fold_snapshot) = FoldMap::new(inlay_snapshot);
    let (mut tab_map, tab_snapshot) = TabMap::new(fold_snapshot, 4.try_into().unwrap());
    let (wrap_map, old_wrap_snapshot) =
        cx.update(|cx| WrapMap::new(tab_snapshot, test_font(), px(14.0), None, cx));
    let block_map = BlockMap::new(old_wrap_snapshot.clone(), 0, 0);

    // The tree now spans exactly `old_end` input rows.
    let old_end = old_wrap_snapshot.max_point().row() + RowDelta(1);

    // Grow the buffer so the new snapshot is larger than the old transforms.
    let buffer_snapshot = buffer.update(cx, |buffer, cx| {
        buffer.edit(
            [(Point::new(3, 0)..Point::new(3, 0), "ddd\neee\n")],
            None,
            cx,
        );
        buffer.snapshot(cx)
    });
    let (inlay_snapshot, inlay_edits) =
        inlay_map.sync(buffer_snapshot, subscription.consume().into_inner());
    let (fold_snapshot, fold_edits) = fold_map.read(inlay_snapshot, inlay_edits);
    let (tab_snapshot, tab_edits) = tab_map.sync(fold_snapshot, fold_edits, 4.try_into().unwrap());
    let (new_wrap_snapshot, _) = wrap_map.update(cx, |wrap_map, cx| {
        wrap_map.sync(tab_snapshot, tab_edits, cx)
    });
    let new_end = new_wrap_snapshot.max_point().row() + RowDelta(1);

    // An edit anchored exactly at the end of the old transforms, of the shape
    // the companion branch of `sync` can produce.
    let edits = Patch::new(vec![text::Edit {
        old: old_end..old_end,
        new: old_end..new_end,
    }]);

    let snapshot = block_map.read(new_wrap_snapshot, edits, None);
    assert_eq!(snapshot.snapshot.text(), "aaa\nbbb\nccc\nddd\neee\n");
}

fn init_test(cx: &mut gpui::App) {
    let settings = SettingsStore::test(cx);
    cx.set_global(settings);
    i18n::init(cx);
    theme_settings::init(theme::LoadThemes::JustBase, cx);
    assets::Assets.load_test_fonts(cx);
}

impl Block {
    fn as_custom(&self) -> Option<&CustomBlock> {
        match self {
            Block::Custom(block) => Some(block),
            _ => None,
        }
    }
}

impl BlockSnapshot {
    fn to_point(&self, point: BlockPoint, bias: Bias) -> Point {
        self.wrap_snapshot
            .to_point(self.to_wrap_point(point, bias), bias)
    }
}
