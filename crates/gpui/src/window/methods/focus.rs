use super::*;

impl Window {
    /// Obtain the currently focused [`FocusHandle`]. If no elements are focused, returns `None`.
    pub fn focused(&self, cx: &App) -> Option<FocusHandle> {
        self.interaction.focused(cx)
    }

    /// While focus-lost listeners are being dispatched, returns the closest ancestor of the
    /// previously focused element that can still receive focus, making it a suitable target
    /// for focus restoration. Returns `None` at all other times, or when no such ancestor exists.
    pub fn focus_lost_restore_target(&self, cx: &App) -> Option<FocusHandle> {
        let (_leaf, ancestors) = self.interaction.focus_lost_path.split_last()?;
        ancestors.iter().rev().find_map(|id| {
            self.interaction
                .rendered_frame
                .dispatch_tree
                .focusable_node_id(*id)?;
            FocusHandle::for_id(*id, &cx.focus_handles)
        })
    }

    /// Move focus to the element associated with the given [`FocusHandle`].
    pub fn focus(&mut self, handle: &FocusHandle, cx: &mut App) {
        InteractionOwner::focus(self, handle, cx);
    }

    /// Remove focus from all elements within this context's window.
    pub fn blur(&mut self, cx: &mut App) {
        InteractionOwner::blur(self, cx);
    }

    /// Blur the window and don't allow anything in it to be focused again.
    pub fn disable_focus(&mut self, cx: &mut App) {
        InteractionOwner::disable_focus(self, cx);
    }

    /// Move focus to next tab stop.
    pub fn focus_next(&mut self, cx: &mut App) {
        InteractionOwner::focus_next(self, cx);
    }

    /// Move focus to previous tab stop.
    pub fn focus_prev(&mut self, cx: &mut App) {
        InteractionOwner::focus_prev(self, cx);
    }

    /// The innermost focus trap that contains the focused element, if any.
    ///
    /// Answers "is focus still inside this trap?" directly, which
    /// [`FocusHandle::contains_focused`] cannot do for every view: that one
    /// compares the focused node against the handle's node in the dispatch
    /// tree, so the answer also depends on where the trap root landed in the
    /// render.
    ///
    /// Test-only: production code moves focus and lets the trap constrain it
    /// rather than asking afterwards.
    #[cfg(any(test, feature = "test-support"))]
    pub fn active_focus_trap(&self, cx: &App) -> Option<FocusHandle> {
        let focused = self.focused(cx)?;
        let trap = self
            .interaction
            .rendered_frame
            .dispatch_tree
            .active_focus_trap(focused.id)?;
        FocusHandle::for_id(trap, &cx.focus_handles)
    }
}
