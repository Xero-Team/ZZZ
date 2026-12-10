//! Tests for the counter types.
//!
//! They live in a `*_tests.rs` file so `check file-size`, which skips those,
//! does not count them against `bench_metrics.rs`.

use super::*;

#[test]
fn allocation_stats_absent_without_counting_allocator() {
    // The test binary uses the system allocator, so the counter must say so
    // rather than reporting a stale zero.
    assert!(allocation_stats().is_none());
    assert!(AllocationCounter::new(AllocationMetric::Allocations, MetricScope::Process).is_err());
}

#[test]
fn resource_counter_reads_and_advances() {
    let counter =
        ResourceCounter::new(ResourceMetric::MinorPageFaults, MetricScope::Process).unwrap();
    let start = counter.start();
    let delta = counter.finish(start);
    assert!(delta >= 0.0, "a page-fault delta cannot be negative");
}

#[cfg(target_os = "linux")]
#[test]
fn hardware_counter_opens_or_reports_why_not() {
    // On a machine that forbids perf_event_open this returns Err; on one
    // that allows it, the counter must open and advance.
    match HardwareCounter::new(HardwareEvent::Instructions, MetricScope::CallingThread) {
        Ok(counter) => {
            let start = counter.start();
            let mut spin = 0_u64;
            for index in 0..10_000_u64 {
                spin = spin.wrapping_add(index.rotate_left(3));
            }
            std::hint::black_box(spin);
            assert!(counter.finish(start) > 0.0);
        }
        Err(error) => {
            let message = error.to_string();
            assert!(
                message.contains("perf_event_paranoid") || message.contains("CAP_PERFMON"),
                "an unavailable counter must explain how to enable it: {message}"
            );
        }
    }
}
