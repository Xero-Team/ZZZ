//! Renderers for setting field types that a single stock control cannot express.
//!
//! `init_renderers` registers each of these for one concrete field type, the same
//! way it registers the stock controls. Everything they build lives in
//! [`crate::components`].

use collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyElement, App, Context, ReadGlobal as _, SharedString, Window};
use i18n as app_i18n;
use settings::{SettingsContent, SettingsStore};
use strum::{VariantArray, VariantNames};
use ui::{Switch, ToggleState, Tooltip, prelude::*};
use util::ResultExt as _;

use crate::components::{
    EnumVariantDropdown, ListFieldEntry, MapFieldRow, MapFieldValue, NumberField, NumberFieldMode,
    SettingsInputField, SettingsListField, SettingsMapField,
};
use crate::{
    SettingField, SettingsFieldMetadata, SettingsUiFile, SettingsWindow, update_settings_file,
};

/// The value a setting currently resolves to, in the file being edited.
fn current_value<'a, T>(
    file: &SettingsUiFile,
    field: &SettingField<T>,
    cx: &'a App,
) -> Option<&'a T> {
    SettingsStore::global(cx)
        .get_value_from_file(file.to_settings(), field.pick)
        .1
}

fn write_value<T: Send + 'static>(
    field: SettingField<T>,
    file: SettingsUiFile,
    window: &mut Window,
    cx: &mut App,
    value: Option<T>,
) {
    update_settings_file(file, field.json_path, window, cx, move |settings, app| {
        (field.write)(settings, value, app);
    })
    .log_err(); // todo(settings_ui) don't log err
}

/// The control for a setting that has no inline editor: a button that opens the
/// settings file the row belongs to.
///
/// This is the fallback for a field type without a registered renderer, and the
/// control for the few rows that only exist in `settings.json` — see
/// `render_whole_settings_content`.
pub(crate) fn edit_in_settings_json_button(cx: &mut Context<SettingsWindow>) -> AnyElement {
    let label = app_i18n::tr(
        cx,
        "settings_ui.common.button.edit_in_settings_json",
        "Edit in settings.json",
    );

    Button::new("open-in-settings-file", label.clone())
        .style(ButtonStyle::Outlined)
        .size(ButtonSize::Medium)
        .tab_index(0_isize)
        .tooltip(Tooltip::text(label))
        .on_click(cx.listener(|this, _, window, cx| {
            this.open_current_settings_file(window, cx);
        }))
        .into_any_element()
}

/// A row whose value is the settings file itself (`settings_profiles`), so there
/// is nothing to edit in place; the button opens the file where it is declared.
pub(crate) fn render_whole_settings_content(
    settings_window: &SettingsWindow,
    item: &crate::SettingItem,
    _field: SettingField<SettingsContent>,
    file: SettingsUiFile,
    _metadata: Option<&SettingsFieldMetadata>,
    sub_field: bool,
    _window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> gpui::Stateful<gpui::Div> {
    crate::render_settings_item(
        settings_window,
        item,
        file,
        edit_in_settings_json_button(cx),
        sub_field,
        cx,
    )
}

/// How a setting type round-trips through the list editor.
pub(crate) trait EditableList: Default + Sized + 'static {
    fn to_entries(&self) -> Vec<String>;

    /// `None` drops the edit, which is how an entry that does not parse keeps the
    /// previous value instead of being written back.
    fn from_entries(entries: Vec<String>) -> Option<Self>;

    /// Placeholder for the trailing input that appends an entry.
    fn add_placeholder(cx: &App) -> SharedString {
        app_i18n::tr(cx, "settings_ui.list_field.add_entry", "Add entry").into()
    }
}

impl EditableList for Vec<String> {
    fn to_entries(&self) -> Vec<String> {
        self.clone()
    }

    fn from_entries(entries: Vec<String>) -> Option<Self> {
        Some(entries)
    }
}

impl EditableList for settings::ExtendingVec<String> {
    fn to_entries(&self) -> Vec<String> {
        self.0.clone()
    }

    fn from_entries(entries: Vec<String>) -> Option<Self> {
        Some(Self(entries))
    }
}

impl EditableList for settings::SplicingVec {
    fn to_entries(&self) -> Vec<String> {
        self.0.clone()
    }

