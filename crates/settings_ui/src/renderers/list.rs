//! The list editor: settings types that round-trip through plain strings.
//!
//! Filed out of [`super`] so the renderers module stays under the file-size
//! ceiling; [`render_list`] is re-exported from there, so nothing outside this
//! module changes.

use super::*;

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
            1 => formatters.pop().map(Self::Single),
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
