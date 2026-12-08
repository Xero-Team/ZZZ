use crate::{AccessibilitySettings, App};

impl App {
    /// Returns what the platform last reported for the operating system's
    /// accessibility preferences.
    ///
    /// The value is re-read from the platform whenever the operating system
    /// reports a change, so it is safe to consult during layout.
    pub fn accessibility_settings(&self) -> AccessibilitySettings {
        self.accessibility_settings
    }

    /// Returns whether non-essential animations (e.g. loading spinners) should
    /// be rendered in a static state instead of animating.
    pub fn reduce_motion(&self) -> bool {
        self.reduce_motion
    }

    /// Sets whether non-essential animations (e.g. loading spinners) should be
    /// rendered in a static state instead of animating.
    pub fn set_reduce_motion(&mut self, reduce_motion: bool) {
        if self.reduce_motion != reduce_motion {
            self.reduce_motion = reduce_motion;
            self.refresh_windows();
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{AccessibilitySettings, TestApp};

    // The test platform reports no preference unless a test installs one, so
    // the default assertion also pins that a backend staying silent never turns
    // animations off.
    #[test]
    fn platform_preferences_seed_the_app() {
        let app = TestApp::new();
        app.read(|cx| {
            assert_eq!(
                cx.accessibility_settings(),
                AccessibilitySettings::default()
            );
            assert!(!cx.reduce_motion());
        });

        let app = TestApp::with_accessibility_settings(AccessibilitySettings {
            reduce_motion: true,
        });
        app.read(|cx| {
            assert_eq!(
                cx.accessibility_settings(),
                AccessibilitySettings {
                    reduce_motion: true
                }
            );
            assert!(cx.reduce_motion());
        });
    }

    #[test]
    fn platform_preference_changes_reach_the_app() {
        let mut app = TestApp::new();
        app.read(|cx| assert!(!cx.reduce_motion()));

        app.platform()
            .set_accessibility_settings(AccessibilitySettings {
                reduce_motion: true,
            });
        app.read(|cx| {
            assert_eq!(
                cx.accessibility_settings(),
                AccessibilitySettings {
                    reduce_motion: true
                }
            );
            assert!(cx.reduce_motion());
        });

        app.platform()
            .set_accessibility_settings(AccessibilitySettings {
                reduce_motion: false,
            });
        app.read(|cx| {
            assert_eq!(
                cx.accessibility_settings(),
                AccessibilitySettings::default()
            );
            assert!(!cx.reduce_motion());
        });
    }
}
