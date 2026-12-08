use std::rc::Rc;

use gpui::{AnyElement, ElementId, SharedString};
use i18n as app_i18n;
use ui::{Tooltip, prelude::*};

use super::SettingsInputField;

/// One editable entry of a [`SettingsListField`].
///
/// The id keeps the entry's input bound to the same editor across re-renders, so
/// typing is not interrupted when the list is written back to the settings file.
pub struct ListFieldEntry {
    pub id: ElementId,
    pub value: String,
}

impl ListFieldEntry {
    pub fn new(id: impl Into<ElementId>, value: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
        }
    }
}

/// An editable list of strings: one input per entry with a remove button beside
/// it, and a trailing input that appends what the user confirms.
///
/// Clearing an entry's input removes it, which keeps an accidentally emptied
/// entry from being written into the settings file as an empty string.
#[derive(IntoElement)]
pub struct SettingsListField {
    /// Namespaces the ids of every input, so several lists on one page keep
    /// independent editors.
    id: SharedString,
    entries: Vec<ListFieldEntry>,
    add_placeholder: SharedString,
    on_edit: Rc<dyn Fn(usize, String, &mut Window, &mut App)>,
    on_remove: Rc<dyn Fn(usize, &mut Window, &mut App)>,
    on_add: Rc<dyn Fn(String, &mut Window, &mut App)>,
}

impl SettingsListField {
    pub fn new(id: impl Into<SharedString>, entries: Vec<ListFieldEntry>) -> Self {
        Self {
            id: id.into(),
            entries,
            add_placeholder: SharedString::default(),
            on_edit: Rc::new(|_, _, _, _| {}),
            on_remove: Rc::new(|_, _, _| {}),
            on_add: Rc::new(|_, _, _| {}),
        }
    }

    pub fn add_placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.add_placeholder = placeholder.into();
        self
    }

    pub fn on_edit(
        mut self,
        on_edit: impl Fn(usize, String, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_edit = Rc::new(on_edit);
        self
    }

    pub fn on_remove(mut self, on_remove: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_remove = Rc::new(on_remove);
        self
    }

    pub fn on_add(mut self, on_add: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        self.on_add = Rc::new(on_add);
        self
    }
}

impl RenderOnce for SettingsListField {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let remove_tooltip = SharedString::from(app_i18n::tr(
            cx,
            "settings_ui.list_field.tooltip.remove",
            "Remove",
        ));

        let mut rows: Vec<AnyElement> = Vec::with_capacity(self.entries.len() + 1);

        for (index, entry) in self.entries.into_iter().enumerate() {
            let on_edit = self.on_edit.clone();
            let on_remove = self.on_remove.clone();
            let remove_on_clear = self.on_remove.clone();
            let remove_tooltip = remove_tooltip.clone();
            let id = entry.id;

            rows.push(
                h_flex()
                    .w_full()
                    .gap_1()
                    .child(
                        div().flex_1().child(
                            SettingsInputField::new()
                                .with_id(id.clone())
                                .with_initial_text(entry.value)
                                .tab_index(0)
                                .on_confirm(move |text, window, cx| match text {
                                    Some(text) => on_edit(index, text, window, cx),
                                    None => remove_on_clear(index, window, cx),
                                }),
                        ),
                    )
                    .child(
                        IconButton::new((id, "remove-entry"), IconName::Close)
                            .icon_size(IconSize::Small)
                            .icon_color(Color::Muted)
                            .tooltip(Tooltip::text(remove_tooltip))
                            .on_click(move |_, window, cx| on_remove(index, window, cx)),
                    )
                    .into_any_element(),
            );
        }

        let on_add = self.on_add.clone();
        rows.push(
            SettingsInputField::new()
                .with_id(format!("{}:add", self.id))
                .with_placeholder(self.add_placeholder)
                .clear_on_confirm(true)
                .tab_index(0)
                .on_confirm(move |text, window, cx| {
                    if let Some(text) = text {
                        on_add(text, window, cx);
                    }
                })
                .into_any_element(),
        );

        v_flex().w_full().gap_1().children(rows)
    }
}
