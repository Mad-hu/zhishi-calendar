//! 绘制辅助层：字体管理、文本测量与定位、圆角/渐变/阴影、SVG 图标几何绘制。

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use windows_canvas::{
    CapStyle, ColorF, DrawingSession, Ellipse, GradientStop, GpuDevice, LineJoin, Matrix3x2, Path,
    PathBuilder, PathFigure, Rect, RoundedRect, StrokeStyle, StrokeStyleBuilder, Vector2,
};
use windows_text::{
    FontFeature, FontWeight, LineSpacing, TextFormat, TextLayout, Trimming, WordWrapping,
};

use crate::icons::{Cmd, Icon};
use crate::theme;

/// 常用字重（CSS font-weight 数值）。
pub const W_NORMAL: windows_text::FontWeight = windows_text::FontWeight::NORMAL;
pub const W_LIGHT: windows_text::FontWeight = windows_text::FontWeight(300);
pub const W_MEDIUM: windows_text::FontWeight = windows_text::FontWeight(500);
pub const W_SEMI: windows_text::FontWeight = windows_text::FontWeight(600);
pub const W_BOLD: windows_text::FontWeight = windows_text::FontWeight::BOLD;

/// 任意字重。
pub const fn fw(v: u16) -> windows_text::FontWeight {
    windows_text::FontWeight(v)
}

// ---------------------------------------------------------------------------
// 文字样式与字体缓存
// ---------------------------------------------------------------------------

/// CSS 文本样式：family / font-size / font-weight / line-height(px, 0 = normal) / letter-spacing / tabular-nums
#[derive(Clone, Copy, Debug)]
pub struct Ts {
    pub fam: &'static str,
    pub size: f32,
    pub weight: FontWeight,
    pub lh: f32,
    pub ls: f32,
    pub tabular: bool,
}

