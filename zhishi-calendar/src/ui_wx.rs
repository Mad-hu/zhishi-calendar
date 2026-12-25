//! 天气相关浮层：顶部悬停天气卡（wxc）与天气详情弹窗（wxw），按 index.html 1:1 还原。

use windows_canvas::DrawingSession;

use crate::gfx::{fw, Painter, Ts, W_NORMAL, W_SEMI};
use crate::icons;
use crate::interact::Hot;
use crate::ui::Ui;
use crate::theme::*;
use crate::wx::{self, WxData};

pub const CARD_W: f32 = 236.0;
pub const WXW_W: f32 = 452.0;
pub const WXW_HERO_R: f32 = 16.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WxTab {
    Daily,
    Hourly,
}

// ===========================================================================
// 悬停天气卡（蓝色卡片）
// ===========================================================================

/// 正常天气数据的悬停卡，`(x, y)` 为卡片左上角，返回卡片高度。
pub fn draw_wx_card(p: &Painter, s: &DrawingSession, x: f32, y: f32, w: &WxData, shadow: bool) -> f32 {
    let h = 269.34f32;
    if shadow {
        p.shadow_rrect(s, x, y, CARD_W, h, 13.0, 25.0, 13.0, rgba(8, 45, 95, 0.55));
    }
    p.fill_rrect_linear(
        s,
        x,
        y,
        CARD_W,
        h,
        13.0,
        168.0,
        &[(0.0, WXC_A), (0.55, WXC_B), (1.0, WXC_C)],
    );
    p.inset_border(s, x, y, CARD_W, h, 13.0, white(0.16), 1.0);

    let left = x + 13.0;
    let right = x + 13.0 + 210.0;
    let cur = w.cur();

    // 城市
    let t_city = Ts::new(12.5, fw(650), 0.0).ls(0.2);
    p.text(s, left, y + 12.5, &w.city, &t_city, WHITE);

    // 现在：图标 42 + 温度 27 + 右侧描述 / 更新时间
    p.icon(s, cur.kind.icon(), x + 8.0, y + 32.5, 42.0, WHITE);
    let t_temp = Ts::new(27.0, W_NORMAL, 27.0).ls(-1.0).tab();
    p.text(s, x + 57.0, y + 40.0, &format!("{}°", wx::js_round(w.current.temp)), &t_temp, WHITE);

    let t_cond = Ts::new(12.0, W_NORMAL, 16.2);
    p.text_right(s, right, y + 38.8, cur.desc, &t_cond, WHITE);
    let t_pub = Ts::new(10.0, W_NORMAL, 13.5);
    p.text_right(s, right, y + 56.0, &w.pub_text(), &t_pub, white(0.72));

    // 分隔线
    p.fill_rect(s, left, y + 82.5, 210.0, 1.0, white(0.22));

    // 实况详情
    let t_h = Ts::new(10.5, fw(650), 0.0).ls(0.6);
    p.text(s, left, y + 92.0, "实况详情", &t_h, white(0.82));

    // 两列事实（CSS grid：两列 space-between，行距 3px）
    let t_fact = Ts::new(11.0, W_NORMAL, 15.95);
    let t_fact_b = Ts::new(11.0, W_SEMI, 15.95);
    let facts = w.card_facts();
    let cell_w = |i: usize| -> (f32, f32) {
        let (lab, val) = &facts[i];
        (p.text_width_full(&t_fact, lab), p.text_width(&t_fact_b, val))
    };
    let mut lw = 0.0f32;
    let mut rw = 0.0f32;
    for i in (0..facts.len()).step_by(2) {
        let (a, b) = cell_w(i);
        lw = lw.max(a + b);
    }
    for i in (1..facts.len()).step_by(2) {
        let (a, b) = cell_w(i);
        rw = rw.max(a + b);
    }
    let col2 = right - rw;
    for row in 0..3usize {
        let fy = y + 109.5 + row as f32 * 18.95;
        for (col, idx) in [(0usize, row * 2), (1usize, row * 2 + 1)] {
            let (lab, val) = &facts[idx];
            let cx = if col == 0 { left } else { col2 };
            let a = p.text_width_full(&t_fact, lab);
            if !lab.is_empty() {
                p.text(s, cx, fy, lab, &t_fact, WHITE);
            }
            p.text(s, cx + a, fy, val, &t_fact_b, WHITE);
        }
    }

    // 三天预报
    p.text(s, left, y + 173.84, "三天预报", &t_h, white(0.82));
    let t_day = Ts::new(11.5, W_NORMAL, 14.95);
    let t_dt = Ts::new(11.5, W_NORMAL, 14.95).ls(0.2).tab();
    for (i, d) in wx::card_days(w).iter().enumerate() {
        let ry = y + 191.34 + i as f32 * 23.0;
        let ty = ry + 3.0;
        p.text(s, left, ty, &d.name, &t_day, white(0.94));
        p.icon(s, d.kind.icon(), x + 47.0, ry, 20.0, WHITE);
        p.text_right(s, right, ty, &d.range, &t_dt, WHITE);
    }
    h
}

