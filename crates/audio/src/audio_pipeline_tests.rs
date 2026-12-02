//! Tests for audio_pipeline.rs.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use super::*;
use rodio::{buffer::SamplesBuffer, nz, static_buffer::StaticSamplesBuffer};

#[test]
fn sample_counting_source_counts_and_marks_finished() {
    const SAMPLES: [RodioSample; 4] = [0.0, 0.5, -0.5, 1.0];
    let buffer = StaticSamplesBuffer::new(nz!(1), nz!(8), &SAMPLES);
    let control = Arc::new(PlaybackControl::new());
    let counted = SampleCountingSource {
        inner: buffer,
        control: control.clone(),
    };
    let yielded = counted.count();
    assert_eq!(yielded, SAMPLES.len());
    assert_eq!(
        control.sample_position.load(Ordering::Relaxed),
        SAMPLES.len() as u64
    );
    assert!(control.finished.load(Ordering::Relaxed));
}

#[test]
fn set_speed_clamps_to_supported_range() {
    let handle = PlaybackHandle::new();

    handle.set_speed(0.1);
    assert_eq!(handle.control.speed_factor(), 0.25);

    handle.set_speed(5.0);
    assert_eq!(handle.control.speed_factor(), 4.0);

    handle.set_speed(1.5);
    assert_eq!(handle.control.speed_factor(), 1.5);

    handle.set_speed(f32::NAN);
    assert_eq!(handle.control.speed_factor(), 1.0);
}

#[test]
fn seek_at_double_speed_preserves_media_position() {
    let sample_rate = nz!(48_000);
    let channels = nz!(2);
    let mut samples = vec![0.0; sample_rate.get() as usize * channels.get() as usize * 2];
    let seek_sample = sample_rate.get() as usize * channels.get() as usize;
    samples[seek_sample] = 1.0;
    let source = SamplesBuffer::new(channels, sample_rate, samples);
    let control = Arc::new(PlaybackControl::new());
    control.speed.store(2.0f32.to_bits(), Ordering::Relaxed);

    let counted = SampleCountingSource {
        inner: rodio::source::UniformSourceIterator::new(source, CHANNEL_COUNT, SAMPLE_RATE),
        control: control.clone(),
    };
    let mut chain = counted
        .speed(control.speed_factor())
        .amplify(1.0)
        .pausable(false)
        .stoppable();
    *control.seek_to_nanos.lock() = Some(Duration::from_secs(1).as_nanos() as u64);

    apply_playback_control(&mut chain, &control);

    let expected_samples = SAMPLE_RATE.get() as u64 * CHANNEL_COUNT.get() as u64;
    assert_eq!(
        control.sample_position.load(Ordering::Relaxed),
        expected_samples
    );
    assert_eq!(chain.next(), Some(1.0));
}

#[test]
fn dynamic_speed_change_affects_outer_mixer_resampling() {
    let sample_rate = nz!(48_000);
    let channels = nz!(2);
    let media_samples = sample_rate.get() as usize * channels.get() as usize * 2;
    let source = SamplesBuffer::new(channels, sample_rate, vec![0.0; media_samples]);
    let control = Arc::new(PlaybackControl::new());
    let preview = wrap_preview_source(source, control.clone());
    let mut output = rodio::source::UniformSourceIterator::new(preview, CHANNEL_COUNT, SAMPLE_RATE);

    let initial_output_samples = output.by_ref().take(10_000).count();
    assert_eq!(initial_output_samples, 10_000);

    control.speed.store(2.0f32.to_bits(), Ordering::Relaxed);
    let remaining_output_samples = output.count();
    let total_output_samples = initial_output_samples + remaining_output_samples;

    assert_eq!(
        control.sample_position.load(Ordering::Relaxed),
        media_samples as u64
    );
    assert!(
        (95_000..=110_000).contains(&total_output_samples),
        "2x playback emitted {total_output_samples} samples for 192000 media samples"
    );
}

#[test]
fn output_rebuild_state_covers_missing_healthy_and_failed() {
    assert!(output_failure_needs_rebuild(None));

    let failed = AtomicBool::new(false);
    assert!(!output_failure_needs_rebuild(Some(&failed)));

    failed.store(true, Ordering::Release);
    assert!(output_failure_needs_rebuild(Some(&failed)));
}

#[test]
fn device_enumeration_is_throttled_for_ten_seconds() {
    let now = Instant::now();
    assert!(device_enumeration_due(None, now));
    assert!(!device_enumeration_due(
        Some(now),
        now + Duration::from_millis(9_999)
    ));
    assert!(device_enumeration_due(
        Some(now),
        now + DEVICE_ENUMERATION_INTERVAL
    ));
}