impl Ts {
    pub const fn new(size: f32, weight: FontWeight, lh: f32) -> Self {
        Self {
            fam: "Segoe UI",
            size,
            weight,
            lh,
            ls: 0.0,
            tabular: false,
        }
    }
    pub const fn tab(self) -> Self {
        Self { tabular: true, ..self }
    }
    pub const fn fam(self, fam: &'static str) -> Self {
        Self { fam, ..self }
    }
    pub const fn ls(self, ls: f32) -> Self {
        Self { ls, ..self }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct FmtKey {
    fam: &'static str,
    size: u32,
    weight: u16,
    lh: i32,
    trim: bool,
    wrap: bool,
    tab: bool,
}

pub struct Fonts {
    map: RefCell<HashMap<FmtKey, Rc<TextFormat>>>,
    natural: RefCell<HashMap<(&'static str, u32, u16), f32>>,
    /// 字符串布局缓存（仅无截断、不限宽时启用）。
    layouts: RefCell<HashMap<(FmtKey, String), Rc<TextLayout>>>,
    /// 单字符布局缓存（用于手写 letter-spacing）。
    chars: RefCell<HashMap<(FmtKey, char), Rc<TextLayout>>>,
}

impl Fonts {
    pub fn new() -> Self {
        Self {
            map: RefCell::new(HashMap::new()),
            natural: RefCell::new(HashMap::new()),
            layouts: RefCell::new(HashMap::new()),
            chars: RefCell::new(HashMap::new()),
        }
    }

    fn default_height(&self, fam: &'static str, size: f32, weight: FontWeight) -> f32 {
        let k = (fam, (size * 100.0) as u32, weight.0);
        if let Some(v) = self.natural.borrow().get(&k) {
            return *v;
        }
        let fmt = TextFormat::new(fam, size)
            .with_weight(weight)
            .with_word_wrapping(WordWrapping::NoWrap)
            .with_locale("zh-CN");
        let l = TextLayout::new("国Ag", &fmt, 10000.0, 10000.0);
        let h = l.metrics().height.max(1.0);
        self.natural.borrow_mut().insert(k, h);
        h
    }

    /// 按「样式 → 文字大小」全局缩放系数生成实际排版样式（字号与行高同比例缩放）。
    fn scaled(ts: &Ts) -> Ts {
        let k = crate::theme::eff_text_size() as f32 / 100.0;
        if (k - 1.0).abs() < 0.001 {
            return *ts;
        }
        Ts {
            size: ts.size * k,
            lh: if ts.lh > 0.0 { ts.lh * k } else { 0.0 },
            ls: ts.ls * k,
            ..*ts
        }
    }

    fn key(ts: &Ts, trim: bool, wrap: bool) -> FmtKey {
        FmtKey {
            fam: ts.fam,
            size: (ts.size * 100.0).round() as u32,
            weight: ts.weight.0,
            lh: (ts.lh * 100.0).round() as i32,
            trim,
            wrap,
            tab: ts.tabular,
        }
    }

    fn format(&self, ts: &Ts, trim: bool, wrap: bool) -> Rc<TextFormat> {
        let key = Self::key(ts, trim, wrap);
        if let Some(f) = self.map.borrow().get(&key) {
            return f.clone();
        }
        let mut f = TextFormat::new(ts.fam, ts.size)
            .with_weight(ts.weight)
            .with_word_wrapping(if wrap { WordWrapping::Wrap } else { WordWrapping::NoWrap })
            .with_locale("zh-CN");
        if trim {
            f = f.with_trimming(Trimming::Character);
        }
        if ts.lh > 0.0 {
            let nat = self.default_height(ts.fam, ts.size, ts.weight);
            f = f.with_line_spacing(LineSpacing::Proportional(ts.lh / nat));
        }
        let rc = Rc::new(f);
        self.map.borrow_mut().insert(key, rc.clone());
        rc
    }

    fn make_layout(&self, ts: &Ts, text: &str, max_w: Option<f32>, trim: bool, wrap: bool) -> TextLayout {
        let fmt = self.format(ts, trim, wrap);
        let w = max_w.unwrap_or(10000.0);
        let mut l = TextLayout::new(text, &fmt, w, 4000.0);
        if ts.tabular {
            l.set_font_features(.., &[FontFeature::new(b"tnum", 1)]);
        }
        l
    }

    /// 构建文本布局（不缓存，`max_w = None` 表示不限宽）。
    pub fn layout(&self, ts: &Ts, text: &str, max_w: Option<f32>, trim: bool) -> TextLayout {
        let ts = Self::scaled(ts);
        self.make_layout(&ts, text, max_w, trim, false)
    }

    /// 自动换行布局（用于段落说明文字）。
    pub fn layout_wrap(&self, ts: &Ts, text: &str, max_w: f32) -> TextLayout {
        let ts = Self::scaled(ts);
        self.make_layout(&ts, text, Some(max_w), false, true)
    }

    /// 取缓存的单行布局（仅无截断、不限宽）。
    fn cached_layout(&self, ts: &Ts, text: &str) -> Rc<TextLayout> {
        let ts = Self::scaled(ts);
        self.cached_layout_raw(&ts, text)
    }

    fn cached_layout_raw(&self, ts: &Ts, text: &str) -> Rc<TextLayout> {
        let key = (Self::key(ts, false, false), text.to_owned());
        if let Some(l) = self.layouts.borrow().get(&key) {
            return l.clone();
        }
        let rc = Rc::new(self.make_layout(ts, text, None, false, false));
        self.layouts.borrow_mut().insert(key, rc.clone());
        rc
    }

    fn cached_char(&self, ts: &Ts, ch: char) -> Rc<TextLayout> {
        let ts = Self::scaled(ts);
        self.cached_char_raw(&ts, ch)
    }

    fn cached_char_raw(&self, ts: &Ts, ch: char) -> Rc<TextLayout> {
        let key = (Self::key(ts, false, false), ch);
        if let Some(l) = self.chars.borrow().get(&key) {
            return l.clone();
        }
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        let rc = Rc::new(self.make_layout(ts, s, None, false, false));
        self.chars.borrow_mut().insert(key, rc.clone());
        rc
    }

    /// 需要手写逐字符排版（CSS letter-spacing != 0）。
    fn manual_spacing(&self, ts: &Ts) -> bool {
        ts.ls != 0.0
    }

    /// 带字间距的文本宽度：每个字符推进 (字符宽 + ls)，与 CSS 一致（含末尾 spacing）。
    pub fn spaced_width(&self, ts: &Ts, text: &str) -> f32 {
        let ts = Self::scaled(ts);
        self.spaced_width_raw(&ts, text)
    }

    fn spaced_width_raw(&self, ts: &Ts, text: &str) -> f32 {
        let mut w = 0.0;
        for ch in text.chars() {
            w += self.cached_char_raw(ts, ch).metrics().width_including_trailing_whitespace + ts.ls;
        }
        w
    }

    /// 测量单行文本的（宽度, 行高）。
    pub fn measure(&self, ts: &Ts, text: &str) -> (f32, f32) {
        let ts = Self::scaled(ts);
        if text.is_empty() {
            return (0.0, if ts.lh > 0.0 { ts.lh } else { self.default_height(ts.fam, ts.size, ts.weight) });
        }
        if self.manual_spacing(&ts) {
            let h = self.cached_char_raw(&ts, '\u{56fd}').metrics().height;
            return (self.spaced_width_raw(&ts, text), h);
        }
        let l = self.cached_layout_raw(&ts, text);
        let m = l.metrics();
        (m.width, m.height)
    }
}

// 让 Fonts 在 App 里按值持有
impl Default for Fonts {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Painter
// ---------------------------------------------------------------------------

pub struct Painter<'a> {
    pub device: &'a GpuDevice,
    pub fonts: Fonts,
    stroke_round: StrokeStyle,
    stroke_flat: StrokeStyle,
    icon_cache: RefCell<HashMap<usize, Rc<Vec<Option<Path>>>>>,
    /// 全局透明度乘数（用于整体淡入淡出）
    alpha: Cell<f32>,
}

impl<'a> Painter<'a> {
    pub fn new(device: &'a GpuDevice) -> Self {
        let stroke_round = device
            .create_stroke_style(
                &StrokeStyleBuilder::new()
                    .caps(CapStyle::Round)
                    .line_join(LineJoin::Round),
            )
            .expect("stroke style");
        let stroke_flat = device
            .create_stroke_style(&StrokeStyleBuilder::new())
            .expect("stroke style");
        Self {
            device,
            fonts: Fonts::new(),
            stroke_round,
            stroke_flat,
            icon_cache: RefCell::new(HashMap::new()),
            alpha: Cell::new(1.0),
        }
    }

    /// 释放字体排版 / 图标几何缓存（面板长期隐藏时调用以降低常驻内存；再次绘制时自动重建）。
    pub fn release_caches(&self) {
        self.fonts.map.borrow_mut().clear();
        self.fonts.natural.borrow_mut().clear();
        self.fonts.layouts.borrow_mut().clear();
        self.fonts.chars.borrow_mut().clear();
        self.icon_cache.borrow_mut().clear();
    }

    /// 设置全局透明度乘数（0..=1）。
    pub fn set_alpha(&self, a: f32) {
        self.alpha.set(a.clamp(0.0, 1.0));
    }

    /// 当前全局透明度乘数。
    pub fn alpha(&self) -> f32 {
        self.alpha.get()
    }

    /// 按全局透明度缩放颜色 alpha。
    #[inline]
    pub fn col(&self, c: ColorF) -> ColorF {
        let a = self.alpha.get();
        if a >= 0.999 {
            c
        } else {
            ColorF::new(c.r, c.g, c.b, c.a * a)
        }
    }

    // ---------- 文本 ----------

    /// 左对齐绘制，`x/y` 为行盒左上角；返回文本宽度。
    pub fn text(&self, s: &DrawingSession, x: f32, y: f32, text: &str, ts: &Ts, color: ColorF) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let Ok(b) = s.create_solid_brush(self.col(color)) else {
            return 0.0;
        };
        if ts.ls != 0.0 {
            let k = crate::theme::eff_text_size() as f32 / 100.0;
            let mut cx = x;
            for ch in text.chars() {
                let l = self.fonts.cached_char(ts, ch);
                s.draw_text_layout(Vector2::new(cx, y), &l, &b);
                cx += l.metrics().width_including_trailing_whitespace + ts.ls * k;
            }
            cx - x
        } else {
            let l = self.fonts.cached_layout(ts, text);
            s.draw_text_layout(Vector2::new(x, y), &l, &b);
            l.metrics().width
        }
    }

    /// 以 `x` 为中心水平居中绘制。
    pub fn text_center(&self, s: &DrawingSession, cx: f32, y: f32, text: &str, ts: &Ts, color: ColorF) -> f32 {
        let w = self.text_width(ts, text);
        self.text(s, cx - w / 2.0, y, text, ts, color);
        w
    }

    /// 以 `right` 为右边界右对齐绘制。
    pub fn text_right(&self, s: &DrawingSession, right: f32, y: f32, text: &str, ts: &Ts, color: ColorF) -> f32 {
        let w = self.text_width(ts, text);
        self.text(s, right - w, y, text, ts, color);
        w
    }

    /// 指定宽度内绘制，超出部分以省略号截断（对应 CSS text-overflow:ellipsis）。
    pub fn text_trim(&self, s: &DrawingSession, x: f32, y: f32, max_w: f32, text: &str, ts: &Ts, color: ColorF) -> f32 {
        if text.is_empty() || max_w <= 0.0 {
            return 0.0;
        }
        let l = self.fonts.layout(ts, text, Some(max_w), true);
        let w = l.metrics().width;
        if let Ok(b) = s.create_solid_brush(self.col(color)) {
            s.draw_text_layout(Vector2::new(x, y), &l, &b);
        }
        w
    }

    /// 测量单行文本（含末尾空格）的宽度，用于 `label + 空格 + value` 的 inline 排布。
    pub fn text_width_full(&self, ts: &Ts, text: &str) -> f32 {
        if ts.ls != 0.0 {
            self.fonts.spaced_width(ts, text)
        } else {
            self.fonts.cached_layout(ts, text).metrics().width_including_trailing_whitespace
        }
    }

    pub fn text_width(&self, ts: &Ts, text: &str) -> f32 {
        self.fonts.measure(ts, text).0
    }

    /// 单行文本每个字符边界的推进宽度（长度 = 字符数 + 1，含末尾空格），
    /// 用于输入框光标定位、选区高亮与横向滚动。
    pub fn text_char_xs(&self, ts: &Ts, text: &str) -> Vec<f32> {
        let mut xs = Vec::with_capacity(text.chars().count() + 1);
        let mut x = 0.0f32;
        xs.push(0.0);
        let k = crate::theme::eff_text_size() as f32 / 100.0;
        for ch in text.chars() {
            x += self.fonts.cached_char(ts, ch).metrics().width_including_trailing_whitespace + ts.ls * k;
            xs.push(x);
        }
        xs
    }

    /// 在裁剪矩形内绘制完整单行文本（不截断，可配合水平滚动偏移）。
    pub fn text_clip(&self, s: &DrawingSession, clip: Rect, x: f32, y: f32, text: &str, ts: &Ts, color: ColorF) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let Ok(b) = s.create_solid_brush(self.col(color)) else {
            return 0.0;
        };
        let l = self.fonts.cached_layout(ts, text);
        s.with_clip(&clip, || {
            s.draw_text_layout(Vector2::new(x, y), &l, &b);
        });
        l.metrics().width_including_trailing_whitespace
    }

    pub fn text_height(&self, ts: &Ts) -> f32 {
        self.fonts.measure(ts, "").1
    }

    /// 自动换行的段落（按 `\n` 分段，段内由 DirectWrite 折行），返回占用高度。
    pub fn text_wrap(
        &self,
        s: &DrawingSession,
        x: f32,
        y: f32,
        max_w: f32,
        text: &str,
        ts: &Ts,
        color: ColorF,
        line_h: f32,
    ) -> f32 {
        if let Ok(b) = s.create_solid_brush(self.col(color)) {
            let mut cy = y;
            for line in text.split('\n') {
                if line.is_empty() {
                    cy += line_h;
                    continue;
                }
                let l = self.fonts.layout_wrap(ts, line, max_w);
                let m = l.metrics();
                s.draw_text_layout(Vector2::new(x, cy), &l, &b);
                cy += if m.height > 1.0 { m.height } else { line_h };
            }
            cy - y
        } else {
            line_h
        }
    }

    // ---------- 基本图形 ----------

    pub fn fill_rect(&self, s: &DrawingSession, x: f32, y: f32, w: f32, h: f32, c: ColorF) {
        if let Ok(b) = s.create_solid_brush(self.col(c)) {
            s.fill_rect(&Rect::from_xywh(x, y, w, h), &b);
        }
    }

    pub fn fill_rrect(&self, s: &DrawingSession, x: f32, y: f32, w: f32, h: f32, r: f32, c: ColorF) {
        let rr = RoundedRect::uniform(Rect::from_xywh(x, y, w, h), r);
        if let Ok(b) = s.create_solid_brush(self.col(c)) {
            s.fill_rounded_rect(&rr, &b);
        }
    }

    pub fn stroke_rrect(&self, s: &DrawingSession, x: f32, y: f32, w: f32, h: f32, r: f32, c: ColorF, width: f32) {
        let rr = RoundedRect::uniform(Rect::from_xywh(x, y, w, h), r);
        if let Ok(b) = s.create_solid_brush(self.col(c)) {
            s.draw_rounded_rect(&rr, &b, width);
        }
    }

    /// 内描边（对应 CSS inset box-shadow 0 0 0 w color）。
    pub fn inset_border(&self, s: &DrawingSession, x: f32, y: f32, w: f32, h: f32, r: f32, c: ColorF, width: f32) {
        self.stroke_rrect(s, x + width / 2.0, y + width / 2.0, w - width, h - width, (r - width / 2.0).max(0.0), c, width);
    }

    pub fn fill_ellipse(&self, s: &DrawingSession, cx: f32, cy: f32, rx: f32, ry: f32, c: ColorF) {
        let e = Ellipse {
            center: Vector2::new(cx, cy),
            radius_x: rx,
            radius_y: ry,
        };
        if let Ok(b) = s.create_solid_brush(self.col(c)) {
            s.fill_ellipse(&e, &b);
        }
    }

    pub fn stroke_circle(&self, s: &DrawingSession, cx: f32, cy: f32, r: f32, c: ColorF, width: f32) {
        let e = Ellipse {
            center: Vector2::new(cx, cy),
            radius_x: r,
            radius_y: r,
        };
        if let Ok(b) = s.create_solid_brush(self.col(c)) {
            s.draw_ellipse(&e, &b, width);
        }
    }

    /// CSS 角度（deg）：0° 朝上，90° 朝右。返回渐变线两端点（相对盒子左上角）。
    pub fn linear_points(w: f32, h: f32, deg: f32) -> (Vector2, Vector2) {
        let th = deg.to_radians();
        let (dx, dy) = (th.sin(), -th.cos());
        let len = (w * dx).abs() + (h * dy).abs();
        let (cx, cy) = (w / 2.0, h / 2.0);
        (
            Vector2::new(cx - dx * len / 2.0, cy - dy * len / 2.0),
            Vector2::new(cx + dx * len / 2.0, cy + dy * len / 2.0),
        )
    }

    pub fn fill_rrect_linear(
        &self,
        s: &DrawingSession,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        deg: f32,
        stops: &[(f32, ColorF)],
    ) {
        let (p0, p1) = Self::linear_points(w, h, deg);
        let st: Vec<GradientStop> = stops.iter().map(|(p, c)| GradientStop::new(*p, self.col(*c))).collect();
        let brush = s.create_linear_gradient(
            Vector2::new(x + p0.x, y + p0.y),
            Vector2::new(x + p1.x, y + p1.y),
            &st,
        );
        if let Ok(b) = brush {
            let rr = RoundedRect::uniform(Rect::from_xywh(x, y, w, h), r);
            s.fill_rounded_rect(&rr, &b);
        }
    }

    pub fn fill_rect_radial(
        &self,
        s: &DrawingSession,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        center: Vector2,
        rx: f32,
        ry: f32,
        stops: &[(f32, ColorF)],
    ) {
        let st: Vec<GradientStop> = stops.iter().map(|(p, c)| GradientStop::new(*p, self.col(*c))).collect();
        if let Ok(b) = s.create_radial_gradient(center, rx, ry, &st) {
            let rr = RoundedRect::uniform(Rect::from_xywh(x, y, w, h), r);
            s.fill_rounded_rect(&rr, &b);
        }
    }

    /// 在已裁剪的区域内叠加一层径向渐变色（用于天空/卡片的多层背景）。
    pub fn overlay_radial(
        &self,
        s: &DrawingSession,
        clip: Rect,
        center: Vector2,
        rx: f32,
        ry: f32,
        stops: &[(f32, ColorF)],
    ) {
        let st: Vec<GradientStop> = stops.iter().map(|(p, c)| GradientStop::new(*p, self.col(*c))).collect();
        if let Ok(b) = s.create_radial_gradient(center, rx, ry, &st) {
            s.fill_rect(&clip, &b);
        }
    }

    /// 模拟 CSS 外阴影：用多层等距扩张的半透明圆角矩形近似高斯衰减。
    /// `spread` 为向外扩张半径（px），`dy` 为向下偏移，`color` 含最终透明度。
    pub fn shadow_rrect(
        &self,
        s: &DrawingSession,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        spread: f32,
        dy: f32,
        color: ColorF,
    ) {
        let steps = 14;
        for i in 0..steps {
            let t = (i as f32 + 0.5) / steps as f32;
            let grow = spread * t;
            // 近似高斯：边缘处最强，向外指数衰减
            let a = color.a * (1.0 - t).powf(2.2) * (1.0 / steps as f32) * 2.2;
            let c = ColorF::new(color.r, color.g, color.b, a);
            self.fill_rrect(s, x - grow, y - grow + dy, w + grow * 2.0, h + grow * 2.0, r + grow, c);
        }
    }

    // ---------- 图标 ----------

    fn icon_paths(&self, icon: &Icon) -> Rc<Vec<Option<Path>>> {
        let key = icon as *const Icon as usize;
        if let Some(v) = self.icon_cache.borrow().get(&key) {
            return v.clone();
        }
        let paths: Vec<Option<Path>> = icon
            .shapes
            .iter()
            .map(|sh| build_path(self.device, sh.cmds))
            .collect();
        let rc = Rc::new(paths);
        self.icon_cache.borrow_mut().insert(key, rc.clone());
        rc
    }

    /// 以 (x, y) 为左上角、边长 `size` 绘制图标。
    pub fn icon(&self, s: &DrawingSession, icon: &Icon, x: f32, y: f32, size: f32, current: ColorF) {
        let scale = size / icon.vb;
        let paths = self.icon_paths(icon);
        let prev = s.transform();
        let m = Matrix3x2 {
            m11: scale,
            m12: 0.0,
            m21: 0.0,
            m22: scale,
            m31: x,
            m32: y,
        };
        s.set_transform(&(m * prev));
        for (i, sh) in icon.shapes.iter().enumerate() {
            let Some(Some(path)) = paths.get(i) else { continue };
            if let Some(f) = sh.fill {
                let mut c = if f == 0 { current } else { theme::argb(f) };
                c.a *= sh.opacity;
                if let Ok(b) = s.create_solid_brush(self.col(c)) {
                    s.fill_path(path, &b);
                }
            }
            if let Some(stroke) = sh.stroke {
                let mut c = if stroke == 0 { current } else { theme::argb(stroke) };
                c.a *= sh.opacity;
                if let Ok(b) = s.create_solid_brush(self.col(c)) {
                    if sh.round_cap {
                        s.draw_path_styled(path, &b, sh.width, &self.stroke_round);
                    } else {
                        s.draw_path_styled(path, &b, sh.width, &self.stroke_flat);
                    }
                }
            }
        }
        s.set_transform(&prev);
    }

    /// 用给定缩放/偏移完整绘制图标（用于图标旋转 180° 等场景）。
    pub fn icon_rotated(&self, s: &DrawingSession, icon: &Icon, cx: f32, cy: f32, size: f32, angle_deg: f32, current: ColorF) {
        let prev = s.transform();
        let (sn, cs) = angle_deg.to_radians().sin_cos();
        let rot = Matrix3x2 {
            m11: cs,
            m12: sn,
            m21: -sn,
            m22: cs,
            m31: 0.0,
            m32: 0.0,
        };
        // 行向量约定：p' = p * M（先乘左边的矩阵）。先把原点移到图标中心，旋转，再移到 (cx, cy)。
        let m = Matrix3x2::translation(-size / 2.0, -size / 2.0) * rot * Matrix3x2::translation(cx, cy);
        s.set_transform(&(m * prev));
        // 去掉 translate，让 icon 按 (0,0) 左上角绘制
        self.icon(s, icon, 0.0, 0.0, size, current);
        s.set_transform(&prev);
    }
    // ---------- 路径与折线 ----------

    /// 顶部两角为圆角、底部直角的矩形路径（用于天气弹窗 hero 区域）。
    pub fn fill_round_top_linear(
        &self,
        s: &DrawingSession,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        p0: Vector2,
        p1: Vector2,
        stops: &[(f32, ColorF)],
    ) {
        let st: Vec<GradientStop> = stops.iter().map(|(p, c)| GradientStop::new(*p, self.col(*c))).collect();
        let Some(path) = round_top_path(self.device, x, y, w, h, r) else { return };
        if let Ok(b) = s.create_linear_gradient(p0, p1, &st) {
            s.fill_path(&path, &b);
        }
    }

    pub fn fill_round_top_radial(
        &self,
        s: &DrawingSession,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        center: Vector2,
        rx: f32,
        ry: f32,
        stops: &[(f32, ColorF)],
    ) {
        let st: Vec<GradientStop> = stops.iter().map(|(p, c)| GradientStop::new(*p, self.col(*c))).collect();
        let Some(path) = round_top_path(self.device, x, y, w, h, r) else { return };
        if let Ok(b) = s.create_radial_gradient(center, rx, ry, &st) {
            s.fill_path(&path, &b);
        }
    }

    pub fn fill_round_top(&self, s: &DrawingSession, x: f32, y: f32, w: f32, h: f32, r: f32, c: ColorF) {
        let Some(path) = round_top_path(self.device, x, y, w, h, r) else { return };
        if let Ok(b) = s.create_solid_brush(self.col(c)) {
            s.fill_path(&path, &b);
        }
    }

    /// 折线（圆角连接，用于温度走势图）。
    pub fn polyline(&self, s: &DrawingSession, pts: &[Vector2], c: ColorF, width: f32) {
        if pts.len() < 2 {
            return;
        }
        let Ok(builder) = PathBuilder::new(self.device) else { return };
        let mut fig = builder.begin(pts[0]);
        for p in &pts[1..] {
            fig = fig.line_to(*p);
        }
        let builder = fig.end_open();
        let Ok(path) = builder.build() else { return };
        if let Ok(b) = s.create_solid_brush(self.col(c)) {
            s.draw_path_styled(&path, &b, width, &self.stroke_round);
        }
    }
}

/// 顶部圆角、底部直角的矩形路径。
fn round_top_path(device: &GpuDevice, x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h);
    let k = 0.552_284_8 * r;
    let builder = PathBuilder::new(device).ok()?;
    let fig = builder.begin(Vector2::new(x + r, y));
    let fig = fig
        .line_to(Vector2::new(x + w - r, y))
        .bezier_to(
            Vector2::new(x + w - r + k, y),
            Vector2::new(x + w, y + r - k),
            Vector2::new(x + w, y + r),
        )
        .line_to(Vector2::new(x + w, y + h))
        .line_to(Vector2::new(x, y + h))
        .line_to(Vector2::new(x, y + r))
        .bezier_to(
            Vector2::new(x, y + r - k),
            Vector2::new(x + r - k, y),
            Vector2::new(x + r, y),
        );
    fig.close().build().ok()
}

fn build_path(device: &GpuDevice, cmds: &[Cmd]) -> Option<Path> {
    let mut builder = Some(PathBuilder::new(device).ok()?);
    let mut fig: Option<PathFigure> = None;
    for c in cmds {
        match c.op {
            0 => {
                if let Some(f) = fig.take() {
                    builder = Some(f.end_open());
                }
                let b = builder.take()?;
                fig = Some(b.begin(Vector2::new(c.v[0], c.v[1])));
            }
            1 => {
                if let Some(f) = fig.take() {
                    fig = Some(f.line_to(Vector2::new(c.v[0], c.v[1])));
                }
            }
            2 => {
                if let Some(f) = fig.take() {
                    fig = Some(f.bezier_to(
                        Vector2::new(c.v[0], c.v[1]),
                        Vector2::new(c.v[2], c.v[3]),
                        Vector2::new(c.v[4], c.v[5]),
                    ));
                }
            }
            3 => {
                if let Some(f) = fig.take() {
                    builder = Some(f.close());
                }
            }
            _ => {}
        }
    }
    if let Some(f) = fig.take() {
        builder = Some(f.end_open());
    }
    builder?.build().ok()
}