/// 加载中 / 获取失败的悬停卡（无天气数据时）。
pub fn draw_wx_card_msg(p: &Painter, s: &DrawingSession, x: f32, y: f32, city: &str, msg: Option<&str>, loading: bool, shadow: bool) -> f32 {
    let t_city = Ts::new(12.5, fw(650), 0.0).ls(0.2);
    let t_load = Ts::new(11.5, W_NORMAL, 0.0);
    let body = if loading {
        format!("正在获取 {} 的天气…", city)
    } else {
        format!("{}，点击重试", msg.unwrap_or("请检查网络连接"))
    };
    let body_h = p.text_height(&t_load);
    let h = if loading { 11.0 + 10.0 + body_h + 6.0 + 12.0 } else { 11.0 + 16.5 + 10.0 + body_h + 6.0 + 12.0 };
    if shadow {
        p.shadow_rrect(s, x, y, CARD_W, h, 13.0, 25.0, 13.0, rgba(8, 45, 95, 0.55));
    }
    p.fill_rrect_linear(s, x, y, CARD_W, h, 13.0, 168.0, &[(0.0, WXC_A), (0.55, WXC_B), (1.0, WXC_C)]);
    p.inset_border(s, x, y, CARD_W, h, 13.0, white(0.16), 1.0);
    if loading {
        p.text(s, x + 13.0, y + 21.0, &body, &t_load, white(0.85));
    } else {
        p.text(s, x + 13.0, y + 11.0, city, &t_city, WHITE);
        p.text(s, x + 13.0, y + 37.5, &body, &t_load, white(0.85));
    }
    h
}

// ===========================================================================
// 天气详情弹窗
// ===========================================================================

fn pane_height(tab: WxTab) -> f32 {
    match tab {
        WxTab::Daily => 155.0,
        WxTab::Hourly => 92.5,
    }
}

/// 事实项排布：返回 (索引, 相对内边距左边的 x, 行 y)。
fn wxw_facts_layout(p: &Painter, w: &WxData, width: f32) -> Vec<(usize, f32, f32)> {
    let inner_w = width - 36.0;
    let t = Ts::new(12.0, W_NORMAL, 0.0).tab();
    let facts = w.detail_facts();
    let mut out = Vec::new();
    let mut cx = 0.0f32;
    let mut ry = 0.0f32;
    for (i, (_, text)) in facts.iter().enumerate() {
        let tw = p.text_width(&t, text);
        let iw = 14.0 + 5.0 + tw;
        if cx > 0.0 && cx + iw > inner_w + 0.01 {
            ry += 16.0 + 6.0;
            cx = 0.0;
        }
        out.push((i, cx, ry));
        cx += iw + 15.0;
    }
    out
}

fn wxw_facts_h(p: &Painter, w: &WxData, width: f32) -> f32 {
    let l = wxw_facts_layout(p, w, width);
    match l.last() {
        Some((_, _, y)) => y + 16.0,
        None => 0.0,
    }
}