    fn from_entries(entries: Vec<String>) -> Option<Self> {
        Some(Self(entries))
    }

    fn add_placeholder(cx: &App) -> SharedString {
        app_i18n::tr(
            cx,
            "settings_ui.list_field.add_entry_or_inherit",
            "Add entry, or \"...\" to inherit",
        )
        .into()
    }
}

impl EditableList for Vec<usize> {
    fn to_entries(&self) -> Vec<String> {
        self.iter().map(|entry| entry.to_string()).collect()
    }

    fn from_entries(entries: Vec<String>) -> Option<Self> {
        entries
            .into_iter()
            .map(|entry| entry.trim().parse().ok())
            .collect()
    }

    fn add_placeholder(cx: &App) -> SharedString {
        app_i18n::tr(cx, "settings_ui.list_field.add_column", "Add column").into()
    }
}

impl EditableList for Vec<settings::FontFamilyName> {
    fn to_entries(&self) -> Vec<String> {
        self.iter().map(|entry| entry.0.to_string()).collect()
    }

    fn from_entries(entries: Vec<String>) -> Option<Self> {
        Some(
            entries
                .into_iter()
                .map(settings::FontFamilyName::from)
                .collect(),
        )
    }

    fn add_placeholder(cx: &App) -> SharedString {
        app_i18n::tr(
            cx,
            "settings_ui.list_field.add_font_family",
            "Add font family",
        )
        .into()
    }
}

impl EditableList for settings::FormatterList {
    fn to_entries(&self) -> Vec<String> {
        self.as_ref()
            .iter()
            .map(|formatter| serde_json::to_string(formatter).unwrap_or_default())
            .collect()
    }

    fn from_entries(entries: Vec<String>) -> Option<Self> {
        let mut formatters = Vec::with_capacity(entries.len());
        for entry in entries {
            formatters.push(serde_json::from_str(&entry).ok()?);
        }
        match formatters.len() {
            0 => Some(Self::Vec(Vec::new())),
            1 => Some(Self::Single(
                formatters.into_iter().next().expect("checked the length"),
            )),
            _ => Some(Self::Vec(formatters)),
        }
    }

    fn add_placeholder(cx: &App) -> SharedString {
        app_i18n::tr(
            cx,
            "settings_ui.list_field.add_formatter",
            "Add formatter, e.g. \"prettier\"",
        )
        .into()
    }
}

/// Render an editable list of entries, backed by a settings type that converts
/// to and from plain strings.
pub(crate) fn render_list<T: EditableList + Clone + Send + Sync>(
    field: SettingField<T>,
    file: SettingsUiFile,
    _metadata: Option<&SettingsFieldMetadata>,
    _window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let list_id = SharedString::from(field.json_path.unwrap_or("settings-list"));
    let current = current_value(&file, &field, cx)
        .cloned()
        .unwrap_or_default();

    let commit = edit_commit::<T>(field, file);
    let entries = current
        .to_entries()
        .into_iter()
        .enumerate()
        .map(|(index, value)| {
            // The id carries the entry's value so an editor is never reused for a
            // different entry: removing one shifts its neighbours into new ids
            // instead of leaving their editor showing the removed text.
            ListFieldEntry::new(
                SharedString::from(format!("{list_id}:{index}:{value}")),
                value,
            )
        })
        .collect();

    SettingsListField::new(list_id, entries)
        .add_placeholder(T::add_placeholder(cx))
        .on_edit({
            let current = current.clone();
            let commit = commit.clone();
            move |index, text, window, cx| {
                let mut entries = current.to_entries();
                let Some(entry) = entries.get_mut(index) else {
                    return;
                };
                if *entry == text {
                    return;
                }
                *entry = text;
                commit(entries, window, cx);
            }
        })
        .on_remove({
            let current = current.clone();
            let commit = commit.clone();
            move |index, window, cx| {
                let mut entries = current.to_entries();
                if index >= entries.len() {
                    return;
                }
                entries.remove(index);
                commit(entries, window, cx);
            }
        })
        .on_add(move |text, window, cx| {
            let mut entries = current.to_entries();
            entries.push(text);
            commit(entries, window, cx);
        })
        .into_any_element()
}

