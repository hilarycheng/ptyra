//! Opt-in lifetime counters. No per-frame I/O or terminal/input payloads.
use std::{io::Write, time::Instant};

#[derive(Default)]
struct Sample {
    count: u64,
    total_us: u128,
    max_us: u128,
}

pub(super) struct Frames(Option<Sample>);

impl Frames {
    pub(super) fn from_env() -> Self {
        Self(
            (std::env::var_os("PTYRA_BENCHMARK_FRAMES").as_deref()
                == Some(std::ffi::OsStr::new("1")))
            .then(Sample::default),
        )
    }

    pub(super) fn start(&self) -> Option<Instant> {
        self.0.as_ref().map(|_| Instant::now())
    }

    pub(super) fn submitted(&mut self, started: Option<Instant>) {
        if let (Some(sample), Some(started)) = (&mut self.0, started) {
            let elapsed_us = started.elapsed().as_micros();
            sample.count = sample.count.saturating_add(1);
            sample.total_us = sample.total_us.saturating_add(elapsed_us);
            sample.max_us = sample.max_us.max(elapsed_us);
        }
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        if let Some(sample) = &self.0 {
            let _ = writeln!(
                std::io::stderr().lock(),
                "Ptyra benchmark: version={} frames={}\nPtyra draw: mean_us={} max_us={}",
                env!("CARGO_PKG_VERSION"),
                sample.count,
                sample.total_us / u128::from(sample.count.max(1)),
                sample.max_us,
            );
        }
    }
}

#[test]
fn benchmark_frames_count_only_submissions_when_enabled() {
    let mut enabled = Frames(Some(Sample::default()));
    let mut disabled = Frames(None);
    for _ in 0..3 {
        enabled.submitted(enabled.start());
        disabled.submitted(disabled.start());
    }
    assert_eq!(enabled.0.take().unwrap().count, 3);
    assert!(disabled.0.is_none());
}