fn wxw_tip_h(p: &Painter, w: &WxData, width: f32) -> f32 {
    let t = Ts::new(11.5, W_NORMAL, 17.825);
    let layout = p.fonts.layout_wrap(&t, &w.tip(), width - 36.0);
    layout.metrics().height.max(17.825)
}

fn wxw_hero_height(p: &Painter, w: &WxData, width: f32) -> f32 {
    let facts_h = wxw_facts_h(p, w, width);
    let tip_h = wxw_tip_h(p, w, width);
    14.0 + 28.0 + 16.0 + 65.04 + 13.0 + facts_h + 10.0 + tip_h + 15.0
}

/// 计算弹窗总高度。
pub fn wxw_height(p: &Painter, w: &WxData, tab: WxTab, width: f32) -> f32 {
    wxw_hero_height(p, w, width) + 40.0 + 12.0 + pane_height(tab) + 16.0
}

/// 绘制天气详情弹窗，`(x, y)` 为卡片左上角，`width` 为弹窗宽度（452 或 336），返回卡片高度。
pub fn draw_wx_window(
    p: &Painter,
    s: &DrawingSession,
    ui: &Ui,
    x: f32,
    y: f32,
    width: f32,
    w: &WxData,
    tab: WxTab,
    shadow: bool,
) -> f32 {
    let hero_h = wxw_hero_height(p, w, width);
    let pane_h = pane_height(tab);
    let height = hero_h + 40.0 + 12.0 + pane_h + 16.0;
    let inner_w = width - 36.0;

    // 整个弹窗作为事件目标（遮罩点击关闭；弹窗内点击不关闭）
    ui.add_hot(Hot::WxwDialog, x, y, width, height);

    if shadow {
        p.shadow_rrect(s, x, y, width, height, 16.0, 46.0, 20.0, black(0.6));
    }
    p.fill_rrect(s, x, y, width, height, 16.0, WXW_BG);
    p.inset_border(s, x, y, width, height, 16.0, white(0.08), 1.0);

    // ---------- hero 背景（多层渐变，自下而上） ----------
    p.fill_round_top_linear(
        s,
        x,
        y,
        width,
        hero_h,
        WXW_HERO_R,
        windows_canvas::Vector2::new(x + width / 2.0, y),
        windows_canvas::Vector2::new(x + width / 2.0, y + hero_h),
        &[(0.0, WXW_HERO_TOP), (0.46, WXW_HERO_MID), (1.0, WXW_HERO_BOT)],
    );
    p.fill_round_top_radial(
        s,
        x,
        y,
        width,
        hero_h,
        WXW_HERO_R,
        windows_canvas::Vector2::new(x + 0.08 * width, y + 1.08 * hero_h),
        0.90 * width,
        0.80 * hero_h,
        &[(0.0, rgba(6, 20, 38, 0.6)), (0.62, rgba(6, 20, 38, 0.0))],
    );
    p.fill_round_top_radial(
        s,
        x,
        y,
        width,
        hero_h,
        WXW_HERO_R,
        windows_canvas::Vector2::new(x + 0.88 * width, y - 0.10 * hero_h),
        1.20 * width,
        1.00 * hero_h,
        &[(0.0, rgba(150, 180, 210, 0.5)), (0.56, rgba(150, 180, 210, 0.0))],
    );
    let (p0, p1) = Painter::linear_points(width, hero_h, 115.0);
    p.fill_round_top_linear(
        s,
        x,
        y,
        width,
        hero_h,
        WXW_HERO_R,
        windows_canvas::Vector2::new(x + p0.x, y + p0.y),
        windows_canvas::Vector2::new(x + p1.x, y + p1.y),
        &[
            (0.0, rgba(255, 255, 255, 0.0)),
            (0.30, rgba(255, 255, 255, 0.0)),
            (0.42, rgba(255, 255, 255, 0.05)),
            (0.56, rgba(255, 255, 255, 0.0)),
            (1.0, rgba(255, 255, 255, 0.0)),
        ],
    );
    p.fill_round_top_radial(
        s,
        x,
        y,
        width,
        hero_h,
        WXW_HERO_R,
        windows_canvas::Vector2::new(x + 0.18 * width, y + 0.04 * hero_h),
        0.46 * width,
        0.30 * hero_h,
        &[(0.0, rgba(255, 255, 255, 0.09)), (0.70, rgba(255, 255, 255, 0.0))],
    );
    p.fill_round_top_radial(
        s,
        x,
        y,
        width,
        hero_h,
        WXW_HERO_R,
        windows_canvas::Vector2::new(x + 0.72 * width, y + 0.20 * hero_h),
        0.55 * width,
        0.34 * hero_h,
        &[(0.0, rgba(255, 255, 255, 0.12)), (0.70, rgba(255, 255, 255, 0.0))],
    );

    // ---------- hero 内容 ----------
    let t_loc = Ts::new(15.0, fw(650), 0.0);
    let t_sw = Ts::new(11.0, W_NORMAL, 0.0);
    let name_w = p.text_width(&t_loc, &w.city);
    let sw_w = p.text_width(&t_sw, "切换城市");
    // 定位（切换城市）按钮
    let loc_x = x + 13.0;
    let loc_y = y + 14.0;
    let loc_w = 12.0 + 15.0 + 5.0 + name_w + 5.0 + sw_w;
    ui.add_hot(Hot::WxwLoc, loc_x, loc_y, loc_w, 28.0);
    let h_loc = ui.ham(Hot::WxwLoc);
    if h_loc > 0.001 {
        p.fill_rrect(s, loc_x, loc_y, loc_w, 28.0, 8.0, white(0.14 * h_loc));
    }
    p.icon(s, &icons::LOCATE, x + 19.0, y + 20.5, 15.0, WHITE);
    p.text(s, x + 39.0, y + 19.0, &w.city, &t_loc, WHITE);
    p.text(s, x + 39.0 + name_w + 5.0, y + 21.5, "切换城市", &t_sw, white(0.72));

    // 关闭按钮
    let xb_x = x + width - 46.0;
    let xb_y = y + 14.0;
    ui.add_hot(Hot::WxwClose, xb_x, xb_y, 28.0, 28.0);
    let h_x = ui.ham(Hot::WxwClose);
    if h_x > 0.001 {
        p.fill_rrect(s, xb_x, xb_y, 28.0, 28.0, 8.0, white(0.18 * h_x));
    }
    p.icon(s, &icons::CLOSE, x + width - 39.0, y + 21.0, 14.0, mix(white(0.85), WHITE, h_x));

    let t_pub = Ts::new(11.0, W_NORMAL, 0.0);
    let mut pub_text = w.pub_text();
    if w.stale {
        pub_text.push_str(" · 网络异常，当前显示上次数据");
    }
    p.text(s, x + 18.0, y + 43.0, &pub_text, &t_pub, white(0.72));

    let cur = w.cur();
    let t_temp = Ts::new(62.0, fw(300), 57.04).ls(-2.5).tab();
    let temp_text = format!("{}°", wx::js_round(w.current.temp));
    let temp_w = p.text(s, x + 18.0, y + 66.0, &temp_text, &t_temp, WHITE);

    let cond_x = x + 18.0 + temp_w + 16.0;
    let t_desc = Ts::new(18.0, fw(500), 0.0);
    let desc_w = p.text(s, cond_x, y + 77.0, cur.desc, &t_desc, WHITE);
    let ref_x = cond_x + desc_w + 8.0;
    let ref_y = y + 75.0;
    ui.add_hot(Hot::WxwRefresh, ref_x, ref_y, 26.0, 26.0);
    let h_ref = ui.ham(Hot::WxwRefresh);
    p.fill_ellipse(s, ref_x + 13.0, ref_y + 13.0, 13.0, 13.0, white(0.16 + 0.12 * h_ref));
    let spin = match ui.wxw.as_ref().and_then(|m| m.spin) {
        Some(t) => {
            let pr = ((ui.now - t) / 0.7).clamp(0.0, 1.0) as f32;
            if pr >= 1.0 { 0.0 } else { pr * 360.0 }
        }
        None => 0.0,
    };
    if spin.abs() > 0.001 {
        p.icon_rotated(s, &icons::REFRESH, ref_x + 13.0, ref_y + 13.0, 14.0, spin, WHITE);
    } else {
        p.icon(s, &icons::REFRESH, ref_x + 6.0, ref_y + 6.0, 14.0, WHITE);
    }

    let facts_y = y + 136.04;
    let facts = w.detail_facts();
    let t_fact = Ts::new(12.0, W_NORMAL, 0.0).tab();
    for (i, fx, fy) in wxw_facts_layout(p, w, width) {
        let (icon, text) = &facts[i];
        let ix = x + 18.0 + fx;
        let iy = facts_y + fy;
        p.icon(s, icon, ix, iy + 1.0, 14.0, white(0.85));
        p.text(s, ix + 19.0, iy, text, &t_fact, WHITE);
    }

    let tip_y = facts_y + wxw_facts_h(p, w, width) + 10.0;
    let t_tip = Ts::new(11.5, W_NORMAL, 17.825);
    p.text_wrap(s, x + 18.0, tip_y + 0.5, inner_w, &w.tip(), &t_tip, white(0.86), 17.825);

    // ---------- 标签页 ----------
    let tabs_top = y + hero_h;
    let t_tab = Ts::new(11.5, W_NORMAL, 0.0);
    let t_tab_b = Ts::new(11.5, W_SEMI, 0.0);
    let tab_y = tabs_top + 12.0;
    let mut tx = x + 18.0;
    for (i, label) in ["天气预报", "分时实况"].iter().enumerate() {
        let active = (i == 0) == (tab == WxTab::Daily);
        let tab_kind = if i == 0 { WxTab::Daily } else { WxTab::Hourly };
        let ts = if active { &t_tab_b } else { &t_tab };
        let tw = p.text_width(ts, label);
        let bw = 24.0 + tw;
        ui.add_hot(Hot::WxwTab(tab_kind), tx, tab_y, bw, 28.0);
        let hv = if active { 0.0 } else { ui.ham(Hot::WxwTab(tab_kind)) };
        let bg = if active { white(0.26) } else { white(0.10 + 0.07 * hv) };
        p.fill_rrect(s, tx, tab_y, bw, 28.0, 14.0, bg);
        let th = p.text_height(ts);
        let col = if active { WHITE } else { mix(white(0.75), WHITE, hv) };
        p.text(s, tx + 12.0, tab_y + (28.0 - th) / 2.0, label, ts, col);
        tx += bw + 7.0;
    }

    // ---------- 内容区 ----------
    let body_top = tabs_top + 40.0;
    let pane_y = body_top + 12.0;
    let pane_x = x + 18.0;
    match tab {
        WxTab::Daily => draw_daily_pane(p, s, pane_x, pane_y, inner_w, w),
        WxTab::Hourly => draw_hourly_pane(p, s, pane_x, pane_y, inner_w, w),
    }

    height
}

