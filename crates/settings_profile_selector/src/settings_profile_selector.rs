use fuzzy::{StringMatch, StringMatchCandidate, match_or_all};
use gpui::{
    Action, AnyElement, App, Context, DismissEvent, Entity, EventEmitter, Focusable, Render, Task,
    WeakEntity, Window,
};
use i18n::tr;
use picker::{Picker, PickerDelegate, TogglePreview};
use settings::{ActiveSettingsProfileName, SettingsStore};
use ui::{Button, Color, HighlightedLabel, KeyBinding, ListItem, ListItemSpacing, prelude::*};
use workspace::{DismissDecision, ModalView, Workspace};

pub fn init(cx: &mut App) {
    cx.on_action(|_: &zzz_actions::settings_profile_selector::Toggle, cx| {
        workspace::with_active_or_new_workspace(cx, |workspace, window, cx| {
            toggle_settings_profile_selector(workspace, window, cx);
        });
    });
}

fn toggle_settings_profile_selector(
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    workspace.toggle_modal(window, cx, |window, cx| {
        let delegate = SettingsProfileSelectorDelegate::new(cx.entity().downgrade(), window, cx);
        SettingsProfileSelector::new(delegate, window, cx)
    });
}

pub struct SettingsProfileSelector {
    picker: Entity<Picker<SettingsProfileSelectorDelegate>>,
}

impl ModalView for SettingsProfileSelector {
    fn on_before_dismiss(&mut self, _: &mut Window, cx: &mut Context<Self>) -> DismissDecision {
        self.picker.update(cx, |picker, cx| {
            picker.delegate.preview.disable(cx);
        });
        DismissDecision::Dismiss(true)
    }
}

impl EventEmitter<DismissEvent> for SettingsProfileSelector {}

impl Focusable for SettingsProfileSelector {
    fn focus_handle(&self, cx: &App) -> gpui::FocusHandle {
        self.picker.focus_handle(cx)
    }
}

impl Render for SettingsProfileSelector {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .w(rems(22.))
            .capture_action(cx.listener(|this, _: &picker::TogglePreview, _, cx| {
                this.picker.update(cx, |picker, cx| {
                    picker.delegate.toggle_preview(cx);
                });
            }))
            .child(self.picker.clone())
    }
}

impl SettingsProfileSelector {
    pub fn new(
        delegate: SettingsProfileSelectorDelegate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let picker = cx.new(|cx| Picker::uniform_list(delegate, window, cx));
        Self { picker }
    }
}

pub struct SettingsProfileSelectorDelegate {
    matches: Vec<StringMatch>,
    profile_names: Vec<SettingsProfile>,
    selected_index: usize,
    preview: ProfilePreview,
    selector: WeakEntity<SettingsProfileSelector>,
}

#[derive(Default)]
struct ProfilePreview {
    enabled: bool,
    change: Option<ProfilePreviewChange>,
}

struct ProfilePreviewChange {
    previous: SettingsProfile,
    applied: SettingsProfile,
}

impl SettingsProfileSelectorDelegate {
    fn new(
        selector: WeakEntity<SettingsProfileSelector>,
        _: &mut Window,
        cx: &mut Context<SettingsProfileSelector>,
    ) -> Self {
        let settings_store = cx.global::<SettingsStore>();
        let mut profile_names: Vec<SettingsProfile> = settings_store
            .configured_settings_profiles()
            .map(|name| SettingsProfile::Named(name.to_string()))
            .collect();
        profile_names.insert(0, SettingsProfile::Disabled);

        let matches = profile_names
            .iter()
            .enumerate()
            .map(|(ix, profile_name)| StringMatch {
                candidate_id: ix,
                score: 0.0,
                positions: Default::default(),
                string: display_name(profile_name),
            })
            .collect();

        let profile_name = cx
            .try_global::<ActiveSettingsProfileName>()
            .map(|p| p.0.clone());

        let mut this = Self {
            matches,
            profile_names,
            selected_index: 0,
            preview: ProfilePreview::default(),
            selector,
        };

        if let Some(profile_name) = profile_name {
            this.select_if_matching(&profile_name);
        }

        this
    }

    fn select_if_matching(&mut self, profile_name: &str) {
        self.selected_index = self
            .matches
            .iter()
            .position(|mat| mat.string == profile_name)
            .unwrap_or(self.selected_index);
    }

    fn selected_profile_name(&self) -> Option<&SettingsProfile> {
        let selected_match = self.matches.get(self.selected_index)?;
        self.profile_names.get(selected_match.candidate_id)
    }

    fn update_preview(&mut self, cx: &mut App) {
        let profile = self.selected_profile_name().cloned();
        self.preview.update(profile, cx);
    }

    fn toggle_preview(&mut self, cx: &mut Context<Picker<Self>>) {
        let profile = self.selected_profile_name().cloned();
        self.preview.toggle(profile, cx);
        cx.notify();
    }
}

impl ProfilePreview {
    fn toggle(&mut self, profile: Option<SettingsProfile>, cx: &mut App) {
        if self.enabled {
            self.disable(cx);
        } else {
            self.enabled = true;
            self.update(profile, cx);
        }
    }

    fn disable(&mut self, cx: &mut App) {
        self.enabled = false;
        self.restore_preview(cx);
    }

    fn confirm(&mut self, profile: SettingsProfile, cx: &mut App) {
        self.change = None;
        Self::apply_profile(profile, cx);
    }