fn edit_commit<T: EditableList + Send>(
    field: SettingField<T>,
    file: SettingsUiFile,
) -> Rc<dyn Fn(Vec<String>, &mut Window, &mut App)> {
    Rc::new(move |entries, window, cx| {
        let Some(value) = T::from_entries(entries) else {
            return;
        };
        write_value(field, file.clone(), window, cx, Some(value));
    })
}

/// How a setting type round-trips through the key/value editor.
///
/// Rows must come out of [`EditableMap::to_rows`] in a stable order, because the
/// editor addresses them by index; every implementation sorts by key.
pub(crate) trait EditableMap: Default + Sized + 'static {
    fn to_rows(&self) -> Vec<MapFieldRow>;

    /// `None` drops the edit, which is how a value that does not parse keeps the
    /// previous one instead of being written back.
    fn from_rows(rows: Vec<MapFieldRow>) -> Option<Self>;

    /// The value a key gets when it is first added. `None` for set-valued
    /// settings, which carry keys only.
    fn new_value() -> Option<MapFieldValue>;

    fn add_placeholder(cx: &App) -> SharedString {
        app_i18n::tr(cx, "settings_ui.map_field.add_key", "Add key").into()
    }
}

fn sorted_rows(rows: impl IntoIterator<Item = MapFieldRow>) -> Vec<MapFieldRow> {
    let mut rows: Vec<MapFieldRow> = rows.into_iter().collect();
    rows.sort_by(|left, right| left.key.cmp(&right.key));
    rows
}

/// Rows whose key was cleared are dropped, so emptying a key removes the entry
/// the same way emptying a list entry removes it.
fn keyed_rows<T, U>(
    rows: Vec<MapFieldRow>,
    mut convert: impl FnMut(&MapFieldRow) -> Option<(T, U)>,
) -> Option<Vec<(T, U)>>
where
    T: std::hash::Hash + Eq + From<String>,
{
    let mut entries = Vec::with_capacity(rows.len());
    for row in rows {
        if row.key.trim().is_empty() {
            continue;
        }
        entries.push(convert(&row)?);
    }
    Some(entries)
}

impl EditableMap for HashMap<String, String> {
    fn new_value() -> Option<MapFieldValue> {
        Some(MapFieldValue::Text(String::new()))
    }

    fn to_rows(&self) -> Vec<MapFieldRow> {
        sorted_rows(
            self.iter().map(|(key, value)| {
                MapFieldRow::new(key, Some(MapFieldValue::Text(value.clone())))
            }),
        )
    }

    fn from_rows(rows: Vec<MapFieldRow>) -> Option<Self> {
        keyed_rows(rows, |row| match &row.value {
            Some(MapFieldValue::Text(value)) => Some((row.key.clone(), value.clone())),
            _ => None,
        })
        .map(|entries| entries.into_iter().collect())
    }
}

impl EditableMap for HashMap<String, Arc<str>> {
    fn new_value() -> Option<MapFieldValue> {
        Some(MapFieldValue::Text(String::new()))
    }

    fn to_rows(&self) -> Vec<MapFieldRow> {
        sorted_rows(self.iter().map(|(key, value)| {
            MapFieldRow::new(key, Some(MapFieldValue::Text(value.to_string())))
        }))
    }

    fn from_rows(rows: Vec<MapFieldRow>) -> Option<Self> {
        keyed_rows(rows, |row| match &row.value {
            Some(MapFieldValue::Text(value)) => Some((row.key.clone(), Arc::from(value.as_str()))),
            _ => None,
        })
        .map(|entries| entries.into_iter().collect())
    }
}

impl EditableMap for HashMap<String, bool> {
    fn new_value() -> Option<MapFieldValue> {
        Some(MapFieldValue::Switch(false))
    }

    fn to_rows(&self) -> Vec<MapFieldRow> {
        sorted_rows(
            self.iter()
                .map(|(key, value)| MapFieldRow::new(key, Some(MapFieldValue::Switch(*value)))),
        )
    }

    fn from_rows(rows: Vec<MapFieldRow>) -> Option<Self> {
        keyed_rows(rows, |row| match &row.value {
            Some(MapFieldValue::Switch(value)) => Some((row.key.clone(), *value)),
            _ => None,
        })
        .map(|entries| entries.into_iter().collect())
    }
}

impl EditableMap for HashMap<String, serde_json::Value> {
    fn new_value() -> Option<MapFieldValue> {
        Some(MapFieldValue::Text("null".to_owned()))
    }