fn draw_daily_pane(p: &Painter, s: &DrawingSession, x: f32, y: f32, inner_w: f32, w: &WxData) {
    let n = 6usize;
    let col_w = inner_w / n as f32;
    let col_cx = |i: usize| x + (i as f32 + 0.5) * col_w;

    let t_name = Ts::new(12.0, W_NORMAL, 18.0);
    for i in 0..n {
        let Some(d) = w.daily.get(i) else { break };
        let nm = if i == 0 {
            "今天".to_string()
        } else if i == 1 {
            "明天".to_string()
        } else {
            wx::WEEK_S[d.date.weekday_sun0() as usize].to_string()
        };
        p.text_center(s, col_cx(i), y + 1.0, &nm, &t_name, white(0.94));
    }

    for i in 0..n {
        let Some(d) = w.daily.get(i) else { break };
        let is_day = if i == 0 { w.current.is_day } else { true };
        let kind = wx::kind_at(d.code, is_day);
        p.icon(s, kind.icon(), col_cx(i) - 14.0, y + 18.0 + 3.0, 28.0, WHITE);
    }

    let t_hi = Ts::new(12.5, W_NORMAL, 17.0).tab();
    let t_lo = t_hi;
    let t_date = Ts::new(10.5, W_NORMAL, 17.0).tab();
    let his: Vec<f32> = w.daily.iter().take(n).map(|d| wx::js_round(d.tmax) as f32).collect();
    let los: Vec<f32> = w.daily.iter().take(n).map(|d| wx::js_round(d.tmin) as f32).collect();
    for i in 0..his.len() {
        p.text_center(s, col_cx(i), y + 52.0, &format!("{}°", his[i] as i32), &t_hi, WHITE);
    }

    // 折线图
    let chart_y = y + 70.0;
    let cx = |i: usize| (i as f32 + 0.5) / n as f32 * inner_w;
    let h_max = his.iter().cloned().fold(f32::MIN, f32::max);
    let h_min = his.iter().cloned().fold(f32::MAX, f32::min);
    let l_max = los.iter().cloned().fold(f32::MIN, f32::max);
    let l_min = los.iter().cloned().fold(f32::MAX, f32::min);
    let y_hi = |v: f32| -> f32 { 19.0 - if h_max == h_min { 0.5 } else { (v - h_min) / (h_max - h_min) } * 14.0 };
    let y_lo = |v: f32| -> f32 { 44.0 - if l_max == l_min { 0.5 } else { (v - l_min) / (l_max - l_min) } * 14.0 };

    let pts_hi: Vec<windows_canvas::Vector2> = (0..his.len())
        .map(|i| windows_canvas::Vector2::new(x + cx(i), chart_y + y_hi(his[i])))
        .collect();
    let pts_lo: Vec<windows_canvas::Vector2> = (0..los.len())
        .map(|i| windows_canvas::Vector2::new(x + cx(i), chart_y + y_lo(los[i])))
        .collect();
    p.polyline(s, &pts_hi, white(0.82), 1.5);
    p.polyline(s, &pts_lo, white(0.5), 1.5);
    for i in 0..his.len() {
        p.fill_ellipse(s, x + cx(i), chart_y + y_hi(his[i]), 2.4, 2.4, white(0.92));
        p.fill_ellipse(s, x + cx(i), chart_y + y_lo(los[i]), 2.4, 2.4, white(0.7));
    }

    for i in 0..los.len() {
        p.text_center(s, col_cx(i), y + 121.0, &format!("{}°", los[i] as i32), &t_lo, white(0.9));
    }
    for i in 0..n {
        let Some(d) = w.daily.get(i) else { break };
        let s_date = format!("{}/{}", d.date.m, d.date.d);
        p.text_center(s, col_cx(i), y + 138.0, &s_date, &t_date, white(0.58));
    }
}

fn draw_hourly_pane(p: &Painter, s: &DrawingSession, x: f32, y: f32, inner_w: f32, w: &WxData) {
    let cells = wx::hour_cells(w);
    if cells.is_empty() {
        return;
    }
    let col_w = inner_w / 8.0;
    let t_t = Ts::new(11.0, W_NORMAL, 15.0);
    let t_temp = Ts::new(12.5, W_NORMAL, 16.5).tab();
    let t_p = Ts::new(10.5, W_NORMAL, 14.0);
    for (i, c) in cells.iter().take(8).enumerate() {
        let col_x = x + i as f32 * col_w;
        let cx = col_x + col_w / 2.0;
        let top = y + 4.0;
        p.text_center(s, cx, top + 1.0, &c.label, &t_t, white(0.72));
        p.icon(s, c.kind.icon(), cx - 12.0, top + 15.0 + 5.0, 24.0, WHITE);
        p.text_center(s, cx, top + 15.0 + 5.0 + 24.0 + 5.0, &c.temp, &t_temp, WHITE);
        if !c.pop.is_empty() {
            p.text_center(s, cx, top + 15.0 + 5.0 + 24.0 + 5.0 + 16.5 + 5.0, &c.pop, &t_p, WXW_POP);
        }
    }
}
