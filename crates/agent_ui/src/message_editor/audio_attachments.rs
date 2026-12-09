//! Audio recorded for the next prompt, held by the message editor.
//!
//! The payload reaches the agent exactly as it was captured: nothing here
//! transcribes it. An attachment that arrives back with a saved thread keeps its
//! bytes and its length, so re-sending a message does not silently drop the
//! recording or claim a different duration.

use std::{sync::Arc, time::Duration};

use agent_client_protocol::v1::schema as acp;
use base64::Engine as _;
use gpui::Context;

use super::MessageEditor;

/// The container the recorder writes and every agent that accepts audio reads.
pub const AUDIO_MIME_TYPE: &str = "audio/wav";

/// One recorded prompt attachment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingAudio {
    wav: Arc<[u8]>,
    duration: Duration,
}

impl PendingAudio {
    pub fn new(wav: Vec<u8>, duration: Duration) -> Self {
        Self {
            wav: wav.into(),
            duration,
        }
    }

    /// Turns a finished capture into an attachment.
    pub fn from_recording(recording: &audio::Recording) -> Self {
        Self::new(recording.to_wav(), recording.duration())
    }

    /// Rebuilds an attachment from a block a thread was saved with.
    pub fn from_content_block(content: &acp::AudioContent) -> Option<Self> {
        let wav = base64::engine::general_purpose::STANDARD
            .decode(content.data.as_bytes())
            .ok()?;
        let duration = audio::pcm16_mono_duration(&wav)?;
        Some(Self::new(wav, duration))
    }

    pub fn duration(&self) -> Duration {
        self.duration
    }

    /// The block the prompt sends. The agent gets the frames, not a transcript.
    pub fn to_content_block(&self) -> acp::ContentBlock {
        let data = base64::engine::general_purpose::STANDARD.encode(&self.wav);
        acp::ContentBlock::Audio(acp::AudioContent::new(data, AUDIO_MIME_TYPE))
    }

    /// Carries this attachment's blocks with the rest of the prompt, so a
    /// message that is only a recording still reaches the agent with its
    /// payload.
    pub fn carried_by(
        attachments: &[Self],
        blocks: Vec<acp::ContentBlock>,
    ) -> Vec<acp::ContentBlock> {
        let mut blocks = blocks;
        blocks.extend(attachments.iter().map(Self::to_content_block));
        blocks
    }
}

impl MessageEditor {
    pub fn pending_audio(&self) -> &[PendingAudio] {
        &self.pending_audio
    }

    pub fn has_pending_audio(&self) -> bool {
        !self.pending_audio.is_empty()
    }

    /// Attaches a finished capture. A capture with no samples carries nothing an
    /// agent can use, so it is dropped instead of being sent as an empty file.
    pub fn attach_audio(&mut self, recording: &audio::Recording, cx: &mut Context<Self>) {
        if recording.is_empty() {
            return;
        }
        self.pending_audio
            .push(PendingAudio::from_recording(recording));
        cx.notify();
    }

    pub fn remove_pending_audio(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.pending_audio.len() {
            self.pending_audio.remove(index);
            cx.notify();
        }
    }

    /// Keeps audio a thread was saved with, so editing that message and sending
    /// it again still carries the recording.
    pub(super) fn restore_pending_audio(&mut self, content: &acp::AudioContent) {
        if let Some(audio) = PendingAudio::from_content_block(content) {
            self.pending_audio.push(audio);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_reaches_the_prompt_as_wav_bytes() {
        let wav = audio::Recording::from_pcm16(vec![0; 16_000]).to_wav();
        let pending = PendingAudio::new(wav.clone(), Duration::from_secs(1));

        let acp::ContentBlock::Audio(content) = pending.to_content_block() else {
            panic!("expected an audio block");
        };
        assert_eq!(content.mime_type, AUDIO_MIME_TYPE);
        assert_eq!(
            content.data,
            base64::engine::general_purpose::STANDARD.encode(&wav)
        );
    }

    #[test]
    fn a_block_from_a_saved_thread_reads_back_with_its_duration() {
        let recording = audio::Recording::from_pcm16(vec![0; 8_000]);
        let acp::ContentBlock::Audio(content) =
            PendingAudio::from_recording(&recording).to_content_block()
        else {
            panic!("expected an audio block");
        };

        let restored = PendingAudio::from_content_block(&content).expect("the block is a wav file");
        assert_eq!(restored.duration(), Duration::from_millis(500));
        assert_eq!(
            restored.to_content_block(),
            acp::ContentBlock::Audio(content)
        );
    }

    #[test]
    fn a_block_that_is_not_wav_is_not_restored() {
        let content = acp::AudioContent::new("bm90IGEgd2F2IGZpbGU=", "audio/mpeg");

        assert_eq!(PendingAudio::from_content_block(&content), None);
    }
}
