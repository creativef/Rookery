//! Frame timings for measuring (pictures only): how long each frame's UI
//! took on the CPU, and the 3D scene's share and GPU time.

use std::cell::RefCell;

#[derive(Default)]
struct Stats {
    hold: f32,
    frames: u32,
    total: f32,
    worst: f32,
    times: Vec<f32>,
}

thread_local! {
    static S: RefCell<Stats> = RefCell::new(Stats::default());
}

thread_local! {
    static HIDDEN: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

pub fn set_hold(secs: f32) {
    S.with(|s| s.borrow_mut().hold = secs);
}

thread_local! {
    static FRONT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
thread_local! {
    static ONE_X: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
pub fn set_one_x(on: bool) {
    ONE_X.with(|f| f.set(on));
}
pub fn one_x() -> bool {
    ONE_X.with(|f| f.get())
}

thread_local! {
    static DRAWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// Measuring only: draw as if the window were in view, covered or not.
pub fn set_drawn(on: bool) {
    DRAWN.with(|c| c.set(on));
}
pub fn drawn() -> bool {
    DRAWN.with(|c| c.get())
}

/// Measure as if the window were in front (pictures open behind).
pub fn set_front(on: bool) {
    FRONT.with(|f| f.set(on));
}
pub fn front() -> bool {
    FRONT.with(|f| f.get())
}

pub fn hold() -> f32 {
    S.with(|s| s.borrow().hold)
}

pub fn note(ms: f32) {
    if hold() == 0.0 {
        return;
    }
    let visible = crate::alive::window_visible();
    S.with(|s| {
        let mut s = s.borrow_mut();
        if s.hold == 0.0 {
            return;
        }
        s.frames += 1;
        if !visible {
            HIDDEN.with(|h| h.set(h.get() + 1));
        }
        // the first frames build fonts and shapes: leave them out
        if s.frames > 30 {
            s.total += ms;
            s.worst = s.worst.max(ms);
            s.times.push(ms);
        }
    });
}

thread_local! {
    static CAUSES: RefCell<std::collections::HashMap<String, u32>> = RefCell::new(Default::default());
}
pub fn cause(c: String) {
    CAUSES.with(|m| *m.borrow_mut().entry(c).or_default() += 1);
}

pub fn report() {
    CAUSES.with(|m| {
        let mut v: Vec<_> = m.borrow().iter().map(|(k, n)| (*n, k.clone())).collect();
        v.sort();
        for (n, k) in v.iter().rev().take(6) {
            eprintln!("repaint {n} {k}");
        }
    });
    S.with(|s| {
        let s = s.borrow();
        let n = s.times.len().max(1) as f32;
        let mut t = s.times.clone();
        t.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let med = t.get(t.len() / 2).copied().unwrap_or(0.0);
        let (scene, _) = crate::alive::cpu_ms();
        eprintln!(
            "perf hidden_frames={} frames={} measured={} mean_ms={:.3} median_ms={:.3} worst_ms={:.3} scene_ms={:.3} gpu_ms={:.3} fps={:.1}",
            HIDDEN.with(|h| h.get()),
            s.frames,
            t.len(),
            s.total / n,
            med,
            s.worst,
            scene,
            crate::alive::gpu_ms(),
            s.frames as f32 / s.hold.max(0.001)
        );
    });
}
