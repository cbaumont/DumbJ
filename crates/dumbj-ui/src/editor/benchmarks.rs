use std::time::{Duration, Instant};

use gpui::{Context, Window};

use super::EditorView;
use crate::Benchmark;

const SCROLL_STEP: f64 = 1.37;
const SCROLL_FRAMES: usize = 600;

pub(super) enum Running {
    Scroll(Scroll),
}

pub(super) struct Scroll {
    last_frame: Option<Instant>,
    frame_times: Vec<Duration>,
    layout_times: Vec<Duration>,
}

fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    sorted
        .get(sorted.len() * percent / 100)
        .copied()
        .unwrap_or_default()
}

impl EditorView {
    pub(crate) fn start_benchmark(&mut self, benchmark: Benchmark) {
        self.benchmark = Some(match benchmark {
            Benchmark::Scroll => Running::Scroll(Scroll {
                last_frame: None,
                frame_times: Vec::new(),
                layout_times: Vec::new(),
            }),
        });
    }

    pub(super) fn record_layout_time(&mut self, time: Duration) {
        if let Some(Running::Scroll(scroll)) = self.benchmark.as_mut() {
            scroll.layout_times.push(time);
        }
    }

    pub(super) fn step_benchmark(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.benchmark.as_mut() {
            Some(Running::Scroll(_)) => self.step_scroll(window, cx),
            None => {}
        }
    }

    fn step_scroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Running::Scroll(scroll)) = self.benchmark.as_mut() else {
            return;
        };
        let now = Instant::now();
        if let Some(last) = scroll.last_frame.replace(now) {
            scroll.frame_times.push(now - last);
        }
        if scroll.frame_times.len() < SCROLL_FRAMES {
            self.scroll_top += SCROLL_STEP;
            window.request_animation_frame();
            return;
        }
        let mut times = std::mem::take(&mut scroll.frame_times);
        let mut layouts = std::mem::take(&mut scroll.layout_times);
        times.sort_unstable();
        layouts.sort_unstable();
        let total: Duration = times.iter().sum();
        #[expect(clippy::cast_precision_loss, reason = "a few hundred frames")]
        let fps = times.len() as f64 / total.as_secs_f64();
        tracing::info!(
            frames = times.len(),
            lines = self.model.buffer().line_count(),
            fps = format!("{fps:.1}"),
            p50 = ?percentile(&times, 50),
            p95 = ?percentile(&times, 95),
            p99 = ?percentile(&times, 99),
            max = ?times.last().copied().unwrap_or_default(),
            layout_p50 = ?percentile(&layouts, 50),
            layout_p99 = ?percentile(&layouts, 99),
            layout_max = ?layouts.last().copied().unwrap_or_default(),
            "scroll benchmark"
        );
        self.benchmark = None;
        cx.quit();
    }
}