#[gpui::test]
fn test_schedule_output_close(cx: &mut gpui::TestAppContext) {
    let sound_duration = Duration::from_secs(1);
    cx.update(|cx| {
        cx.update_default_global(|audio: &mut Audio, cx| {
            audio.schedule_output_close(sound_duration, cx);
        });
    });

    let total_delay = sound_duration + IDLE_OUTPUT_TIMEOUT;
    let almost_due = total_delay.saturating_sub(Duration::from_millis(100));
    cx.background_executor.advance_clock(almost_due);
    cx.run_until_parked();
    cx.update(|cx| assert!(cx.global::<Audio>().output_close_task.is_some()));

    cx.background_executor
        .advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    cx.update(|cx| {
        assert!(cx.global::<Audio>().output_close_task.is_none());
        assert!(cx.global::<Audio>().output_close_deadline.is_none());
    });
}

#[gpui::test]
fn test_schedule_output_close_preserves_later_deadline_and_extends_on_new_sound(
    cx: &mut gpui::TestAppContext,
) {
    let long_sound = Duration::from_secs(2);
    let short_sound = Duration::from_millis(300);

    cx.update(|cx| {
        cx.update_default_global(|audio: &mut Audio, cx| {
            audio.schedule_output_close(long_sound, cx);
        });
    });

    cx.background_executor
        .advance_clock(Duration::from_millis(200));
    cx.update(|cx| {
        cx.update_default_global(|audio: &mut Audio, cx| {
            audio.schedule_output_close(short_sound, cx);
        });
    });

    // Shorter overlapping sound must not shorten the earlier deadline.
    cx.background_executor
        .advance_clock(short_sound + IDLE_OUTPUT_TIMEOUT);
    cx.run_until_parked();
    cx.update(|cx| assert!(cx.global::<Audio>().output_close_task.is_some()));

    // A new sound before the deadline extends it and cancels the previous timer.
    cx.update(|cx| {
        cx.update_default_global(|audio: &mut Audio, cx| {
            audio.schedule_output_close(long_sound, cx);
        });
    });

    let almost_due = (long_sound + IDLE_OUTPUT_TIMEOUT).saturating_sub(Duration::from_millis(100));
    cx.background_executor.advance_clock(almost_due);
    cx.run_until_parked();
    cx.update(|cx| assert!(cx.global::<Audio>().output_close_task.is_some()));

    cx.background_executor
        .advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    cx.update(|cx| assert!(cx.global::<Audio>().output_close_task.is_none()));
}

#[gpui::test]
fn test_schedule_output_close_cancelled_by_end_call(cx: &mut gpui::TestAppContext) {
    let sound_duration = Duration::from_secs(1);
    cx.update(|cx| {
        cx.update_default_global(|audio: &mut Audio, cx| {
            audio.schedule_output_close(sound_duration, cx);
        });
    });

    cx.update(Audio::end_call);
    cx.update(|cx| {
        assert!(cx.global::<Audio>().output_close_task.is_none());
        assert!(cx.global::<Audio>().output_close_deadline.is_none());
    });

    cx.background_executor
        .advance_clock(sound_duration + IDLE_OUTPUT_TIMEOUT);
    cx.run_until_parked();
    cx.update(|cx| assert!(cx.global::<Audio>().output_close_task.is_none()));
}

#[gpui::test]
fn test_schedule_output_close_waits_for_preview_to_finish(cx: &mut gpui::TestAppContext) {
    let sound_duration = Duration::from_secs(1);
    cx.update(|cx| {
        cx.update_default_global(|audio: &mut Audio, cx| {
            audio.preview = Some(PlaybackHandle::new());
            audio.schedule_output_close(sound_duration, cx);
        });
    });

    // The sound is over, but closing the output now would stop the preview.
    cx.background_executor
        .advance_clock(sound_duration + IDLE_OUTPUT_TIMEOUT);
    cx.run_until_parked();
    cx.update(|cx| {
        let audio = cx.global::<Audio>();
        assert!(audio.output_close_task.is_some());
        assert!(audio.output_close_deadline.is_some());
        assert!(audio.preview.is_some());
    });

    // The preview stops but the global still holds its handle, so only the finished flag
    // can tell the timer that the output is idle.
    cx.update(|cx| {
        cx.update_default_global(|audio: &mut Audio, _cx| {
            audio
                .preview
                .as_ref()
                .expect("preview should still be set")
                .stop();
        });
    });
    cx.background_executor.advance_clock(IDLE_OUTPUT_TIMEOUT);
    cx.run_until_parked();
    cx.update(|cx| {
        let audio = cx.global::<Audio>();
        assert!(audio.output_close_task.is_none());
        assert!(audio.output_close_deadline.is_none());
    });
}
