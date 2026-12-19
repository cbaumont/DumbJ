use std::time::{Duration, Instant};

use dumbj_text::LineIndex;
use gpui::{Context, EntityInputHandler as _, Window};

use super::{EditorView, LoadState, Reveal};
use crate::Benchmark;

const SCROLL_STEP: f64 = 1.37;
const SCROLL_FRAMES: usize = 600;
const TYPED_KEYS: usize = 300;

pub(super) enum Running {
    Scroll(Scroll),
    Startup(Instant),
    Typing(Typing),
}

pub(super) struct Scroll {
    last_frame: Option<Instant>,
    frame_times: Vec<Duration>,
    layout_times: Vec<Duration>,
}

#[derive(Default)]
pub(super) struct Typing {
    started: bool,
    length: usize,
    pressed: Option<Instant>,
    latencies: Vec<Duration>,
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
            Benchmark::Startup { started } => Running::Startup(started),
            Benchmark::Typing => Running::Typing(Typing::default()),
        });
    }

    pub(super) fn record_layout_time(&mut self, time: Duration) {
        if let Some(Running::Scroll(scroll)) = self.benchmark.as_mut() {
            scroll.layout_times.push(time);
        }
    }

    pub(super) fn step_benchmark(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Running::Scroll(_)) = self.benchmark {
            self.step_scroll(window, cx);
        }
    }

    /// Called when the editor has painted a frame.
    pub(super) fn painted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.state, LoadState::Ready) {
            return;
        }
        match self.benchmark.as_mut() {
            Some(Running::Startup(started)) => {
                tracing::info!(
                    elapsed = ?started.elapsed(),
                    lines = self.model.buffer().line_count(),
                    "startup benchmark"
                );
                self.benchmark = None;
                cx.quit();
            }
            Some(Running::Typing(typing)) => {
                if let Some(pressed) = typing.pressed.take() {
                    typing.latencies.push(pressed.elapsed());
                }
                if !typing.started {
                    typing.started = true;
                    // Editing is off by default; the benchmark types without turning it on
                    // for the project.
                    self.editing = None;
                    let buffer = self.model.buffer();
                    typing.length = buffer.len().get();
                    let middle = buffer.line_end(LineIndex(buffer.line_count() / 2));
                    self.model.move_to(middle, false);
                    self.reveal = Some(Reveal::Center);
                } else if typing.latencies.len() >= TYPED_KEYS {
                    self.report_typing(cx);
                    return;
                }
                let editor = cx.entity().downgrade();
                window.on_next_frame(move |window, cx| {
                    let _ = editor.update(cx, |editor, cx| editor.press_key(window, cx));
                });
            }
            Some(Running::Scroll(_)) | None => {}
        }
    }

    /// Runs at the start of a frame, which then draws the change, so the latency leaves
    /// out the wait for the display.
    fn press_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Running::Typing(typing)) = self.benchmark.as_mut() {
            typing.pressed = Some(Instant::now());
            self.replace_text_in_range(None, "x", window, cx);
        }
    }

    fn report_typing(&mut self, cx: &mut Context<Self>) {
        let Some(Running::Typing(typing)) = self.benchmark.as_mut() else {
            return;
        };
        let mut latencies = std::mem::take(&mut typing.latencies);
        latencies.sort_unstable();
        tracing::info!(
            keys = latencies.len(),
            typed = self.model.buffer().len().get().saturating_sub(typing.length),
            lines = self.model.buffer().line_count(),
            p50 = ?percentile(&latencies, 50),
            p95 = ?percentile(&latencies, 95),
            p99 = ?percentile(&latencies, 99),
            max = ?latencies.last().copied().unwrap_or_default(),
            "typing benchmark"
        );
        self.benchmark = None;
        cx.quit();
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
