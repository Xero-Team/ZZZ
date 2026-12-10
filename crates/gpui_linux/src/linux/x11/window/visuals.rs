//! Picks the visuals a window can be created with.

use x11rb::{connection::Connection as _, protocol::xproto, xcb_ffi::XCBConnection};

#[derive(Copy, Clone, Debug)]
pub(crate) struct Visual {
    pub(crate) id: xproto::Visualid,
    pub(crate) colormap: u32,
    pub(crate) depth: u8,
}

pub(crate) struct VisualSet {
    pub(crate) inherit: Visual,
    pub(crate) opaque: Option<Visual>,
    pub(crate) transparent: Option<Visual>,
    pub(crate) root: u32,
    pub(crate) black_pixel: u32,
}

pub(crate) fn find_visuals(xcb: &XCBConnection, screen_index: usize) -> VisualSet {
    let screen = &xcb.setup().roots[screen_index];
    let mut set = VisualSet {
        inherit: Visual {
            id: screen.root_visual,
            colormap: screen.default_colormap,
            depth: screen.root_depth,
        },
        opaque: None,
        transparent: None,
        root: screen.root,
        black_pixel: screen.black_pixel,
    };

    for depth_info in &screen.allowed_depths {
        for visual_type in &depth_info.visuals {
            let visual = Visual {
                id: visual_type.visual_id,
                colormap: 0,
                depth: depth_info.depth,
            };
            log::debug!(
                "Visual id: {}, class: {:?}, depth: {}, bits_per_value: {}, masks: 0x{:x} 0x{:x} 0x{:x}",
                visual_type.visual_id,
                visual_type.class,
                depth_info.depth,
                visual_type.bits_per_rgb_value,
                visual_type.red_mask,
                visual_type.green_mask,
                visual_type.blue_mask,
            );

            if (
                visual_type.red_mask,
                visual_type.green_mask,
                visual_type.blue_mask,
            ) != (0xFF0000, 0xFF00, 0xFF)
            {
                continue;
            }
            let color_mask = visual_type.red_mask | visual_type.green_mask | visual_type.blue_mask;
            let alpha_mask = color_mask as usize ^ ((1usize << depth_info.depth) - 1);

            if alpha_mask == 0 {
                if set.opaque.is_none() {
                    set.opaque = Some(visual);
                }
            } else if set.transparent.is_none() {
                set.transparent = Some(visual);
            }
        }
    }

    set
}