    fn to_rows(&self) -> Vec<MapFieldRow> {
        sorted_rows(self.iter().map(|(key, value)| {
            MapFieldRow::new(
                key,
                Some(MapFieldValue::Text(
                    serde_json::to_string(value).unwrap_or_default(),
                )),
            )
        }))
    }

    fn from_rows(rows: Vec<MapFieldRow>) -> Option<Self> {
        keyed_rows(rows, |row| match &row.value {
            Some(MapFieldValue::Text(value)) => {
                Some((row.key.clone(), serde_json::from_str(value).ok()?))
            }
            _ => None,
        })
        .map(|entries| entries.into_iter().collect())
    }

    fn add_placeholder(cx: &App) -> SharedString {
        app_i18n::tr(cx, "settings_ui.map_field.add_variable", "Add variable").into()
    }
}

impl EditableMap for HashMap<Arc<str>, settings::ExtendingSet<String>> {
    fn new_value() -> Option<MapFieldValue> {
        Some(MapFieldValue::Text(String::new()))
    }

    fn to_rows(&self) -> Vec<MapFieldRow> {
        sorted_rows(self.iter().map(|(key, value)| {
            MapFieldRow::new(
                key.to_string(),
                Some(MapFieldValue::Text(
                    value.0.iter().cloned().collect::<Vec<_>>().join(", "),
                )),
            )
        }))
    }

    fn from_rows(rows: Vec<MapFieldRow>) -> Option<Self> {
        keyed_rows(rows, |row| match &row.value {
            Some(MapFieldValue::Text(value)) => {
                let extensions = value
                    .split(',')
                    .map(str::trim)
                    .filter(|extension| !extension.is_empty())
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                Some((
                    Arc::from(row.key.as_str()),
                    settings::ExtendingSet::from(extensions),
                ))
            }
            _ => None,
        })
        .map(|entries| entries.into_iter().collect())
    }

    fn add_placeholder(cx: &App) -> SharedString {
        app_i18n::tr(cx, "settings_ui.map_field.add_language", "Add language").into()
    }
}

impl EditableMap for HashSet<String> {
    fn new_value() -> Option<MapFieldValue> {
        None
    }

    fn to_rows(&self) -> Vec<MapFieldRow> {
        sorted_rows(self.iter().map(|key| MapFieldRow::new(key, None)))
    }

    fn from_rows(rows: Vec<MapFieldRow>) -> Option<Self> {
        Some(
            rows.into_iter()
                .map(|row| row.key)
                .filter(|key| !key.trim().is_empty())
                .collect(),
        )
    }
}

impl EditableMap for settings::FontFeaturesContent {
    fn new_value() -> Option<MapFieldValue> {
        Some(MapFieldValue::Text("0".to_owned()))
    }

    fn to_rows(&self) -> Vec<MapFieldRow> {
        sorted_rows(self.0.iter().map(|(tag, value)| {
            MapFieldRow::new(tag, Some(MapFieldValue::Text(value.to_string())))
        }))
    }

    fn from_rows(rows: Vec<MapFieldRow>) -> Option<Self> {
        keyed_rows(rows, |row| match &row.value {
            Some(MapFieldValue::Text(value)) => Some((row.key.clone(), value.trim().parse().ok()?)),
            _ => None,
        })
        .map(|entries| settings::FontFeaturesContent(entries.into_iter().collect()))
    }

    fn add_placeholder(cx: &App) -> SharedString {
        app_i18n::tr(
            cx,
            "settings_ui.map_field.add_feature_tag",
            "Add feature tag",
        )
        .into()
    }
}

