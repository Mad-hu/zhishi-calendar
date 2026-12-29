//! 界面状态与绘制：主面板（标题栏 / 天气+时间 / 月历 / 黄历）按 index.html 的 CSS 1:1 还原。

use std::cell::RefCell;

use windows_canvas::{ColorF, DrawingSession, Matrix3x2, Rect, Vector2};
use windows_text::FontWeight;

use crate::anim::{ease_out, Fade, OneShot};
use crate::calendar::{self, Almanac, Date, SubKind, WEEK};
use crate::gfx::{Painter, Ts};
use crate::icons;
use crate::interact::{Act, Hot};
use crate::theme::*;
use crate::ui_settings::{self, Settings, WxMode};
use crate::update::UpdateUi;
use crate::ui_wx::{self, WxTab};
use crate::wx::{self, WxData};

/// 主窗口透明圆角半径（背景、外框、弹窗遮罩与命中测试共用同一半径）
pub const PANEL_CORNER_R: f32 = 10.0;
pub const PANEL_W: f32 = 372.0;
pub const PANEL_H: f32 = 668.0;
/// 左右布局面板宽度（屏幕高度不足时启用：左列时间+黄历，右列日历）
pub const PANEL_W_LAND: f32 = 744.0;
/// 左右布局：黄历卡片顶部 y
const ALMANAC_TOP_LAND: f32 = 140.0;
/// 左右布局：日历区域顶部 y（日历内部以 128.5 为头部 y，平移后落在该位置）
const CAL_TOP_LAND: f32 = 40.0;
/// 左右布局：6 行月历底部的自然面板高度（不再为弹窗预留整块底部空白）
const PANEL_H_LAND_CAL: f32 = CAL_TOP_LAND - 128.5 + 186.5 + 6.0 * 42.0 + 5.0 * 2.0 + 12.0;

pub const WEIGHT_NORMAL: FontWeight = FontWeight::NORMAL;
pub const WEIGHT_MEDIUM: FontWeight = FontWeight(500);
pub const WEIGHT_SEMI: FontWeight = FontWeight(600);
pub const WEIGHT_BOLD: FontWeight = FontWeight::BOLD;

/// `YYYY-MM-DD` 日期键（与记事插件 JSON 的日期键一致）。
pub fn day_key(d: Date) -> String {
    format!("{:04}-{:02}-{:02}", d.y, d.m, d.d)
}