    fn active_profile(cx: &App) -> SettingsProfile {
        cx.try_global::<ActiveSettingsProfileName>()
            .map_or(SettingsProfile::Disabled, |name| {
                SettingsProfile::Named(name.0.clone())
            })
    }

    fn apply_profile(profile: SettingsProfile, cx: &mut App) {
        if let SettingsProfile::Named(profile) = profile {
            cx.set_global(ActiveSettingsProfileName(profile));
        } else if cx.has_global::<ActiveSettingsProfileName>() {
            cx.remove_global::<ActiveSettingsProfileName>();
        }
    }

    fn restore_preview(&mut self, cx: &mut App) {
        if let Some(preview) = self.change.take()
            && Self::active_profile(cx) == preview.applied
        {
            Self::apply_profile(preview.previous, cx);
        }
    }

    fn update(&mut self, profile: Option<SettingsProfile>, cx: &mut App) {
        if !self.enabled {
            return;
        }
        let Some(profile) = profile else {
            self.restore_preview(cx);
            return;
        };
        let active = Self::active_profile(cx);
        if profile == active {
            if self
                .change
                .as_ref()
                .is_some_and(|preview| preview.applied != active)
            {
                self.change = None;
            }
            return;
        }
        let previous = match self.change.take() {
            Some(preview) if preview.applied == active => preview.previous,
            _ => active,
        };
        Self::apply_profile(profile.clone(), cx);
        self.change = Some(ProfilePreviewChange {
            previous,
            applied: profile,
        });
    }
}

impl PickerDelegate for SettingsProfileSelectorDelegate {
    type ListItem = ListItem;

    fn placeholder_text(&self, _: &mut Window, cx: &mut App) -> std::sync::Arc<str> {
        tr(
            cx,
            "settings_profile_selector.placeholder.select_settings_profile",
            "Select a settings profile...",
        )
        .into()
    }

    fn match_count(&self) -> usize {
        self.matches.len()
    }

    fn selected_index(&self) -> usize {
        self.selected_index
    }

    fn set_selected_index(
        &mut self,
        ix: usize,
        _: &mut Window,
        cx: &mut Context<Picker<SettingsProfileSelectorDelegate>>,
    ) {
        self.selected_index = ix;
        self.update_preview(cx);
    }

    fn update_matches(
        &mut self,
        query: String,
        window: &mut Window,
        cx: &mut Context<Picker<SettingsProfileSelectorDelegate>>,
    ) -> Task<()> {
        let background = cx.background_executor().clone();
        let candidates = self
            .profile_names
            .iter()
            .enumerate()
            .map(|(id, profile_name)| StringMatchCandidate::new(id, &display_name(profile_name)))
            .collect::<Vec<_>>();

        cx.spawn_in(window, async move |this, cx| {
            let matches = match_or_all(&candidates, &query, background).await;

            this.update_in(cx, |this, _, cx| {
                this.delegate.matches = matches;
                this.delegate.selected_index = this
                    .delegate
                    .selected_index
                    .min(this.delegate.matches.len().saturating_sub(1));
                this.delegate.update_preview(cx);
            })
            .ok();
        })
    }

    fn confirm(
        &mut self,
        _: bool,
        _: &mut Window,
        cx: &mut Context<Picker<SettingsProfileSelectorDelegate>>,
    ) {
        let Some(profile_name) = self.selected_profile_name().cloned() else {
            return;
        };
        self.preview.confirm(profile_name, cx);
        self.selector
            .update(cx, |_, cx| {
                cx.emit(DismissEvent);
            })
            .ok();
    }

    fn dismissed(
        &mut self,
        _: &mut Window,
        cx: &mut Context<Picker<SettingsProfileSelectorDelegate>>,
    ) {
        self.selector.update(cx, |_, cx| cx.emit(DismissEvent)).ok();
    }

    fn render_footer(&self, _: &mut Window, cx: &mut Context<Picker<Self>>) -> Option<AnyElement> {
        let preview_label = tr(cx, "settings_profile_selector.preview", "Preview");
        Some(
            h_flex()
                .w_full()
                .p_1p5()
                .border_t_1()
                .border_color(cx.theme().colors().border_variant)
                .child(
                    Button::new("settings-profile-preview", preview_label)
                        .when(self.preview.enabled, |button| button.color(Color::Accent))
                        .key_binding(
                            KeyBinding::for_action(&TogglePreview, cx).size(rems_from_px(12_f32)),
                        )
                        .on_click(|_, window, cx| {
                            window.dispatch_action(picker::TogglePreview.boxed_clone(), cx);
                        }),
                )
                .into_any_element(),
        )
    }

    fn render_match(
        &self,
        ix: usize,
        selected: bool,
        _: &mut Window,
        _: &mut Context<Picker<Self>>,
    ) -> Option<Self::ListItem> {
        let mat = &self.matches.get(ix)?;
        let profile_name = &self.profile_names.get(mat.candidate_id)?;

        Some(
            ListItem::new(ix)
                .inset(true)
                .spacing(ListItemSpacing::Sparse)
                .toggle_state(selected)
                .child(HighlightedLabel::new(
                    display_name(profile_name),
                    mat.positions.clone(),
                )),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum SettingsProfile {
    Disabled,
    Named(String),
}

impl SettingsProfile {
    fn name(&self) -> Option<&str> {
        match self {
            Self::Disabled => None,
            Self::Named(name) => Some(name),
        }
    }
}

fn display_name(profile: &SettingsProfile) -> String {
    profile.name().unwrap_or("Disabled").to_owned()
}

#[cfg(test)]
mod settings_profile_selector_tests;
