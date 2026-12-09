//! The microphone, and what it leaves waiting in the message editor.
//!
//! Capture is owned here because the recorder has a lifecycle the view has to
//! show: it runs on its own thread, has a hard duration cap, and can fail when
//! there is no input device. The finished samples go to the editor, which is
//! what a prompt is built from.

use std::time::Duration;

use audio::{AudioSettings, MAX_RECORDING_DURATION, Recorder};
use gpui::{AnyElement, Context, IntoElement, Task};
use i18n::tr;
use settings::Settings as _;
use ui::{
    ButtonStyle, Color, Icon, IconButton, IconName, IconSize, Label, LabelSize, TintColor, Tooltip,
    prelude::*,
};

use super::ThreadView;

/// How often the elapsed time and the duration cap are re-read while recording.
const RECORDING_TICK: Duration = Duration::from_millis(100);

/// A capture in progress.
pub(super) struct ActiveRecording {
    recorder: Recorder,
    #[allow(
        dead_code,
        reason = "kept alive so the tick task is cancelled with the recording"
    )]
    tick: Task<()>,
}

impl ThreadView {
    /// The microphone, shown only where a recording can actually be sent.
    pub(super) fn render_mic_button(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.session_capabilities.read().supports_audio() {
            return None;
        }

        let Some(recording) = self.recording.as_ref() else {
            return Some(
                IconButton::new("record-audio", IconName::Mic)
                    .icon_size(IconSize::Small)
                    .icon_color(Color::Muted)
                    .tooltip(Tooltip::text(tr(
                        cx,
                        "agent_ui.thread_view.record_audio",
                        "Record Audio",
                    )))
                    .on_click(cx.listener(|this, _, _, cx| this.start_recording(cx)))
                    .into_any_element(),
            );
        };

        let elapsed = format_duration(recording.recorder.duration());
        Some(
            h_flex()
                .gap_1()
                .child(
                    IconButton::new("stop-recording", IconName::MicMute)
                        .icon_size(IconSize::Small)
                        .style(ButtonStyle::Tinted(TintColor::Error))
                        .tooltip(Tooltip::text(tr(
                            cx,
                            "agent_ui.thread_view.stop_recording",
                            "Stop Recording",
                        )))
                        .on_click(cx.listener(|this, _, _, cx| this.finish_recording(cx))),
                )
                .child(
                    Label::new(elapsed)
                        .size(LabelSize::XSmall)
                        .color(Color::Muted),
                )
                .into_any_element(),
        )
    }

    /// The recordings a prompt will carry, above the editor.
    pub(super) fn render_pending_audio(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pending_audio = self.message_editor.read(cx).pending_audio();
        if pending_audio.is_empty() {
            return None;
        }

        let attachments = pending_audio
            .iter()
            .enumerate()
            .map(|(index, audio)| {
                h_flex()
                    .gap_1()
                    .px_1p5()
                    .py_0p5()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().colors().border)
                    .child(
                        Icon::new(IconName::Mic)
                            .size(IconSize::XSmall)
                            .color(Color::Muted),
                    )
                    .child(
                        Label::new(tr(cx, "agent_ui.thread_view.audio_attachment", "Audio"))
                            .size(LabelSize::XSmall),
                    )
                    .child(
                        Label::new(format_duration(audio.duration()))
                            .size(LabelSize::XSmall)
                            .color(Color::Muted),
                    )
                    .child(
                        IconButton::new(("remove-audio-attachment", index), IconName::Close)
                            .icon_size(IconSize::XSmall)
                            .icon_color(Color::Muted)
                            .tooltip(Tooltip::text(tr(
                                cx,
                                "agent_ui.thread_view.remove_audio_attachment",
                                "Remove Audio",
                            )))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.message_editor.update(cx, |editor, cx| {
                                    editor.remove_pending_audio(index, cx);
                                });
                                cx.notify();
                            })),
                    )
            })
            .collect::<Vec<_>>();

        Some(
            h_flex()
                .w_full()
                .flex_wrap()
                .gap_1()
                .pb_1()
                .children(attachments)
                .into_any_element(),
        )
    }

    fn start_recording(&mut self, cx: &mut Context<Self>) {
        if self.recording.is_some() {
            return;
        }

        let device = AudioSettings::get_global(cx).input_audio_device.clone();
        let recorder = match Recorder::start(device) {
            Ok(recorder) => recorder,
            Err(error) => {
                self.handle_thread_error(error.context(tr(
                    cx,
                    "agent_ui.thread_view.record_audio_failed",
                    "Could not record audio. Check that a microphone is connected and that ZZZ may use it.",
                )), cx);
                return;
            }
        };

        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(RECORDING_TICK).await;
                let keep_going = this
                    .update(cx, |this, cx| {
                        let Some(recording) = this.recording.as_ref() else {
                            return false;
                        };
                        if recording.recorder.duration() < MAX_RECORDING_DURATION
                            && recording.recorder.is_capturing()
                        {
                            cx.notify();
                            return true;
                        }
                        this.finish_recording(cx);
                        false
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        });

        self.recording = Some(ActiveRecording { recorder, tick });
        cx.notify();
    }

    /// Stops capture and leaves what was recorded with the next prompt.
    fn finish_recording(&mut self, cx: &mut Context<Self>) {
        let Some(recording) = self.recording.take() else {
            return;
        };
        let recording = recording.recorder.stop();
        self.message_editor
            .update(cx, |editor, cx| editor.attach_audio(&recording, cx));
        cx.notify();
    }
}

/// Renders a capture length the way a player does: minutes and seconds.
fn format_duration(duration: Duration) -> String {
    let total_seconds = duration.as_secs();
    format!("{}:{:02}", total_seconds / 60, total_seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capture_length_reads_as_minutes_and_padded_seconds() {
        assert_eq!(format_duration(Duration::ZERO), "0:00");
        assert_eq!(format_duration(Duration::from_millis(3_400)), "0:03");
        assert_eq!(format_duration(Duration::from_secs(75)), "1:15");
    }
}
