use super::*;

impl InteractionOwner {
    pub(crate) fn focus_next(window: &mut Window, cx: &mut App) {
        Self::focus_adjacent(window, cx, false);
    }

    pub(crate) fn focus_prev(window: &mut Window, cx: &mut App) {
        Self::focus_adjacent(window, cx, true);
    }

    /// Moves focus to the next tab stop, honouring the innermost focus trap.
    ///
    /// Without a trap this is one `TabStopMap::next` / `prev`, exactly as before.
    /// With one, the search keeps advancing until it finds a candidate the trap
    /// contains. Containment is checked *before* deciding that a repeat means the
    /// search is done, because a trap holding a single tab stop returns that same
    /// handle from `next`: treating the repeat as exhaustion would push focus out
    /// to the container, which is a visible jump.
    ///
    /// `TabStopMap` cannot enumerate "the tab stops inside this container" — its
    /// groups only reorder the global list — so the candidates have to be walked
    /// one step at a time, re-borrowing the map for each step.
    fn focus_adjacent(window: &mut Window, cx: &mut App, backwards: bool) {
        if !window.interaction.focus_enabled {
            return;
        }

        let focused = window.interaction.focus;
        let trap = focused.and_then(|focused| {
            window
                .interaction
                .rendered_frame
                .dispatch_tree
                .active_focus_trap(focused)
        });

        let Some(trap) = trap else {
            if let Some(handle) = Self::adjacent_tab_stop(window, focused.as_ref(), backwards) {
                Self::focus(window, &handle, cx);
            }
            return;
        };

        let Some(first) = Self::adjacent_tab_stop(window, focused.as_ref(), backwards) else {
            Self::focus_trap_container(window, trap, cx);
            return;
        };

        let mut candidate = first.clone();
        loop {
            if trap.contains(candidate.id, window) {
                Self::focus(window, &candidate, cx);
                return;
            }
            let Some(next) = Self::adjacent_tab_stop(window, Some(&candidate.id), backwards) else {
                break;
            };
            if next.id == first.id {
                break;
            }
            candidate = next;
        }

        Self::focus_trap_container(window, trap, cx);
    }

    fn adjacent_tab_stop(
        window: &mut Window,
        from: Option<&FocusId>,
        backwards: bool,
    ) -> Option<FocusHandle> {
        let tab_stops = &mut window.interaction.rendered_frame.tab_stops;
        if backwards {
            tab_stops.prev(from)
        } else {
            tab_stops.next(from)
        }
    }

    /// Focuses the trap itself, which is what a trap with no tab stops inside it
    /// resorts to.
    fn focus_trap_container(window: &mut Window, trap: FocusId, cx: &mut App) {
        if let Some(handle) = FocusHandle::for_id(trap, &cx.focus_handles) {
            Self::focus(window, &handle, cx);
        }
    }
}
