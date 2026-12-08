//! Application-wide notifications the platform sends to `App`.
//!
//! Each entry has the same shape: hold a weak handle, upgrade it when the
//! operating system reports the change, re-read the value from the platform,
//! and let subscribers observe it. They live here rather than inline in
//! [`App::new`](crate::App) so the list of OS signals the app reacts to is
//! readable in one place, and so adding one does not need a paragraph of
//! closure plumbing in the middle of app construction.

use std::rc::Rc;

use crate::{AppCell, Platform};

/// Registers the platform's application-wide notifications on `app`.
pub(crate) fn register(app: &Rc<AppCell>, platform: &dyn Platform) {
    platform.on_keyboard_layout_change(Box::new({
        let app = Rc::downgrade(app);
        move || {
            if let Some(app) = app.upgrade() {
                let cx = &mut app.borrow_mut();
                cx.keyboard_layout = cx.platform.keyboard_layout();
                cx.keyboard_mapper = cx.platform.keyboard_mapper();
                cx.keyboard_layout_observers
                    .clone()
                    .retain(&(), move |callback| (callback)(cx));
            }
        }
    }));

    platform.on_thermal_state_change(Box::new({
        let app = Rc::downgrade(app);
        move || {
            if let Some(app) = app.upgrade() {
                let cx = &mut app.borrow_mut();
                cx.thermal_state_observers
                    .clone()
                    .retain(&(), move |callback| (callback)(cx));
            }
        }
    }));

    platform.on_system_wake(Box::new({
        let app = Rc::downgrade(app);
        move || {
            if let Some(app) = app.upgrade() {
                let cx = &mut app.borrow_mut();
                cx.system_wake_observers
                    .clone()
                    .retain(&(), move |callback| (callback)(cx));
            }
        }
    }));

    platform.on_quit(Box::new({
        let app = Rc::downgrade(app);
        move || {
            if let Some(app) = app.upgrade() {
                app.borrow_mut().shutdown();
            }
        }
    }));

    platform.on_accessibility_settings_changed(Box::new({
        let app = Rc::downgrade(app);
        move || {
            if let Some(app) = app.upgrade() {
                let cx = &mut app.borrow_mut();
                let settings = cx.platform.accessibility_settings();
                cx.accessibility_settings = settings;
                // The flag is what the render paths already consult; feeding it
                // from the platform keeps a single source of truth for "should
                // this animate?" and refreshes the windows when it flips.
                cx.set_reduce_motion(settings.reduce_motion);
            }
        }
    }));
}
