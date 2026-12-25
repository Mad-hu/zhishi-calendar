//! 动画与缓动：复刻 CSS 的 cubic-bezier / transition / animation 时间线。

/// CSS cubic-bezier(x1,y1,x2,y2) 在 x 处的进度值。
fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let cx = 3.0 * x1;
    let bx = 3.0 * (x2 - x1) - cx;
    let ax = 1.0 - cx - bx;
    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;
    let sx = |t: f32| ((ax * t + bx) * t + cx) * t;
    let sy = |t: f32| ((ay * t + by) * t + cy) * t;
    // 二分求 t 使 sx(t) = x（x 单调）
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    let mut t = x;
    for _ in 0..20 {
        let v = sx(t);
        if (v - x).abs() < 1e-4 {
            break;
        }
        if v < x {
            lo = t;
        } else {
            hi = t;
        }
        t = (lo + hi) * 0.5;
    }
    sy(t)
}

#[inline]
pub fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

/// CSS `ease-out` = cubic-bezier(0, 0, .58, 1)
#[inline]
pub fn ease_out(t: f32) -> f32 {
    bezier(0.0, 0.0, 0.58, 1.0, clamp01(t))
}

/// CSS `ease` = cubic-bezier(.25, .1, .25, 1)
#[inline]
pub fn ease(t: f32) -> f32 {
    bezier(0.25, 0.1, 0.25, 1.0, clamp01(t))
}

/// 线性插值。
#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// 可反向的过渡量（如 hover 背景、卡片淡入淡出）：线性进度 0..1。
#[derive(Clone, Copy, Debug)]
pub struct Fade {
    pub v: f32,
    pub target: f32,
}

impl Fade {
    pub const fn new() -> Self {
        Self { v: 0.0, target: 0.0 }
    }
    pub fn step(&mut self, dt: f32, dur: f32) {
        if dur <= 0.0 {
            self.v = self.target;
            return;
        }
        let d = dt / dur;
        if self.v < self.target {
            self.v = (self.v + d).min(self.target);
        } else if self.v > self.target {
            self.v = (self.v - d).max(self.target);
        }
    }
    pub fn set_now(&mut self, target: f32) {
        self.v = target;
        self.target = target;
    }
    #[inline]
    pub fn active(&self) -> bool {
        self.v != self.target
    }
    /// 已按 `ease` 缓动的当前值。
    #[inline]
    pub fn eased(&self) -> f32 {
        ease(self.v)
    }
}

/// 一次性动画（CSS animation 播放一次）：`start = None` 表示已完成（静态态）。
#[derive(Clone, Copy, Debug)]
pub struct OneShot {
    pub start: Option<f64>,
    pub dur: f64,
}

impl OneShot {
    /// 已完成状态（离屏截图用）。
    pub const fn done() -> Self {
        Self { start: None, dur: 0.0 }
    }
    pub const fn new(dur: f64) -> Self {
        Self { start: None, dur }
    }
    pub fn fire(&mut self, now: f64) {
        if self.dur > 0.0 {
            self.start = Some(now);
        }
    }
    pub fn raw(&self, now: f64) -> f32 {
        match self.start {
            None => 1.0,
            Some(t) => clamp01(((now - t) / self.dur) as f32),
        }
    }
    pub fn eased(&self, now: f64) -> f32 {
        ease_out(self.raw(now))
    }
    pub fn running(&self, now: f64) -> bool {
        match self.start {
            Some(t) => now - t < self.dur,
            None => false,
        }
    }
}