/// Render an editable key/value collection, backed by a settings type that
/// converts to and from rows.
pub(crate) fn render_map<T: EditableMap + Clone + Send + Sync>(
    field: SettingField<T>,
    file: SettingsUiFile,
    _metadata: Option<&SettingsFieldMetadata>,
    _window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let map_id = SharedString::from(field.json_path.unwrap_or("settings-map"));
    let current = current_value(&file, &field, cx)
        .cloned()
        .unwrap_or_default();

    let commit = Rc::new(
        move |rows: Vec<MapFieldRow>, window: &mut Window, cx: &mut App| {
            let Some(value) = T::from_rows(rows) else {
                return;
            };
            write_value(field, file.clone(), window, cx, Some(value));
        },
    );

    SettingsMapField::new(map_id, current.to_rows())
        .add_placeholder(T::add_placeholder(cx))
        .on_edit_key({
            let current = current.clone();
            let commit = commit.clone();
            move |index, key, window, cx| {
                let mut rows = current.to_rows();
                let Some(row) = rows.get_mut(index) else {
                    return;
                };
                if row.key == key {
                    return;
                }
                row.key = key;
                commit(rows, window, cx);
            }
        })
        .on_edit_value({
            let current = current.clone();
            let commit = commit.clone();
            move |index, value, window, cx| {
                let mut rows = current.to_rows();
                let Some(row) = rows.get_mut(index) else {
                    return;
                };
                if row.value.as_ref() == Some(&value) {
                    return;
                }
                row.value = Some(value);
                commit(rows, window, cx);
            }
        })
        .on_remove({
            let current = current.clone();
            let commit = commit.clone();
            move |index, window, cx| {
                let mut rows = current.to_rows();
                if index >= rows.len() {
                    return;
                }
                rows.remove(index);
                commit(rows, window, cx);
            }
        })
        .on_add(move |key, window, cx| {
            let mut rows = current.to_rows();
            rows.push(MapFieldRow::new(key, T::new_value()));
            commit(rows, window, cx);
        })
        .into_any_element()
}

/// A single character, such as a whitespace indicator. Input that is not exactly
/// one character is ignored rather than truncated.
pub(crate) fn render_char(
    field: SettingField<char>,
    file: SettingsUiFile,
    _metadata: Option<&SettingsFieldMetadata>,
    _window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let current = current_value(&file, &field, cx).copied();

    SettingsInputField::new()
        .tab_index(0)
        .when_some(current, |input, character| {
            input.with_initial_text(character.to_string())
        })
        .on_confirm(move |text, window, cx| {
            let Some(character) = text.as_deref().and_then(single_char) else {
                return;
            };
            write_value(field, file.clone(), window, cx, Some(character));
        })
        .into_any_element()
}

fn single_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let character = chars.next()?;
    chars.next().is_none().then_some(character)
}

/// The three ways a terminal line height can be chosen.
#[derive(Clone, Copy, PartialEq, Eq, strum::VariantArray, strum::VariantNames)]
enum TerminalLineHeightMode {
    Comfortable,
    Standard,
    Custom,
}

/// A fixed set of choices plus the value the custom choice carries, for settings
/// whose enum has a payload variant.
pub(crate) fn render_terminal_line_height(
    field: SettingField<settings::TerminalLineHeight>,
    file: SettingsUiFile,
    _metadata: Option<&SettingsFieldMetadata>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let current = current_value(&file, &field, cx)
        .cloned()
        .unwrap_or_default();

    let mode = match current {
        settings::TerminalLineHeight::Comfortable => TerminalLineHeightMode::Comfortable,
        settings::TerminalLineHeight::Standard => TerminalLineHeightMode::Standard,
        settings::TerminalLineHeight::Custom(_) => TerminalLineHeightMode::Custom,
    };
    let custom_line_height = match current {
        settings::TerminalLineHeight::Custom(line_height) => line_height,
        _ => settings::TerminalLineHeight::Comfortable.value(),
    };

    let mut controls = vec![
        EnumVariantDropdown::new(
            "terminal-line-height-mode",
            mode,
            <TerminalLineHeightMode as VariantArray>::VARIANTS,
            <TerminalLineHeightMode as VariantNames>::VARIANTS,
            {
                let file = file.clone();
                move |mode, window, cx| {
                    let value = match mode {
                        TerminalLineHeightMode::Comfortable => {
                            settings::TerminalLineHeight::Comfortable
                        }
                        TerminalLineHeightMode::Standard => settings::TerminalLineHeight::Standard,
                        TerminalLineHeightMode::Custom => {
                            settings::TerminalLineHeight::Custom(custom_line_height)
                        }
                    };
                    write_value(field, file.clone(), window, cx, Some(value));
                }
            },
        )
        .tab_index(0)
        .into_any_element(),
    ];

    if let settings::TerminalLineHeight::Custom(line_height) = current {
        controls.push(
            NumberField::new("terminal-line-height", line_height, window, cx)
                .mode(NumberFieldMode::Edit, cx)
                .tab_index(0_isize)
                .on_change(move |value, window, cx| {
                    write_value(
                        field,
                        file.clone(),
                        window,
                        cx,
                        Some(settings::TerminalLineHeight::Custom(*value)),
                    );
                })
                .into_any_element(),
        );
    }

    h_flex().gap_2().children(controls).into_any_element()
}