// ---------------------------------------------------------------------------
// 状态
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub enum WxView {
    /// 正在获取 / 定位中（显示“正在获取天气…”与占位图标）
    Loading { city: String },
    /// 获取失败：图标占位 + 错误提示
    Error { city: String, msg: String },
    /// 已获取到天气数据
    Ok(WxData),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PickerKind {
    Year,
    Month,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Picker {
    pub kind: PickerKind,
    /// 年份面板每页 12 年的起始年
    pub base: i32,
}

/// 天气详情弹窗的运行时状态（打开即存在）。
pub struct WxModal {
    pub tab: WxTab,
    pub anim: OneShot,
    pub spin: Option<f64>,
}

/// 日历格子悬停气泡：当天事项摘要（由宿主向插件查询后填充）。
#[derive(Clone, Debug)]
pub struct EvTip {
    pub date: Date,
    pub open_count: usize,
    pub done_count: usize,
    /// (标题, 类型, 时间)
    pub items: Vec<(String, String, String)>,
}

#[derive(Clone)]
pub struct Cell {
    pub date: Date,
    pub out: bool,
    pub today: bool,
    pub selected: bool,
    pub num: String,
    pub sub: String,
    pub kind: SubKind,
    /// 休/班角标：Some(true)=休，Some(false)=班
    pub tag: Option<bool>,
}

pub struct Ui {
    pub today: Date,
    pub view_y: i32,
    /// 1..=12
    pub view_m: u32,
    pub selected: Date,
    pub hms: (u32, u32, u32),
    pub wx: WxView,
    pub wx_tab: WxTab,
    /// 是否显示悬停天气卡（交互命中时开启；离屏截图也用它）
    pub hover_wx: bool,
    /// 年月选择器
    pub picker: Option<Picker>,
    /// 设置覆盖层
    pub settings: Option<Settings>,
    /// 自定义皮肤图片上传/读取失败的提示信息（显示在皮肤页自定义卡片中）
    pub skin_err: Option<String>,
    /// 天气详情弹窗
    pub wxw: Option<WxModal>,

    // 交互与动画状态
    pub now: f64,
    pub pointer: (f32, f32),
    pub hover: Option<Hot>,
    pub hov: Vec<(Hot, f32)>,
    pub hots: RefCell<Vec<(Hot, Rect)>>,
    pub pop: OneShot,
    pub picker_anim: OneShot,
    pub settings_anim: OneShot,
    pub al_anim: OneShot,
    pub wxc: Fade,
    pub down: Option<Hot>,
    pub dragging: bool,
    /// 视图侧天气配置（由宿主/控制器同步）
    pub wx_mode: WxMode,
    pub city_name: String,
    pub geo_failed: bool,
    /// 开机自动启动开关（与设置项同步）
    pub auto_start: bool,
    /// 是否显示系统托盘图标（与设置项同步）
    pub tray_icon: bool,
    /// 功能页「重载配置」按钮反馈提示的有效截止时间（`ui.now` 秒数）
    pub cfg_reload_flash_until: f64,
    /// 功能页「重载待办数据」按钮反馈提示的有效截止时间（`ui.now` 秒数）
    pub notes_reload_flash_until: f64,
    /// 「记事」插件是否已启用并成功加载
    pub events_on: bool,
    /// 插件运行状态说明（设置→功能 展示，如「已加载 · 约 603 KB」/「未加载 · 0 占用」）
    pub ev_mem: String,
    /// 插件内的记事条数
    pub ev_count: usize,
    /// 日历格子右上角徽标：`YYYY-MM-DD` → 当天未完成记事数
    pub ev_counts: std::collections::HashMap<String, u32>,
    /// 当前悬停日期的事项气泡内容（无则不显示）
    pub ev_tip: Option<EvTip>,
    /// 格子徽标命中区（绘制时刷新）：(日期键, 矩形)
    pub ev_badge_rects: RefCell<Vec<(String, Rect)>>,
    /// 整点报时配置（设置→功能）
    pub chime: crate::evui::ChimeCfg,
    /// 提示音试听正在播放（设置→功能 试听按钮显示「停止」）
    pub sound_playing: bool,
    /// 试听播放截止时刻（`now` 时间轴，秒）
    pub sound_until: f64,
    /// 全天事项默认提醒时刻 `HH:MM`
    pub default_time: String,
    /// 自动更新状态（关于页「软件更新」行与标题栏提示点）
    pub update: UpdateUi,
    /// 外观偏好：0=跟随系统 1=浅色 2=深色
    pub theme: u8,
    /// 布局偏好：0=自动 1=竖版 2=左右
    pub layout: u8,
    /// 高度不足时的左右布局
    pub landscape: bool,
    /// 设置页内容可滚动的最大距离（绘制时更新，供滚轮事件限制范围）
    pub settings_max_scroll: std::cell::Cell<f32>,
    /// 分区域绘制时的命中区偏移（与图形平移保持一致）
    pub hot_off: std::cell::Cell<(f32, f32)>,
    pub(crate) search_due: Option<f64>,
    pub(crate) search_q: String,
    pub(crate) acts: Vec<Act>,

    // 派生显示数据（rebuild 时刷新）
    pub clock_date: String,
    pub clock_sub: String,
    pub year_label: String,
    pub month_label: String,
    pub cells: Vec<Cell>,
    pub al_title: String,
    pub al: Almanac,
}

impl Ui {
    pub fn new(today: Date, hms: (u32, u32, u32)) -> Self {
        let mut ui = Self {
            today,
            view_y: today.y,
            view_m: today.m,
            selected: today,
            hms,
            wx: WxView::Loading { city: "北京".into() },
            wx_tab: WxTab::Daily,
            hover_wx: false,
            picker: None,
            settings: None,
            skin_err: None,
            wxw: None,
            now: 0.0,
            pointer: (-1.0, -1.0),
            hover: None,
            hov: Vec::new(),
            hots: RefCell::new(Vec::new()),
            pop: OneShot::new(0.22),
            picker_anim: OneShot::new(0.16),
            settings_anim: OneShot::new(0.18),
            al_anim: OneShot::new(0.2),
            wxc: Fade::new(),
            down: None,
            dragging: false,
            wx_mode: WxMode::Auto,
            city_name: "北京".into(),
            geo_failed: false,
            auto_start: true,
            tray_icon: true,
            cfg_reload_flash_until: 0.0,
            notes_reload_flash_until: 0.0,
            events_on: false,
            ev_mem: "未加载 · 0 占用".into(),
            ev_count: 0,
            ev_counts: std::collections::HashMap::new(),
            ev_tip: None,
            ev_badge_rects: RefCell::new(Vec::new()),
            chime: crate::evui::ChimeCfg::default(),
            sound_playing: false,
            sound_until: 0.0,
            default_time: "09:00".into(),
            update: UpdateUi::Idle,
            theme: 0,
            layout: 0,
            landscape: false,
            settings_max_scroll: std::cell::Cell::new(0.0),
            hot_off: std::cell::Cell::new((0.0, 0.0)),
            search_due: None,
            search_q: String::new(),
            acts: Vec::new(),
            clock_date: String::new(),
            clock_sub: String::new(),
            year_label: String::new(),
            month_label: String::new(),
            cells: Vec::new(),
            al_title: String::new(),
            al: calendar::almanac(today),
        };
        ui.rebuild();
        ui
    }

    /// 当前布局下的面板宽度。
    pub fn panel_w(&self) -> f32 {
        if self.landscape {
            PANEL_W_LAND
        } else {
            PANEL_W
        }
    }

    /// 坐标是否落在某天的记事数字徽标热区内；命中时返回日期键。
    pub fn badge_at(&self, x: f32, y: f32) -> Option<String> {
        let rects = self.ev_badge_rects.borrow();
        for (k, r) in rects.iter().rev() {
            if x >= r.left && y >= r.top && x < r.right && y < r.bottom {
                return Some(k.clone());
            }
        }
        None
    }

    /// 重新计算与日期/视图/选中相关的所有显示文本（耗时约几十毫秒，仅在状态变化时调用）。
    pub fn rebuild(&mut self) {
        // 顶部时钟的日期与农历倒计时
        self.clock_date = format!(
            "{}年{}月{}日 {}",
            self.today.y, self.today.m, self.today.d, WEEK[self.today.weekday_sun0() as usize]
        );
        let info = calendar::day_info(self.today);
        let mut sub = format!("农历{}{}", info.lunar_month_cn(), info.lunar_day_name());
        if let Some((name, days)) = calendar::next_major_festival(self.today) {
            let cd = if days == 0 {
                format!("今天是 {name}")
            } else {
                format!("距 {name} {days} 天")
            };
            sub.push_str(" · ");
            sub.push_str(&cd);
        }
        self.clock_sub = sub;

        // 年月标题
        self.year_label = format!("{}年", self.view_y);
        self.month_label = format!("{}月", self.view_m);

        // 42 格月历（周一为首列）
        self.cells.clear();
        let first = Date::new(self.view_y, self.view_m, 1);
        let first_dow = first.weekday_mon0() as i64;
        for i in 0..42i64 {
            let d = first.add_days(i - first_dow);
            let out = d.m != self.view_m;
            let info = calendar::day_info(d);
            let (sub, kind) = calendar::sub_label(&info, out);
            // 跨月日期同样显示法定休/班（如 1 月初的元旦假期）
            let tag = if info.is_rest {
                Some(true)
            } else if info.is_work {
                Some(false)
            } else {
                None
            };
            self.cells.push(Cell {
                date: d,
                out,
                today: d == self.today,
                selected: d == self.selected,
                num: d.d.to_string(),
                sub,
                kind,
                tag,
            });
        }

        // 黄历
        let s = self.selected;
        let sinfo = calendar::day_info(s);
        self.al_title = format!(
            "{}月{}日 {} · {}{}",
            s.m, s.d, WEEK[s.weekday_sun0() as usize], sinfo.lunar_month_cn(), sinfo.lunar_day_name()
        );
        self.al = calendar::almanac(s);
    }
}

// ---------------------------------------------------------------------------
// 绘制
// ---------------------------------------------------------------------------

pub fn draw(p: &Painter, s: &DrawingSession, ui: &Ui) {
    ui.clear_hots();
    let base = s.transform();
    let pw = ui.panel_w();
    let ph = panel_height(p, ui);

    // 主面板入场 pop（.22s ease-out：opacity 0→1、translateY(8px)→0、scale .985→1）
    let pop_p = ui.pop.eased(ui.now);
    if pop_p < 0.9999 {
        let k = 0.985 + 0.015 * pop_p;
        let ty = 8.0 * (1.0 - pop_p);
        let m = Matrix3x2::translation(0.0, ty)
            * Matrix3x2::translation(-pw / 2.0, -ph / 2.0)
            * Matrix3x2::scale(k, k)
            * Matrix3x2::translation(pw / 2.0, ph / 2.0);
        s.set_transform(&(m * base));
        p.set_alpha(pop_p);
    }
    let cur = s.transform();

    draw_panel_bg(p, s, pw, ph);
    draw_titlebar(p, s, ui, pw);
    draw_hero(p, s, ui);
    if ui.landscape {
        // 左右布局：右列日历，左列天气/时间 + 黄历
        draw_section(ui, s, &cur, PANEL_W, CAL_TOP_LAND - 128.5, || draw_calendar(p, s, ui));
        draw_section(ui, s, &cur, 0.0, ALMANAC_TOP_LAND - ALMANAC_TOP, || draw_almanac(p, s, ui));
    } else {
        draw_calendar(p, s, ui);
        draw_almanac(p, s, ui);
    }

    s.set_transform(&base);
    p.set_alpha(1.0);

    // 年月选择器（覆盖在日历上方，z-index 30）
    if let Some(pk) = &ui.picker {
        let pe = ui.picker_anim.eased(ui.now);
        let h = picker_h(pk.kind);
        let cx = 14.0 + 344.0 / 2.0;
        let cy = 166.5 + h / 2.0;
        let k = if ui.picker_anim.start.is_some() { 0.985 + 0.015 * pe } else { 1.0 };
        let ty = if ui.picker_anim.start.is_some() { 8.0 * (1.0 - pe) } else { 0.0 };
        let m = Matrix3x2::translation(-cx, -cy) * Matrix3x2::scale(k, k) * Matrix3x2::translation(cx, cy + ty);
        p.set_alpha(pe);
        let (dx, dy) = if ui.landscape { (PANEL_W, CAL_TOP_LAND - 128.5) } else { (0.0, 0.0) };
        s.set_transform(&(m * Matrix3x2::translation(dx, dy) * base));
        ui.hot_off.set((dx, dy));
        draw_picker(p, s, ui, pk);
        ui.hot_off.set((0.0, 0.0));
        s.set_transform(&base);
        p.set_alpha(1.0);
    }

    // 悬停天气卡（z-index 60）
    let card_vis = ui.hover_wx || ui.wxc.v > 0.001;
    let card_ok = ui.settings.is_none() && ui.wxw.is_none();
    if card_vis && card_ok {
        let ce = if ui.hover_wx { 1.0 } else { ui.wxc.eased() };
        let card_alpha = if ui.hover_wx { 1.0 } else { ui.wxc.v };
        // 悬停卡固定在天气按钮下方；横版使用横向紧凑卡（330×138），整体落在主面板内部，
        // 窗口尺寸绝不随悬停改变（底部贴任务栏定位，改变高度会导致内容位移 → 抖动循环）
        let card_y = 125.5f32;
        let card_x = if ui.landscape { 20.0f32 } else { 18.0f32 };
        let card_w = if ui.landscape { ui_wx::CARD_W_LAND } else { ui_wx::CARD_W };
        let m = if ui.hover_wx {
            Matrix3x2::identity()
        } else {
            let k = 0.985 + 0.015 * ce;
            let ty = -5.0 * (1.0 - ce);
            Matrix3x2::translation(-card_x, -card_y) * Matrix3x2::scale(k, k) * Matrix3x2::translation(card_x, card_y + ty)
        };
        p.set_alpha(card_alpha);
        s.set_transform(&(m * base));
        let land = ui.landscape;
        let ch = match &ui.wx {
            WxView::Ok(w) => ui_wx::draw_wx_card(p, s, card_x, card_y, w, true, land),
            WxView::Loading { city } => ui_wx::draw_wx_card_msg(p, s, card_x, card_y, card_w, city, None, true, true),
            WxView::Error { city, msg } => {
                let mm = if msg.is_empty() { None } else { Some(msg.as_str()) };
                ui_wx::draw_wx_card_msg(p, s, card_x, card_y, card_w, city, mm, false, true)
            }
        };
        // 卡片与上方 12px 桥接区（CSS .wxc::before）保持 hover
        if matches!(ui.hover, Some(Hot::WxTrigger) | Some(Hot::WxCard)) || ui.hover_wx {
            ui.add_hot(Hot::WxCard, card_x, card_y - 12.0, card_w, ch + 12.0);
        }
        s.set_transform(&base);
        p.set_alpha(1.0);
    }

    // 记事悬停气泡（z-index 55：覆盖日历，位于设置/弹窗之下）
    if ui.settings.is_none() && ui.wxw.is_none() {
        draw_ev_tip(p, s, ui, pw, ph);
    }

    // 设置覆盖层（z-index 50）
    if let Some(st) = &ui.settings {
        let se = ui.settings_anim.eased(ui.now);
        let tx = if ui.settings_anim.start.is_some() { 14.0 * (1.0 - se) } else { 0.0 };
        let m = Matrix3x2::translation(tx, 0.0);
        p.set_alpha(se);
        s.set_transform(&(m * base));
        ui_settings::draw_settings(p, s, st, ui);
        s.set_transform(&base);
        p.set_alpha(1.0);
    }

    // 天气详情弹窗（遮罩 + 居中弹窗，独立浮层）
    if let Some(md) = &ui.wxw {
        if let WxView::Ok(w) = &ui.wx {
            // 横版弹窗为 652×~273 横向版式，直接居中于主面板内，不撑高窗口
            let width = if ui.landscape { ui_wx::WXW_W_LAND.min(pw - 24.0) } else { (pw - 36.0).min(ui_wx::WXW_W) };
            let h = if ui.landscape { ui_wx::wxw_height_land(p, w) } else { ui_wx::wxw_height(p, w, md.tab, width) };
            let x = (pw - width) / 2.0;
            let y = (ph - h) / 2.0;
            let (pm, pd) = match md.anim.start {
                None => (1.0, 1.0),
                Some(t0) => {
                    let t = (ui.now - t0) as f32;
                    (ease_out((t / 0.16).clamp(0.0, 1.0)), ease_out((t / 0.2).clamp(0.0, 1.0)))
                }
            };
            // 遮罩 fadeIn .16s
            p.set_alpha(pm);
            p.fill_rrect(s, 0.0, 0.0, pw, ph, PANEL_CORNER_R, rgba(10, 18, 30, 0.42));
            p.set_alpha(1.0);
            ui.add_hot(Hot::WxwMask, 0.0, 0.0, pw, ph);

            // 弹窗 pop .2s
            let k = 0.985 + 0.015 * pd;
            let ty = 8.0 * (1.0 - pd);
            let m = Matrix3x2::translation(-(x + width / 2.0), -(y + h / 2.0))
                * Matrix3x2::scale(k, k)
                * Matrix3x2::translation(x + width / 2.0, y + h / 2.0 + ty);
            p.set_alpha(pd);
            s.set_transform(&(m * base));
            ui_wx::draw_wx_window(p, s, ui, x, y, width, w, md.tab, true, ui.landscape);
            s.set_transform(&base);
            p.set_alpha(1.0);
        }
    }

    // 最外层清晰外轮廓：不随设置页/弹窗遮罩消失，保证窗口在相似壁纸上边界分明
    s.set_transform(&base);
    p.set_alpha(1.0);
    draw_window_border(p, s, pw, ph);
}

pub fn picker_h(kind: PickerKind) -> f32 {
    match kind {
        PickerKind::Year => 176.0,
        PickerKind::Month => 165.5,
    }
}

/// 在平移后的局部坐标系中绘制一个区域（图形与命中区同步平移）。
fn draw_section(ui: &Ui, s: &DrawingSession, base: &Matrix3x2, dx: f32, dy: f32, f: impl FnOnce()) {
    s.set_transform(&(Matrix3x2::translation(dx, dy) * *base));
    ui.hot_off.set((dx, dy));
    f();
    ui.hot_off.set((0.0, 0.0));
    s.set_transform(base);
}

thread_local! {
    /// 自定义皮肤位图缓存：(皮肤 epoch, 文件路径, 已加载位图)；切换皮肤/重传图片时 epoch 变化自动重载。
    static SKIN_BMP_CACHE: RefCell<(u64, Option<std::path::PathBuf>, Option<windows_canvas::Bitmap>)> =
        const { RefCell::new((0, None, None)) };
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(pvreserved: *mut std::ffi::c_void, dwcoinit: u32) -> i32;
}

pub fn ensure_thread_com() {
    thread_local! {
        static COM_READY: std::sync::Once = const { std::sync::Once::new() };
    }
    COM_READY.with(|o| o.call_once(|| unsafe {
        // COINIT_APARTMENTTHREADED = 0x2（WIC 与系统对话框均兼容 STA）；
        // 若线程已以 MTA 初始化会返回 RPC_E_CHANGED_MODE(0x80010106)，此时 COM 同样已就绪可用。
        let _ = CoInitializeEx(std::ptr::null_mut(), 0x2);
    }));
}

/// 获取当前自定义皮肤位图（带缓存；文件不存在或解码失败返回 None，调用方回退纯色背景）。
pub fn custom_skin_bitmap(s: &DrawingSession) -> Option<windows_canvas::Bitmap> {
    let epoch = skin_epoch();
    let path = custom_skin_file()?;
    if !path.is_file() {
        return None;
    }
    ensure_thread_com();
    SKIN_BMP_CACHE.with(|c| {
        let mut cur = c.borrow_mut();
        if cur.0 != epoch || cur.1.as_ref() != Some(&path) {
            cur.0 = epoch;
            cur.1 = Some(path.clone());
            cur.2 = s.load_bitmap(&path).ok();
        }
        cur.2.clone()
    })
}

thread_local! {
    static SKIN_LEVEL_CELL: std::cell::Cell<u8> = const { std::cell::Cell::new(2) };
}

/// 主动释放当前线程缓存的自定义皮肤位图（在渲染目标销毁后、进程/TLS 析构前调用，保证 COM 对象在有效上下文释放）。
pub fn clear_skin_bitmap_cache() {
    SKIN_BMP_CACHE.with(|c| {
        let mut cur = c.borrow_mut();
        cur.2 = None;
        cur.1 = None;
    });
    SKIN_BG_CACHE.with(|c| c.borrow_mut().clear());
}

/// 当前图片浓度档位（由宿主在启动 / 切换 / 重载配置时写入）。
pub fn set_skin_level(lv: u8) {
    SKIN_LEVEL_CELL.with(|c| c.set(lv.min(4)));
}

pub fn skin_level() -> u8 {
    SKIN_LEVEL_CELL.with(|c| c.get())
}

thread_local! {
    /// 多尺寸缓存：主面板与记事窗口宽高不同，避免两者同屏时互相顶掉缓存反复重绘位图
    static SKIN_BG_CACHE: RefCell<Vec<(u64, std::path::PathBuf, f32, f32, windows_canvas::Bitmap)>> =
        const { RefCell::new(Vec::new()) };
}

/// 预渲染自定义皮肤 cover 底图到面板尺寸，并在 CPU 侧给四角做抗锯齿圆角 alpha 遮罩（预乘 BGRA），
/// 使自定义图片背景也能精确贴合窗口圆角，四角外保持 alpha=0 真透明。
fn custom_skin_backdrop_bitmap(p: &Painter, s: &DrawingSession, w: f32, h: f32) -> Option<windows_canvas::Bitmap> {
    let epoch = skin_epoch();
    let path = custom_skin_file()?;
    if !path.is_file() {
        return None;
    }
    ensure_thread_com();
    SKIN_BG_CACHE.with(|c| {
        let mut all = c.borrow_mut();
        all.retain(|e| e.0 == epoch);
        let hit = all
            .iter()
            .find(|e| e.1 == path && (e.2 - w).abs() <= 0.01 && (e.3 - h).abs() <= 0.01)
            .map(|e| e.4.clone());
        if let Some(b) = hit {
            return Some(b);
        }
        let bmp = (|| {
            let src = s.load_bitmap(&path).ok()?;
            let (bw, bh) = (src.width(), src.height());
            if bw <= 0.5 || bh <= 0.5 {
                return None;
            }
            let pw_px = w.round().max(1.0) as u32;
            let ph_px = h.round().max(1.0) as u32;
            let rt = p.device.create_render_target(pw_px, ph_px).ok()?;
            let sc = (w / bw).max(h / bh);
            let (dw, dh) = (bw * sc, bh * sc);
            let dest = Rect::from_xywh((w - dw) / 2.0, (h - dh) / 2.0, dw, dh);
            rt.draw(|rs| {
                rs.clear(ColorF::new(0.0, 0.0, 0.0, 0.0));
                rs.draw_bitmap(&src, &dest, 1.0);
                Ok(())
            })
            .ok()?;
            let mut px = rt.read_pixels().ok()?;
            drop(rt);
            // 圆角盒 SDF 遮罩：仅对圆角矩形外的像素（四角扇形区）衰减 alpha
            let (wf, hf, r) = (pw_px as f32, ph_px as f32, PANEL_CORNER_R);
            let (cx, cy, hx, hy) = (wf * 0.5, hf * 0.5, wf * 0.5, hf * 0.5);
            for y in 0..ph_px as usize {
                for x in 0..pw_px as usize {
                    let qx = ((x as f32 + 0.5) - cx).abs() - (hx - r);
                    let qy = ((y as f32 + 0.5) - cy).abs() - (hy - r);
                    if qx <= 0.0 && qy <= 0.0 {
                        continue;
                    }
                    let ox = qx.max(0.0);
                    let oy = qy.max(0.0);
                    let d = (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r;
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    let i = (y * pw_px as usize + x) * 4;
                    for b in &mut px[i..i + 4] {
                        *b = (*b as f32 * cov + 0.5) as u8;
                    }
                }
            }
            s.create_bitmap_with_alpha(&px, pw_px, ph_px, windows_canvas::AlphaMode::Premultiplied).ok()
        })();
        if let Some(b) = bmp {
            if all.len() >= 4 {
                all.remove(0);
            }
            all.push((epoch, path, w, h, b.clone()));
            Some(b)
        } else {
            None
        }
    })
}

/// 主面板 / 设置覆盖层统一的背景绘制：预设皮肤渐变，或自定义图片 cover 铺满 + 半透明可读性底衬。
/// 背景与外框统一使用 `PANEL_CORNER_R` 圆角，四角外部保持透明（由 DirectComposition 窗口呈现）。
pub fn draw_panel_backdrop(p: &Painter, s: &DrawingSession, w: f32, h: f32) {
    let mut drew_custom = false;
    if is_custom_skin() {
        if let Some(bmp) = custom_skin_backdrop_bitmap(p, s, w, h) {
            s.draw_bitmap(&bmp, &Rect::from_xywh(0.0, 0.0, w, h), 1.0);
            let lv = clamp_skin_level(Some(skin_level()));
            let a = skin_overlay_alpha(lv, is_dark());
            let veil = if is_dark() { rgba(22, 25, 32, a) } else { rgba(252, 252, 253, a) };
            p.fill_rrect(s, 0.0, 0.0, w, h, PANEL_CORNER_R, veil);
            drew_custom = true;
        }
    }
    if !drew_custom {
        p.fill_rrect_linear(
            s,
            0.0,
            0.0,
            w,
            h,
            PANEL_CORNER_R,
            180.0,
            &[(0.0, pal().panel_top), (1.0, pal().panel_bottom)],
        );
    }
}

fn draw_panel_bg(p: &Painter, s: &DrawingSession, w: f32, h: f32) {
    draw_panel_backdrop(p, s, w, h);
}

/// 无边框透明圆角窗口的外轮廓：1px 圆角内描边（与背景圆角半径严格一致，四角外部 alpha=0）。
pub fn draw_window_border(p: &Painter, s: &DrawingSession, w: f32, h: f32) {
    let col = if is_dark() {
        rgba(255, 255, 255, 0.28)
    } else {
        rgba(15, 23, 42, 0.24)
    };
    p.inset_border(s, 0.0, 0.0, w, h, PANEL_CORNER_R, col, 1.0);
}

/// 命中测试辅助：判断逻辑坐标 `(lx, ly)` 是否落在圆角面板的四角圆外透明区。
pub fn outside_rounded_corners(lx: f32, ly: f32, w: f32, h: f32) -> bool {
    let r = PANEL_CORNER_R;
    let in_tl = lx < r && ly < r;
    let in_tr = lx > w - r && ly < r;
    let in_bl = lx < r && ly > h - r;
    let in_br = lx > w - r && ly > h - r;
    if !(in_tl || in_tr || in_bl || in_br) {
        return false;
    }
    let cx = if lx < r { r } else { w - r };
    let cy = if ly < r { r } else { h - r };
    let dx = lx - cx;
    let dy = ly - cy;
    dx * dx + dy * dy > r * r
}

fn draw_titlebar(p: &Painter, s: &DrawingSession, ui: &Ui, pw: f32) {
    let gx = pw - 70.0;
    let cx = pw - 38.0;
    let sx = gx - 34.0; // 快捷皮肤图标：固定在设置齿轮左侧
    // 空白标题栏可拖动（先登记，按钮后登记以覆盖；右侧为 皮肤 / 记事 / 齿轮 / 关闭）
    let leftmost_x = if ui.events_on { sx - 34.0 } else { sx };
    let drag_w = (leftmost_x - 14.0).max(20.0);
    ui.add_hot(Hot::Titlebar, 14.0, 12.0, drag_w, 30.0);

    let name = Ts::new(13.0, WEIGHT_BOLD, 0.0).ls(0.6);
    let nw = p.text(s, 18.0, 17.25, "知时日历", &name, pal().text);
    let ver = Ts::new(10.5, WEIGHT_NORMAL, 0.0).ls(0.2);
    p.text(s, 18.0 + nw + 6.0, 19.25, concat!("v", env!("CARGO_PKG_VERSION")), &ver, pal().text3);

    // 快捷皮肤入口（调色盘图标：固定显示在设置齿轮左侧，点击直达设置·皮肤页）
    ui.add_hot(Hot::SkinBtn, sx, 11.0, 32.0, 28.0);
    let skh = ui.ham(Hot::SkinBtn);
    if skh > 0.001 {
        p.fill_rrect(s, sx, 11.0, 32.0, 28.0, 7.0, pal().hover(0.06 * skh));
    }
    p.icon(s, &icons::PALETTE, sx + 8.0, 11.0 + 6.0, 16.0, mix(pal().text2, pal().text, skh));

    // 记事入口（笔图标：仅在插件成功加载时显示，位于皮肤图标左侧）
    if ui.events_on {
        let px = sx - 34.0;
        ui.add_hot(Hot::EventsBtn, px, 11.0, 32.0, 28.0);
        let eh = ui.ham(Hot::EventsBtn);
        if eh > 0.001 {
            p.fill_rrect(s, px, 11.0, 32.0, 28.0, 7.0, pal().hover(0.06 * eh));
        }
        p.icon(s, &icons::PEN, px + 8.5, 11.0 + 6.5, 15.0, mix(pal().text2, pal().text, eh));
    }

    // 设置（齿轮 16×16）
    ui.add_hot(Hot::SettingsBtn, gx, 11.0, 32.0, 28.0);
    let sh = ui.ham(Hot::SettingsBtn);
    if sh > 0.001 {
        p.fill_rrect(s, gx, 11.0, 32.0, 28.0, 7.0, pal().hover(0.06 * sh));
    }
    p.icon(s, &icons::GEAR, gx + 8.0, 11.0 + 6.0, 16.0, mix(pal().text2, pal().text, sh));
    // 更新已就绪：齿轮右上角一个强调色小圆点
    if matches!(ui.update, UpdateUi::Ready { .. }) {
        p.fill_ellipse(s, gx + 21.0, 11.0 + 6.0, 3.4, 3.4, pal().surface);
        p.fill_ellipse(s, gx + 21.0, 11.0 + 6.0, 2.6, 2.6, pal().accent);
    }

    // 关闭（14×14）
    ui.add_hot(Hot::CloseBtn, cx, 11.0, 32.0, 28.0);
    let ch = ui.ham(Hot::CloseBtn);
    if ch > 0.001 {
        p.fill_rrect(s, cx, 11.0, 32.0, 28.0, 7.0, mix(black(0.0), ColorF::from_rgb8(0xe8, 0x11, 0x23), ch));
    }
    p.icon(s, &icons::CLOSE, cx + 9.0, 11.0 + 7.0, 14.0, mix(pal().text2, WHITE, ch));
}

fn draw_hero(p: &Painter, s: &DrawingSession, ui: &Ui) {
    // 白色卡片
    let (cx, cy, cw, ch) = (14.0f32, 44.0f32, 344.0f32, 84.5f32);
    // 0 1px 2px rgba(0,0,0,.03) 外阴影
    p.fill_rrect(s, cx, cy + 1.0, cw, ch, 11.0, pal().shadow(0.02));
    p.fill_rrect(s, cx, cy, cw, ch, 11.0, pal().surface);
    p.inset_border(s, cx, cy, cw, ch, 11.0, pal().line(0.06), 1.0);

    // 左侧天气（仅当天）：hover 背景 + 命中区
    ui.add_hot(Hot::WxTrigger, 26.0, 54.0, 120.0, 64.5);
    let hw = ui.ham(Hot::WxTrigger);
    if hw > 0.001 {
        p.fill_rrect(s, 26.0, 54.0, 120.0, 64.5, 8.0, pal().hover(0.035 * hw));
    }
    let (icon, temp, desc, sub): (&icons::Icon, String, String, String) = match &ui.wx {
        WxView::Loading { city } => (
            &icons::WX_NONE,
            "--°".to_string(),
            "正在获取天气…".to_string(),
            city.clone(),
        ),
        WxView::Error { city, msg: _ } => (
            &icons::WX_NONE,
            "--°".to_string(),
            "天气获取失败 · 点击重试".to_string(),
            city.clone(),
        ),
        WxView::Ok(w) => {
            let c = w.cur();
            (
                c.kind.icon(),
                format!("{}°", wx::js_round(w.current.temp)),
                w.city_desc(),
                w.today_range(),
            )
        }
    };
    p.icon(s, icon, 24.0, 56.0, 30.0, pal().text);
    let t_temp = Ts::new(24.0, WEIGHT_NORMAL, 24.0).ls(-0.8).tab();
    p.text(s, 58.0, 59.0, &temp, &t_temp, pal().text);

    let t_desc = Ts::new(11.0, WEIGHT_NORMAL, 14.85);
    p.text_trim(s, 26.0, 86.5, 116.0, &desc, &t_desc, pal().text2);

    let t_sub = Ts::new(10.5, WEIGHT_NORMAL, 13.65).tab();
    p.text(s, 26.0, 103.34, &sub, &t_sub, pal().text3);

    // 竖分隔线
    p.fill_rect(s, 156.0, 58.0, 1.0, 56.49, pal().line(0.07));

    // 右侧时钟（右对齐到 346）
    let t_clock = Ts::new(27.0, WEIGHT_MEDIUM, 27.0).ls(0.4).tab();
    let time = format!("{:02}:{:02}:{:02}", ui.hms.0, ui.hms.1, ui.hms.2);
    p.text_right(s, 346.0, 55.47, &time, &t_clock, pal().text);

    let t_date = Ts::new(12.5, WEIGHT_SEMI, 16.25);
    p.text_right(s, 346.0, 84.47, &ui.clock_date, &t_date, pal().text);

    let t_csub = Ts::new(11.0, WEIGHT_NORMAL, 14.3);
    p.text_right(s, 346.0, 102.22, &ui.clock_sub, &t_csub, pal().text3);
}

fn draw_calendar(p: &Painter, s: &DrawingSession, ui: &Ui) {
    ui.ev_badge_rects.borrow_mut().clear();
    // 日历头部：年月按钮 + 导航
    let head_y = 128.5f32;
    let btn_top = head_y + 2.0; // 130.5
    let t_ym = Ts::new(17.0, FontWeight(650), 0.0).ls(0.2);
    let yw = p.text_width(&t_ym, &ui.year_label);
    let mw = p.text_width(&t_ym, &ui.month_label);
    // 年月按钮内容高度（行盒）
    let ym_h = p.text_height(&t_ym);
    let ym_ty = btn_top + (32.0 - ym_h) / 2.0;

    let year_open = matches!(ui.picker, Some(Picker { kind: PickerKind::Year, .. }));
    let month_open = matches!(ui.picker, Some(Picker { kind: PickerKind::Month, .. }));

    // 年（x=16 起：cal-head 左边 14 + 内边距 2）
    let ybtn_x = 16.0;
    let ybtn_right = 22.0 + yw + 2.0 + 11.0 + 6.0;
    ui.add_hot(Hot::YearBtn, ybtn_x, btn_top, ybtn_right - ybtn_x, 32.0);
    let yh = if year_open { 0.0 } else { ui.ham(Hot::YearBtn) };
    if year_open {
        p.fill_rrect(s, ybtn_x, btn_top, ybtn_right - ybtn_x, 32.0, 8.0, pal().accent_soft);
    } else if yh > 0.001 {
        p.fill_rrect(s, ybtn_x, btn_top, ybtn_right - ybtn_x, 32.0, 8.0, pal().hover(0.05 * yh));
    }
    p.text(s, 22.0, ym_ty + 1.0, &ui.year_label, &t_ym, if year_open { pal().accent_text } else { pal().text });
    let ychev_x = 22.0 + yw + 2.0;
    if year_open {
        p.icon_rotated(s, &icons::CHEV_DOWN, ychev_x + 5.5, btn_top + 16.0, 11.0, 180.0, pal().accent_text);
    } else {
        p.icon(s, &icons::CHEV_DOWN, ychev_x, btn_top + 10.5, 11.0, pal().text3);
    }
    // 月
    let mbtn_x = ybtn_right + 1.0;
    let mbtn_right = mbtn_x + 6.0 + mw + 2.0 + 11.0 + 6.0;
    ui.add_hot(Hot::MonthBtn, mbtn_x, btn_top, mbtn_right - mbtn_x, 32.0);
    let mh = if month_open { 0.0 } else { ui.ham(Hot::MonthBtn) };
    if month_open {
        p.fill_rrect(s, mbtn_x, btn_top, mbtn_right - mbtn_x, 32.0, 8.0, pal().accent_soft);
    } else if mh > 0.001 {
        p.fill_rrect(s, mbtn_x, btn_top, mbtn_right - mbtn_x, 32.0, 8.0, pal().hover(0.05 * mh));
    }
    p.text(s, mbtn_x + 6.0, ym_ty + 1.0, &ui.month_label, &t_ym, if month_open { pal().accent_text } else { pal().text });
    let mchev_x = mbtn_x + 6.0 + mw + 2.0;
    if month_open {
        p.icon_rotated(s, &icons::CHEV_DOWN, mchev_x + 5.5, btn_top + 16.0, 11.0, 180.0, pal().accent_text);
    } else {
        p.icon(s, &icons::CHEV_DOWN, mchev_x, btn_top + 10.5, 11.0, pal().text3);
    }

    // 导航按钮：上一月 / 今天 / 下一月（按钮高 28，垂直居中于 32 高的行 → 上沿 +2）
    let nt = btn_top;
    let nb_y = nt + 2.0;
    let prev_x = 247.0;
    ui.add_hot(Hot::PrevBtn, prev_x, nb_y, 28.0, 28.0);
    let phv = ui.ham(Hot::PrevBtn);
    if phv > 0.001 {
        p.fill_rrect(s, prev_x, nb_y, 28.0, 28.0, 8.0, pal().hover(0.06 * phv));
    }
    p.icon(s, &icons::CHEV_LEFT, prev_x + 6.0, nt + 8.0, 16.0, mix(pal().text2, pal().text, phv));

    let t_today = Ts::new(12.5, WEIGHT_SEMI, 0.0);
    let th = p.text_height(&t_today);
    ui.add_hot(Hot::TodayBtn, 277.0, nb_y, 49.0, 28.0);
    let thv = ui.ham(Hot::TodayBtn);
    if thv > 0.001 {
        p.fill_rrect(s, 277.0, nb_y, 49.0, 28.0, 8.0, mix(black(0.0), pal().accent_soft, thv));
    }
    p.text_center(s, 279.0 + 22.5, nt + (28.0 - th) / 2.0 + 2.5, "今天", &t_today, pal().accent_text);

    ui.add_hot(Hot::NextBtn, 328.0, nb_y, 28.0, 28.0);
    let nhv = ui.ham(Hot::NextBtn);
    if nhv > 0.001 {
        p.fill_rrect(s, 328.0, nb_y, 28.0, 28.0, 8.0, pal().hover(0.06 * nhv));
    }
    p.icon(s, &icons::CHEV_RIGHT, 328.0 + 6.0, nt + 8.0, 16.0, mix(pal().text2, pal().text, nhv));

    // 星期表头
    let col_w = 344.0 / 7.0;
    let wd_y = head_y + 39.0; // 167.5
    let t_wd = Ts::new(11.0, WEIGHT_NORMAL, 0.0).ls(0.5);
    for (i, ch) in ["一", "二", "三", "四", "五", "六", "日"].iter().enumerate() {
        let cx = 14.0 + col_w * (i as f32 + 0.5);
        p.text_center(s, cx, wd_y + 1.0, ch, &t_wd, pal().text3);
    }

    // 月历网格
    let grid_y = wd_y + 19.0; // 186.5
    let row_h = 42.0f32;
    let row_gap = 2.0f32;

    let t_num = Ts::new(14.5, WEIGHT_MEDIUM, 14.5).ls(0.2).tab();
    let t_num_bold = Ts::new(14.5, WEIGHT_SEMI, 14.5).ls(0.2).tab();
    let t_sub = Ts::new(10.5, WEIGHT_NORMAL, 10.5).ls(-0.2);
    let t_sub_bold = Ts::new(10.5, WEIGHT_SEMI, 10.5).ls(-0.2);
    let t_tag = Ts::new(9.0, WEIGHT_BOLD, 9.0);

    for (i, cell) in ui.cells.iter().enumerate() {
        let col = (i % 7) as f32;
        let row = (i / 7) as f32;
        let x = 14.0 + col * col_w;
        let y = grid_y + row * (row_h + row_gap);
        let cw = col_w;

        ui.add_hot(Hot::Cell(i), x, y, cw, row_h);
        let hv = ui.ham(Hot::Cell(i));
        if cell.today {
            p.fill_rrect(s, x, y, cw, row_h, 8.0, mix(pal().accent, pal().accent_hover, hv));
        } else if cell.selected {
            p.fill_rrect(s, x, y, cw, row_h, 8.0, mix(pal().accent_soft, pal().accent_soft_hover, hv));
            p.inset_border(s, x, y, cw, row_h, 8.0, pal().accent_border, 1.5);
        } else if hv > 0.001 {
            let a = if cell.out { 0.03 } else { 0.045 };
            p.fill_rrect(s, x, y, cw, row_h, 8.0, pal().hover(a * hv));
        }

        // 数字
        let num_color = if cell.today {
            WHITE
        } else if cell.selected {
            pal().accent_text
        } else if cell.out {
            pal().out_num
        } else {
            pal().text
        };
        let num_ts = if cell.today || cell.selected { &t_num_bold } else { &t_num };
        p.text_center(s, x + cw / 2.0, y + 7.5, &cell.num, num_ts, num_color);

        // 副标签
        let sub_color: ColorF = if cell.today {
            white(0.85)
        } else if cell.out {
            pal().out_sub
        } else {
            match cell.kind {
                SubKind::Term => pal().term,
                SubKind::Fest => pal().rest,
                SubKind::Month => pal().text2,
                SubKind::Normal => pal().text3,
            }
        };
        let sub_ts = if !cell.out && cell.kind == SubKind::Month { &t_sub_bold } else { &t_sub };
        p.text_center(s, x + cw / 2.0, y + 24.5, &cell.sub, sub_ts, sub_color);

        // 记事徽标：格子右上角数字 = 当天未完成记事数（超过 9 显示 9+，紧凑尺寸避免蹭到两位日期数字）
        let badge = ui.ev_counts.get(&day_key(cell.date)).copied().unwrap_or(0);
        if badge > 0 {
            let txt = if badge > 9 { "9+".to_string() } else { badge.to_string() };
            let t_badge = Ts::new(8.0, WEIGHT_BOLD, 8.0).tab();
            let tw = p.text_width(&t_badge, &txt);
            let bw = (tw + 4.5).max(12.5);
            let bh = 11.5f32;
            let bx = x + cw - 1.2 - bw;
            let by = y + 1.5;
            let th = p.text_height(&t_badge);
            let ty = by + (bh - th) / 2.0;
            ui.ev_badge_rects.borrow_mut().push((day_key(cell.date), Rect::from_xywh(bx, by, bw, bh)));
            if cell.today {
                p.fill_rrect(s, bx, by, bw, bh, bh / 2.0, WHITE);
                p.text_center(s, bx + bw / 2.0, ty, &txt, &t_badge, pal().accent_text);
            } else {
                let bg = if cell.out {
                    let c = pal().accent;
                    ColorF::new(c.r, c.g, c.b, c.a * 0.55)
                } else {
                    pal().accent
                };
                p.fill_rrect(s, bx, by, bw, bh, bh / 2.0, bg);
                p.text_center(s, bx + bw / 2.0, ty, &txt, &t_badge, WHITE);
            }
        }

        // 休 / 班 角标（有记事徽标时让位到左上角，避免重叠）
        if let Some(rest) = cell.tag {
            let mut color = if cell.today {
                WHITE
            } else if rest {
                pal().rest
            } else {
                pal().work
            };
            // 跨月日期的角标降低不透明度，保持与本月日期的视觉层次
            if cell.out {
                color = ColorF::new(color.r, color.g, color.b, color.a * 0.55);
            }
            if badge > 0 {
                p.text(s, x + 3.0, y + 4.0, if rest { "休" } else { "班" }, &t_tag, color);
            } else {
                p.text_right(s, x + cw - 3.0, y + 4.0, if rest { "休" } else { "班" }, &t_tag, color);
            }
        }
    }
}

/// 日历格子悬停气泡：显示当天未完成事项清单（最多 5 条），自动避让面板边缘。
fn draw_ev_tip(p: &Painter, s: &DrawingSession, ui: &Ui, pw: f32, ph: f32) {
    let Some(Hot::Cell(idx)) = ui.hover else { return };
    let Some(tip) = &ui.ev_tip else { return };
    let Some(cell) = ui.cells.get(idx) else { return };
    if cell.date != tip.date || tip.open_count == 0 {
        return;
    }
    let (dx, dy) = if ui.landscape { (PANEL_W, CAL_TOP_LAND - 128.5) } else { (0.0, 0.0) };
    let col_w = 344.0 / 7.0;
    let col = (idx % 7) as f32;
    let row = (idx / 7) as f32;
    let cx0 = dx + 14.0 + col * col_w;
    let cy0 = dy + 186.5 + row * 44.0;
    let cell_cx = cx0 + col_w / 2.0;

    let shown = tip.items.len().min(5);
    let more = tip.open_count.saturating_sub(shown);
    let w = 238.0f32;
    let mut h = 12.0 + 20.0 + shown as f32 * 20.0;
    if more > 0 {
        h += 17.0;
    }
    if tip.done_count > 0 {
        h += 17.0;
    }
    h += 17.0 + 10.0;

    let x = (cell_cx - w / 2.0).clamp(8.0, (pw - 8.0 - w).max(8.0));
    let below = cy0 + 42.0 + 5.0;
    let y = if below + h <= ph - 8.0 { below } else { (cy0 - 5.0 - h).max(8.0) };

    p.shadow_rrect(s, x, y, w, h, 12.0, 10.0, 5.0, pal().pop_shadow());
    p.fill_rrect(s, x, y, w, h, 12.0, pal().surface);
    p.inset_border(s, x, y, w, h, 12.0, pal().line(0.10), 1.0);

    let t_head = Ts::new(12.0, WEIGHT_SEMI, 0.0);
    let head = format!("{} · {} 项", ui.al_title.split(" · ").next().unwrap_or(""), tip.open_count);
    let _ = head;
    let title = format!(
        "{}月{}日 {} · {} 项",
        tip.date.m,
        tip.date.d,
        WEEK[tip.date.weekday_sun0() as usize],
        tip.open_count
    );
    p.text(s, x + 12.0, y + 9.0, &title, &t_head, pal().text);
    if tip.done_count > 0 {
        let t_done = Ts::new(10.5, WEIGHT_NORMAL, 0.0);
        let dtxt = format!("已完成 {}", tip.done_count);
        let dw = p.text_width(&t_done, &dtxt);
        p.text_right(s, x + w - 12.0, y + 10.5, &dtxt, &t_done, pal().text3);
        let _ = dw;
    }
    let mut ly = y + 31.0;
    let t_item = Ts::new(11.5, WEIGHT_NORMAL, 0.0);
    let t_meta = Ts::new(10.5, WEIGHT_NORMAL, 0.0);
    for (title, kind, time) in tip.items.iter().take(shown) {
        p.fill_ellipse(s, x + 15.0, ly + 8.5, 3.0, 3.0, crate::evui::kind_color(kind));
        let meta = if time.is_empty() {
            crate::evui::kind_label(kind).to_string()
        } else {
            time.clone()
        };
        let mw = p.text_width(&t_meta, &meta);
        p.text_trim(s, x + 23.0, ly + 1.0, (w - 36.0 - mw - 8.0).max(40.0), title, &t_item, pal().text);
        p.text_right(s, x + w - 12.0, ly + 2.0, &meta, &t_meta, pal().text3);
        ly += 20.0;
    }
    if more > 0 {
        let t_more = Ts::new(10.5, WEIGHT_NORMAL, 0.0);
        p.text(s, x + 23.0, ly + 1.0, &format!("…还有 {} 项", more), &t_more, pal().text3);
        ly += 17.0;
    }
    if tip.done_count > 0 {
        let t_done = Ts::new(10.5, WEIGHT_NORMAL, 0.0);
        p.text(s, x + 23.0, ly + 1.0, &format!("今日已完成 {} 项", tip.done_count), &t_done, pal().text3);
        ly += 17.0;
    }
    let t_foot = Ts::new(10.0, WEIGHT_NORMAL, 0.0);
    p.text(s, x + 12.0, ly + 4.0, "点击右上角数字徽标打开记事窗口", &t_foot, pal().text3);
}

fn draw_almanac(p: &Painter, s: &DrawingSession, ui: &Ui) {
    // alIn 动画：opacity .35→1，translateY(3px)→0
    let ae = ui.al_anim.eased(ui.now);
    let cur_tf = s.transform();
    let pa = p.alpha();
    let al_ty = 3.0 * (1.0 - ae);
    s.set_transform(&(Matrix3x2::translation(0.0, al_ty) * cur_tf));
    p.set_alpha(pa * (0.35 + 0.65 * ae));
    draw_almanac_inner(p, s, ui);
    s.set_transform(&cur_tf);
    p.set_alpha(pa);
}

const ALMANAC_TOP: f32 = 456.5;

struct AlmanacMetrics {
    left: f32,
    right: f32,
    head_y: f32,
    head_h: f32,
    gz_y: f32,
    line1_y: f32,
    line2_y: f32,
    metas_y: f32,
    card_h: f32,
    v_x: f32,
    key_w: f32,
    key_h: f32,
    chip_h: f32,
    gap: f32,
    yi_rows: Vec<Vec<(String, f32, bool)>>,
    ji_rows: Vec<Vec<(String, f32, bool)>>,
}

fn almanac_metrics(p: &Painter, ui: &Ui, top: f32) -> AlmanacMetrics {
    let cx = 14.0f32;
    let cw = 344.0f32;
    let pad_x = 12.0f32;
    let left = cx + pad_x; // 26
    let right = cx + cw - pad_x; // 346
    let head_h = 18.84f32;
    let head_y = top + 10.0;
    let gz_y = head_y + head_h + 6.0;
    let gz_h = 15.5f32;
    let line1_y = gz_y + gz_h + 6.0;
    let key_w = 21.0f32;
    let key_h = 18.3f32;
    let t_chip = Ts::new(11.5, WEIGHT_NORMAL, 15.525);
    let t_more = Ts::new(11.5, WEIGHT_NORMAL, 15.525);
    let chip_h = 17.525f32;
    let v_x = left + key_w + 7.0; // 54
    let v_w = right - v_x; // 292
    let gap = 4.0f32;

    let flow = |items: &[String], limit: usize| -> Vec<Vec<(String, f32, bool)>> {
        // 返回每行的 (文本, 宽度, 是否省略号)
        let mut rows: Vec<Vec<(String, f32, bool)>> = vec![Vec::new()];
        let mut x = 0.0f32;
        for it in items.iter().take(limit) {
            let w = p.text_width(&t_chip, it) + 10.0;
            if x > 0.0 && x + w > v_w {
                rows.push(Vec::new());
                x = 0.0;
            }
            rows.last_mut().unwrap().push((it.clone(), w, false));
            x += w + gap;
        }
        if items.len() > limit {
            let w = p.text_width(&t_more, "…");
            if x > 0.0 && x + w > v_w {
                rows.push(Vec::new());
                x = 0.0;
            }
            rows.last_mut().unwrap().push(("…".to_string(), w, true));
            let _ = x;
        }
        rows
    };

    let yi_rows = flow(&ui.al.yi, 10);
    let ji_rows = flow(&ui.al.ji, 8);
    let vh = |rows: &Vec<Vec<(String, f32, bool)>>| -> f32 {
        rows.len() as f32 * chip_h + (rows.len() as f32 - 1.0).max(0.0) * gap
    };
    let yi_h = vh(&yi_rows);
    let ji_h = vh(&ji_rows).max(19.0);

    let line1_h = (1.0 + key_h).max(yi_h);
    let line2_y = line1_y + line1_h + 6.0;
    let line2_h = (1.0 + key_h).max(ji_h);
    let metas_y = line2_y + line2_h + 8.0;
    let metas_h = 1.0 + 7.0 + 3.0 * 15.95 + 2.0 * 3.0;
    let card_h = (metas_y + metas_h + 9.0) - top;

    AlmanacMetrics {
        left,
        right,
        head_y,
        head_h,
        gz_y,
        line1_y,
        line2_y,
        metas_y,
        card_h,
        v_x,
        key_w,
        key_h,
        chip_h,
        gap,
        yi_rows,
        ji_rows,
    }
}

/// 当前选中日期的面板总高度（内容超出 668 时向下扩展）。
/// 左右布局下按主内容（月历 / 黄历、设置页）决定；天气悬停卡与详情弹窗均完整绘制在面板内部，
/// 绝不因悬停或打开弹窗改变窗口高度，从根上避免 hover→增高→位移→离开的抖动循环。
pub fn panel_height_main_land(p: &Painter, ui: &Ui) -> f32 {
    let m = almanac_metrics(p, ui, ALMANAC_TOP);
    (ALMANAC_TOP_LAND + m.card_h + 12.0).max(PANEL_H_LAND_CAL)
}

pub fn panel_height(p: &Painter, ui: &Ui) -> f32 {
    if ui.landscape {
        if let Some(st) = &ui.settings {
            return ui_settings::panel_height(p, st, ui);
        }
        return panel_height_main_land(p, ui);
    }
    let m = almanac_metrics(p, ui, ALMANAC_TOP);
    (ALMANAC_TOP + m.card_h + 12.0).max(PANEL_H)
}

fn draw_almanac_inner(p: &Painter, s: &DrawingSession, ui: &Ui) {
    let top = ALMANAC_TOP;
    let cx = 14.0f32;
    let cw = 344.0f32;
    let m = almanac_metrics(p, ui, ALMANAC_TOP);
    let left = m.left;
    let right = m.right;
    let head_y = m.head_y;
    let head_h = m.head_h;
    let gz_y = m.gz_y;
    let line1_y = m.line1_y;
    let line2_y = m.line2_y;
    let metas_y = m.metas_y;
    let card_h = m.card_h;
    let v_x = m.v_x;
    let key_w = m.key_w;
    let key_h = m.key_h;
    let chip_h = m.chip_h;
    let gap = m.gap;

    let t_badge = Ts::new(10.5, WEIGHT_BOLD, 14.175).ls(1.5);
    let badge_w = p.text_width(&t_badge, "黄历") + 6.5 + 5.0;
    let badge_h = 2.0 + 14.175 + 2.0;

    let t_title = Ts::new(12.0, WEIGHT_NORMAL, 0.0);
    let t_zx = Ts::new(11.0, WEIGHT_SEMI, 14.85);
    let zx_text = format!("{}", ui.al.zhi_xing);
    let zx_w = p.text_width(&t_zx, &zx_text) + 14.0;
    let zx_h = 2.0 + 14.85 + 2.0;
    let t_gz = Ts::new(11.5, WEIGHT_NORMAL, 0.0).ls(0.1);
    let t_key = Ts::new(11.0, WEIGHT_BOLD, 14.3);
    let t_chip = Ts::new(11.5, WEIGHT_NORMAL, 15.525);
    let t_more = Ts::new(11.5, WEIGHT_NORMAL, 15.525);
    let t_meta = Ts::new(11.0, WEIGHT_NORMAL, 15.95);

    // 卡片背景
    p.fill_rect(s, cx, top + 1.0, cw, card_h, pal().shadow(0.02));
    p.fill_rrect(s, cx, top, cw, card_h, 11.0, pal().surface);
    p.inset_border(s, cx, top, cw, card_h, 11.0, pal().line(0.06), 1.0);

    // 黄历徽标
    let badge_y = head_y + (head_h - badge_h) / 2.0;
    p.fill_rrect_linear(
        s,
        left,
        badge_y,
        badge_w,
        badge_h,
        5.0,
        135.0,
        &[(0.0, AL_BADGE_A), (1.0, AL_BADGE_B)],
    );
    p.text(s, left + 6.5, badge_y + 2.25, "黄历", &t_badge, WHITE);

    // 标题
    let title_x = left + badge_w + 7.0;
    let title_maxw = right - zx_w - 7.0 - title_x;
    let title_h = p.text_height(&t_title);
    p.text_trim(s, title_x, head_y + (head_h - title_h) / 2.0, title_maxw, &ui.al_title, &t_title, pal().text2);

    // 执日标签
    let zx_x = right - zx_w;
    p.fill_rrect(s, zx_x, head_y, zx_w, zx_h, 5.0, pal().al_zhixing_bg);
    p.text(s, zx_x + 7.0, head_y + 2.0, &zx_text, &t_zx, pal().al_zhixing_fg);

    // 干支
    p.text(s, left, gz_y + 0.9, &ui.al.gz, &t_gz, pal().text2);

    // 宜 / 忌 行
    let draw_line = |rows: &Vec<Vec<(String, f32, bool)>>, y: f32, key: &str, key_bg: ColorF, chip_bg: ColorF, chip_fg: ColorF| {
        p.fill_rrect(s, left, y + 1.0, key_w, key_h, 5.0, key_bg);
        let kh = p.text_height(&t_key);
        p.text_center(s, left + key_w / 2.0, y + 1.0 + (key_h - kh) / 2.0 + 0.5, key, &t_key, WHITE);
        for (ri, row) in rows.iter().enumerate() {
            let mut x = v_x;
            let ry = y + ri as f32 * (chip_h + gap);
            for (text, w, more) in row {
                if *more {
                    p.text(s, x, ry + 1.0, text, &t_more, pal().text3);
                } else {
                    p.fill_rrect(s, x, ry, *w, chip_h, 4.0, chip_bg);
                    p.text(s, x + 5.0, ry + 2.25, text, &t_chip, chip_fg);
                }
                x += w + gap;
            }
        }
    };
    draw_line(&m.yi_rows, line1_y, "宜", pal().al_yi_key, pal().al_yi_bg, pal().al_yi_fg);
    draw_line(&m.ji_rows, line2_y, "忌", pal().al_ji_key, pal().al_ji_bg, pal().al_ji_fg);

    // 虚线分隔
    let mut dx = left;
    while dx < right {
        let w = 3.0f32.min(right - dx);
        p.fill_rect(s, dx, metas_y, w, 1.0, pal().line(0.10));
        dx += 5.0;
    }
    // 三行元信息
    let metas_text_y = metas_y + 8.0;
    let metas = [&ui.al.meta1, &ui.al.meta2, &ui.al.meta3];
    for (i, meta) in metas.iter().enumerate() {
        let y = metas_text_y + i as f32 * (15.95 + 3.0);
        p.text_trim(s, left, y, right - left, meta, &t_meta, pal().text3);
    }
    let _ = Vector2::new(0.0, 0.0);
}

fn draw_picker(p: &Painter, s: &DrawingSession, ui: &Ui, pk: &Picker) {
    let x0 = 14.0f32;
    let y0 = 166.5f32;
    let w = 344.0f32;
    let h = picker_h(pk.kind);
    ui.add_hot(Hot::PickerBg, x0, y0, w, h);
    // 阴影 + 白底 + 1px 描边
    p.shadow_rrect(s, x0, y0, w, h, 12.0, 22.0, 10.0, pal().pop_shadow());
    p.fill_rrect(s, x0, y0, w, h, 12.0, pal().surface);
    p.inset_border(s, x0, y0, w, h, 12.0, pal().line(0.07), 1.0);

    let grid_x = x0 + 10.0;
    let cell_w = (324.0 - 15.0) / 4.0; // 77.25
    let cell_h = 36.0f32;
    let gap = 5.0f32;

    match pk.kind {
        PickerKind::Year => {
            // 头部：上一页 / 范围 / 下一页
            ui.add_hot(Hot::PickerNav(-12), x0 + 12.0, y0 + 10.0, 28.0, 28.0);
            let pl = ui.ham(Hot::PickerNav(-12));
            if pl > 0.001 {
                p.fill_rrect(s, x0 + 12.0, y0 + 10.0, 28.0, 28.0, 8.0, pal().hover(0.06 * pl));
            }
            p.icon(s, &icons::CHEV_LEFT, x0 + 19.0, y0 + 17.0, 14.0, mix(pal().text2, pal().text, pl));
            ui.add_hot(Hot::PickerNav(12), x0 + 304.0, y0 + 10.0, 28.0, 28.0);
            let pr = ui.ham(Hot::PickerNav(12));
            if pr > 0.001 {
                p.fill_rrect(s, x0 + 304.0, y0 + 10.0, 28.0, 28.0, 8.0, pal().hover(0.06 * pr));
            }
            p.icon(s, &icons::CHEV_RIGHT, x0 + 311.0, y0 + 17.0, 14.0, mix(pal().text2, pal().text, pr));
            let t_range = Ts::new(13.0, FontWeight(650), 0.0).ls(0.2);
            let label = format!("{} – {}", pk.base, pk.base + 11);
            let th = p.text_height(&t_range);
            p.text_center(s, x0 + 10.0 + 162.0, y0 + 10.0 + (28.0 - th) / 2.0 - 0.5, &label, &t_range, pal().text);

            let t_cell = Ts::new(12.5, WEIGHT_NORMAL, 0.0).tab();
            let t_cell_b = Ts::new(12.5, WEIGHT_SEMI, 0.0).tab();
            for i in 0..12 {
                let col = (i % 4) as f32;
                let row = (i / 4) as f32;
                let cx = grid_x + col * (cell_w + gap);
                let cy = y0 + 46.0 + row * (cell_h + gap);
                let y = pk.base + i;
                let cur = y == ui.view_y;
                ui.add_hot(Hot::PickerCell(i as usize), cx, cy, cell_w, cell_h);
                let hv = ui.ham(Hot::PickerCell(i as usize));
                if cur {
                    p.fill_rrect(s, cx, cy, cell_w, cell_h, 8.0, mix(pal().accent, pal().accent_hover, hv));
                } else {
                    p.fill_rrect(s, cx, cy, cell_w, cell_h, 8.0, mix(pal().pk_cell_bg, pal().pk_cell_hover, hv));
                }
                let ts = if cur { &t_cell_b } else { &t_cell };
                let th = p.text_height(ts);
                p.text_center(s, cx + cell_w / 2.0, cy + (cell_h - th) / 2.0, &y.to_string(), ts, if cur { WHITE } else { mix(pal().text, pal().accent_text, hv) });
            }
        }
        PickerKind::Month => {
            let t_range = Ts::new(13.0, FontWeight(650), 0.0).ls(0.2);
            p.text(s, x0 + 12.0, y0 + 11.0, &format!("{}年 · 选择月份", ui.view_y), &t_range, pal().text);

            let t_cell = Ts::new(12.5, WEIGHT_NORMAL, 0.0).tab();
            let t_cell_b = Ts::new(12.5, WEIGHT_SEMI, 0.0).tab();
            for i in 0..12u32 {
                let col = (i % 4) as f32;
                let row = (i / 4) as f32;
                let cx = grid_x + col * (cell_w + gap);
                let cy = y0 + 35.5 + row * (cell_h + gap);
                let cur = i + 1 == ui.view_m;
                ui.add_hot(Hot::PickerCell(i as usize), cx, cy, cell_w, cell_h);
                let hv = ui.ham(Hot::PickerCell(i as usize));
                if cur {
                    p.fill_rrect(s, cx, cy, cell_w, cell_h, 8.0, mix(pal().accent, pal().accent_hover, hv));
                } else {
                    p.fill_rrect(s, cx, cy, cell_w, cell_h, 8.0, mix(pal().pk_cell_bg, pal().pk_cell_hover, hv));
                }
                let ts = if cur { &t_cell_b } else { &t_cell };
                let th = p.text_height(ts);
                p.text_center(s, cx + cell_w / 2.0, cy + (cell_h - th) / 2.0, &format!("{}月", i + 1), ts, if cur { WHITE } else { mix(pal().text, pal().accent_text, hv) });
            }
        }
    }
}
