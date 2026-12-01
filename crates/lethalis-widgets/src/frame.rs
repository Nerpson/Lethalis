// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! HiDPI sizing and the 60 Hz redraw cap.
//!
//! iced_baseview 0.6 forces `vsync = false` in its shell ("plugins should
//! never use vsync as it blocks the host's main thread"). iced_wgpu maps that
//! to `AutoNoVsync`, unless `ICED_PRESENT_MODE` overrides it. This pacer is
//! the frame clock on every OS. Mailbox versus `AutoNoVsync` on Windows, and
//! whether macOS should turn vsync back on, still need those machines.

use std::time::{Duration, Instant};

/// How the iced_baseview embedding presents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentPolicy {
    /// Non-blocking present. [`FramePacer`] caps redraws at the target rate.
    AutoNoVsyncPaced,
}

/// Present policy this embedding actually installs, on every OS.
#[must_use]
pub fn present_policy() -> PresentPolicy {
    PresentPolicy::AutoNoVsyncPaced
}

/// Short label for the editor status line.
#[must_use]
pub fn present_label() -> &'static str {
    "auto-no-vsync"
}

/// Logical size times scale, clamped to the adapter's texture limit.
///
/// A zero or negative parent — some hosts send a transient 0×0 — yields
/// `None` so the renderer can skip the frame instead of allocating.
#[must_use]
pub fn physical_extent(logical: f32, scale: f32, max_texture: u32) -> Option<u32> {
    if max_texture == 0 || !logical.is_finite() || !scale.is_finite() {
        return None;
    }
    if logical <= 0.0 || scale <= 0.0 {
        return None;
    }
    let px = (f64::from(logical) * f64::from(scale)).round();
    if px < 1.0 {
        return None;
    }
    Some((px as u32).min(max_texture))
}

/// Drops wakes that arrive faster than the target rate, and drops all of them
/// while nothing is animating.
#[derive(Debug)]
pub struct FramePacer {
    min_interval: Duration,
    last: Option<Instant>,
    samples: Vec<Duration>,
    animated: bool,
}

impl FramePacer {
    /// `hz` is the cap. Values that are not a usable rate become 60.
    #[must_use]
    pub fn at_hz(hz: f32) -> Self {
        let hz = if hz.is_finite() && hz > 1.0 { hz } else { 60.0 };
        Self {
            // A little under the period so a 60 Hz timer is not dropped for
            // arriving a millisecond early.
            min_interval: Duration::from_secs_f64(0.85 / f64::from(hz)),
            last: None,
            samples: Vec::new(),
            animated: true,
        }
    }

    /// Idle editors draw nothing. Turning animation back on allows the next wake.
    pub fn set_animated(&mut self, animated: bool) {
        self.animated = animated;
        if !animated {
            self.last = None;
        }
    }

    /// Whether this wake should draw.
    pub fn on_wake(&mut self, now: Instant) -> bool {
        if !self.animated {
            return false;
        }
        if let Some(prev) = self.last {
            let dt = now.saturating_duration_since(prev);
            if dt < self.min_interval {
                return false;
            }
            self.samples.push(dt);
            if self.samples.len() > 120 {
                self.samples.remove(0);
            }
        }
        self.last = Some(now);
        true
    }

    /// Mean redraw rate over the retained samples.
    #[must_use]
    pub fn mean_hz(&self) -> Option<f32> {
        if self.samples.is_empty() {
            return None;
        }
        let sum: Duration = self.samples.iter().copied().sum();
        let mean = sum.as_secs_f64() / self.samples.len() as f64;
        if mean <= 0.0 {
            None
        } else {
            Some((1.0 / mean) as f32)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_size_tracks_scale_and_rejects_a_zero_parent() {
        assert_eq!(physical_extent(100.0, 1.0, 8192), Some(100));
        assert_eq!(physical_extent(100.0, 1.5, 8192), Some(150));
        assert_eq!(physical_extent(100.0, 2.0, 8192), Some(200));
        assert_eq!(physical_extent(10_000.0, 2.0, 4096), Some(4096));
        assert_eq!(physical_extent(0.0, 2.0, 8192), None);
        assert_eq!(physical_extent(100.0, 0.0, 8192), None);
        assert_eq!(physical_extent(-10.0, 1.0, 8192), None);
        assert_eq!(physical_extent(100.0, 1.0, 0), None);
        assert_eq!(physical_extent(f32::NAN, 1.0, 8192), None);
    }

    #[test]
    fn pacer_caps_redraws_and_idles() {
        let mut pacer = FramePacer::at_hz(60.0);
        let t0 = Instant::now();
        assert!(pacer.on_wake(t0));
        assert!(!pacer.on_wake(t0 + Duration::from_millis(5)));
        assert!(pacer.on_wake(t0 + Duration::from_millis(16)));
        let mut drawn = 1;
        let mut t = t0;
        for _ in 0..40 {
            t += Duration::from_millis(8);
            if pacer.on_wake(t) {
                drawn += 1;
            }
        }
        // 40 wakes at 8 ms is 320 ms. At a 60 Hz cap that is about 20 draws,
        // not 40. The first wake above is included.
        assert!((12..28).contains(&drawn), "drew {drawn} times");
        pacer.set_animated(false);
        assert!(!pacer.on_wake(t + Duration::from_millis(500)));
    }

    #[test]
    fn embedding_disables_vsync_and_paces_itself() {
        assert_eq!(present_policy(), PresentPolicy::AutoNoVsyncPaced);
        assert_eq!(present_label(), "auto-no-vsync");
    }
}
