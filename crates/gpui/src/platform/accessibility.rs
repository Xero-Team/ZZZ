//! The accessibility surface a platform backend implements or reports.
//!
//! The semantic tree builder lives in [`crate::accessibility`]; this module
//! holds the platform-side half: the payload a completed frame submits, the
//! callbacks a native adapter receives, the bridge trait every window backend
//! implements, and the operating-system preferences that steer motion.
//!
//! The types are re-exported from [`crate::platform`], so their public paths
//! did not move when this module was filed out of a file that had outgrown its
//! ceiling.

use anyhow::Result;

/// The operating system's accessibility preferences that affect motion.
///
/// Backends report the values the system currently advertises; a backend that
/// cannot read a preference reports the [`Default`] value and leaves
/// [`PlatformCapabilities::accessibility_settings`](crate::PlatformCapabilities)
/// unset, so "cannot read" never looks like "the user asked for motion".
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AccessibilitySettings {
    /// Whether the user asked the system to reduce or disable animation.
    ///
    /// Maps to macOS's "Reduce motion", Windows' "Animation effects", the
    /// `org.freedesktop.appearance` `reduced-motion` portal setting, and
    /// `prefers-reduced-motion: reduce` on the web.
    pub reduce_motion: bool,
}

/// Backend-neutral accessibility payload submitted with a completed frame.
#[derive(Clone, Debug, Default)]
pub struct AccessibilityUpdate {
    #[cfg(feature = "accessibility")]
    semantic_snapshot: Option<crate::accessibility::SemanticSnapshot>,
}

impl AccessibilityUpdate {
    /// Wraps a complete semantic snapshot for submission to a native adapter.
    #[cfg(feature = "accessibility")]
    pub fn from_semantic_snapshot(snapshot: crate::accessibility::SemanticSnapshot) -> Self {
        Self {
            semantic_snapshot: Some(snapshot),
        }
    }

    /// Returns whether this frame contains no semantic update.
    pub fn is_empty(&self) -> bool {
        #[cfg(feature = "accessibility")]
        {
            self.semantic_snapshot.is_none()
        }

        #[cfg(not(feature = "accessibility"))]
        {
            true
        }
    }

    /// Returns the semantic snapshot when accessibility support is compiled in.
    #[cfg(feature = "accessibility")]
    pub fn semantic_snapshot(&self) -> Option<&crate::accessibility::SemanticSnapshot> {
        self.semantic_snapshot.as_ref()
    }

    /// Consumes the update and returns its complete semantic snapshot.
    #[cfg(feature = "accessibility")]
    pub fn into_semantic_snapshot(self) -> Option<crate::accessibility::SemanticSnapshot> {
        self.semantic_snapshot
    }
}

/// Callbacks used by a native accessibility adapter.
#[cfg(feature = "accessibility")]
pub struct AccessibilityCallbacks {
    /// Requests an initial complete tree when assistive technology activates.
    pub activation: Box<dyn Fn() -> Option<accesskit::TreeUpdate> + Send + 'static>,
    /// Routes a native accessibility action back to the foreground window.
    pub action: Box<dyn Fn(accesskit::ActionRequest) + Send + 'static>,
    /// Notifies GPUI when assistive technology deactivates.
    pub deactivation: Box<dyn Fn() + Send + 'static>,
}

/// Native accessibility adapter for completed semantic frame updates.
#[expect(
    missing_docs,
    reason = "the module documents this bridge as a whole; per-method docs would repeat the callbacks it receives"
)]
pub trait AccessibilityBridge {
    #[cfg(feature = "accessibility")]
    fn initialize_accessibility(&mut self, _callbacks: AccessibilityCallbacks) -> Result<()> {
        anyhow::bail!("accessibility adapter is unsupported by this platform window")
    }

    fn update_accessibility(&mut self, update: AccessibilityUpdate) -> Result<()> {
        if update.is_empty() {
            Ok(())
        } else {
            anyhow::bail!("accessibility adapter is unsupported by this platform window")
        }
    }

    fn update_accessibility_window_bounds(&mut self) -> Result<()> {
        anyhow::bail!("accessibility window bounds are unsupported by this platform window")
    }
}
