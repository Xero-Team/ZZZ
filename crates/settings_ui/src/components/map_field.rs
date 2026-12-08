use std::rc::Rc;

use gpui::{AnyElement, SharedString};
use i18n as app_i18n;
use ui::{Switch, ToggleState, Tooltip, prelude::*};

use super::SettingsInputField;

/// The value control a [`SettingsMapField`] renders for an entry.
///
/// Values that are not booleans are carried as text and parsed by the caller, so
/// the component never has to know about a setting's schema.
#[derive(Clone, Debug, PartialEq)]
pub enum MapFieldValue {
    Text(String),
    Switch(bool),
}

/// One row of a [`SettingsMapField`], already converted to the component's value
/// model.
#[derive(Clone, Debug, PartialEq)]
pub struct MapFieldRow {
    pub key: String,
    /// `None` renders the key alone, for set-valued settings.
    pub value: Option<MapFieldValue>,
}

impl MapFieldRow {
    pub fn new(key: impl Into<String>, value: Option<MapFieldValue>) -> Self {
        Self {
            key: key.into(),
            value,
        }
    }
}

/// An editable key/value collection: one row per entry with a remove button
/// beside it, plus a trailing input that appends the key the user confirms.
///
/// Rows are addressed by index, so the caller must hand them over in a stable
/// order — sort them by key rather than relying on a `HashMap`'s iteration order.
///
/// The value an appended key starts with is supplied by the caller, so the
/// component keeps no draft state and never writes a half-filled entry.
#[derive(IntoElement)]
pub struct SettingsMapField {
    /// Namespaces the ids of every input, so several maps on one page keep
    /// independent editors.
    id: SharedString,
    rows: Vec<MapFieldRow>,
    add_placeholder: SharedString,
    on_edit_key: Rc<dyn Fn(usize, String, &mut Window, &mut App)>,
    on_edit_value: Rc<dyn Fn(usize, MapFieldValue, &mut Window, &mut App)>,
    on_remove: Rc<dyn Fn(usize, &mut Window, &mut App)>,
    on_add: Rc<dyn Fn(String, &mut Window, &mut App)>,
}

impl SettingsMapField {
    pub fn new(id: impl Into<SharedString>, rows: Vec<MapFieldRow>) -> Self {
        Self {
            id: id.into(),
            rows,
            add_placeholder: SharedString::default(),
            on_edit_key: Rc::new(|_, _, _, _| {}),
            on_edit_value: Rc::new(|_, _, _, _| {}),
            on_remove: Rc::new(|_, _, _| {}),
            on_add: Rc::new(|_, _, _| {}),
        }
    }

    pub fn add_placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.add_placeholder = placeholder.into();
        self
    }

    pub fn on_edit_key(
        mut self,
        on_edit_key: impl Fn(usize, String, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_edit_key = Rc::new(on_edit_key);
        self
    }

    pub fn on_edit_value(
        mut self,
        on_edit_value: impl Fn(usize, MapFieldValue, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_edit_value = Rc::new(on_edit_value);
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

impl RenderOnce for SettingsMapField {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let remove_tooltip = SharedString::from(app_i18n::tr(
            cx,
            "settings_ui.map_field.tooltip.remove",
            "Remove",
        ));

        let mut rows: Vec<AnyElement> = Vec::with_capacity(self.rows.len() + 1);

        for (index, row) in self.rows.iter().enumerate() {
            // The id carries the row's key so an editor is never reused for a
            // different entry: removing one shifts its neighbours into new ids
            // instead of leaving their editor showing the removed key.
            let row_id = SharedString::from(format!("{}:{}:{}", self.id, index, row.key));
            let on_edit_key = self.on_edit_key.clone();
            let on_edit_value = self.on_edit_value.clone();
            let on_remove = self.on_remove.clone();
            let remove_tooltip = remove_tooltip.clone();

            let value_control: Option<AnyElement> = match &row.value {
                None => None,
                Some(MapFieldValue::Text(value)) => {
                    let on_edit_value = on_edit_value.clone();
                    Some(
                        div()
                            .flex_1()
                            .child(
                                SettingsInputField::new()
                                    .with_id(SharedString::from(format!("{}:value", row_id)))
                                    .with_initial_text(value.clone())
                                    .tab_index(0)
                                    .on_confirm(move |text, window, cx| {
                                        let text = text.unwrap_or_default();
                                        on_edit_value(index, MapFieldValue::Text(text), window, cx);
                                    }),
                            )
                            .into_any_element(),
                    )
                }
                Some(MapFieldValue::Switch(enabled)) => {
                    let on_edit_value = on_edit_value.clone();
                    let toggle_state = if *enabled {
                        ToggleState::Selected
                    } else {
                        ToggleState::Unselected
                    };
                    Some(
                        div()
                            .flex_1()
                            .child(
                                Switch::new(
                                    SharedString::from(format!("{}:value", row_id)),
                                    toggle_state,
                                )
                                .tab_index(0_isize)
                                .on_click(
                                    move |state, window, cx| {
                                        let enabled = *state == ToggleState::Selected;
                                        on_edit_value(
                                            index,
                                            MapFieldValue::Switch(enabled),
                                            window,
                                            cx,
                                        );
                                    },
                                ),
                            )
                            .into_any_element(),
                    )
                }
            };

            rows.push(
                h_flex()
                    .w_full()
                    .gap_1()
                    .child(
                        div().flex_1().child(
                            SettingsInputField::new()
                                .with_id(SharedString::from(format!("{}:key", row_id)))
                                .with_initial_text(row.key.clone())
                                .tab_index(0)
                                .on_confirm(move |text, window, cx| {
                                    let Some(key) = text else {
                                        return;
                                    };
                                    on_edit_key(index, key, window, cx);
                                }),
                        ),
                    )
                    .children(value_control)
                    .child(
                        IconButton::new(
                            SharedString::from(format!("{}:remove", row_id)),
                            IconName::Close,
                        )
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
                .with_id(SharedString::from(format!("{}:add", self.id)))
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