/// The three ways the project panel's path tooltip delay can be chosen.
#[derive(Clone, Copy, PartialEq, Eq, strum::VariantArray, strum::VariantNames)]
enum TooltipDelayMode {
    Default,
    Custom,
    Disabled,
}

/// The delay a custom tooltip delay starts at, matching the documented default.
const DEFAULT_TOOLTIP_DELAY_MS: u64 = 1500;

pub(crate) fn render_tooltip_delay(
    field: SettingField<settings::ProjectPanelTitleTooltipDelay>,
    file: SettingsUiFile,
    _metadata: Option<&SettingsFieldMetadata>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let current = current_value(&file, &field, cx)
        .copied()
        .unwrap_or_default();

    let mode = match current {
        settings::ProjectPanelTitleTooltipDelay::Default => TooltipDelayMode::Default,
        settings::ProjectPanelTitleTooltipDelay::Custom(_) => TooltipDelayMode::Custom,
        settings::ProjectPanelTitleTooltipDelay::Disabled => TooltipDelayMode::Disabled,
    };
    let custom_delay_ms = match current {
        settings::ProjectPanelTitleTooltipDelay::Custom(delay) => delay.0,
        _ => DEFAULT_TOOLTIP_DELAY_MS,
    };

    let mut controls = vec![
        EnumVariantDropdown::new(
            "tooltip-delay-mode",
            mode,
            <TooltipDelayMode as VariantArray>::VARIANTS,
            <TooltipDelayMode as VariantNames>::VARIANTS,
            {
                let file = file.clone();
                move |mode, window, cx| {
                    let value = match mode {
                        TooltipDelayMode::Default => {
                            settings::ProjectPanelTitleTooltipDelay::Default
                        }
                        TooltipDelayMode::Custom => {
                            settings::ProjectPanelTitleTooltipDelay::Custom(settings::DelayMs(
                                custom_delay_ms,
                            ))
                        }
                        TooltipDelayMode::Disabled => {
                            settings::ProjectPanelTitleTooltipDelay::Disabled
                        }
                    };
                    write_value(field, file.clone(), window, cx, Some(value));
                }
            },
        )
        .tab_index(0)
        .into_any_element(),
    ];

    if let settings::ProjectPanelTitleTooltipDelay::Custom(delay) = current {
        controls.push(
            NumberField::new("tooltip-delay", delay.0, window, cx)
                .mode(NumberFieldMode::Edit, cx)
                .tab_index(0_isize)
                .on_change(move |value, window, cx| {
                    write_value(
                        field,
                        file.clone(),
                        window,
                        cx,
                        Some(settings::ProjectPanelTitleTooltipDelay::Custom(
                            settings::DelayMs(*value),
                        )),
                    );
                })
                .into_any_element(),
        );
    }

    h_flex().gap_2().children(controls).into_any_element()
}

/// Whether Python virtual environments are detected, which is the only part of
/// the setting the UI editors; the directories and activation script it can
/// carry are edited in `settings.json`.
pub(crate) fn render_venv_settings(
    field: SettingField<settings::VenvSettings>,
    file: SettingsUiFile,
    _metadata: Option<&SettingsFieldMetadata>,
    _window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let enabled = matches!(
        current_value(&file, &field, cx),
        Some(settings::VenvSettings::On { .. })
    );

    let toggle_state = if enabled {
        ToggleState::Selected
    } else {
        ToggleState::Unselected
    };

    Switch::new("detect-venv", toggle_state)
        .tab_index(0_isize)
        .on_click(move |state, window, cx| {
            let value = if *state == ToggleState::Selected {
                settings::VenvSettings::On {
                    activate_script: None,
                    venv_name: None,
                    directories: None,
                    conda_manager: None,
                }
            } else {
                settings::VenvSettings::Off
            };
            write_value(field, file.clone(), window, cx, Some(value));
        })
        .into_any_element()
}
