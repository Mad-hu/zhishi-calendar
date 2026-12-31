//! 天气相关浮层：顶部悬停天气卡（wxc）与天气详情弹窗（wxw），按 index.html 1:1 还原。

use windows_canvas::DrawingSession;

use crate::gfx::{fw, Painter, Ts, W_NORMAL, W_SEMI};
use crate::icons;
use crate::interact::Hot;
use crate::ui::Ui;
use crate::theme::*;
use crate::wx::{self, WxData};

pub const CARD_W: f32 = 236.0;
/// 横版悬停天气卡宽度（横向双栏：左实况、右三天预报）
pub const CARD_W_LAND: f32 = 330.0;
pub const WXW_W: f32 = 452.0;
/// 横版天气详情弹窗宽度与左侧天空实况栏宽度
pub const WXW_W_LAND: f32 = 652.0;
pub const WXW_HERO_W_LAND: f32 = 228.0;
pub const WXW_HERO_R: f32 = 16.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WxTab {
    Daily,
    Hourly,
}

// ===========================================================================
// 悬停天气卡（蓝色卡片）
// ===========================================================================

/// 悬停天气卡高度（竖版）
pub const WX_CARD_H: f32 = 269.34;
/// 悬停天气卡高度（横版横向排布，整体落在主面板内部，不改变窗口尺寸）
pub const WX_CARD_H_LAND: f32 = 138.0;

/// 正常天气数据的悬停卡，`(x, y)` 为卡片左上角，返回卡片高度。
/// `land` = 横版横向双栏（左列实况、右列三天预报），否则为竖版卡片。
pub fn draw_wx_card(p: &Painter, s: &DrawingSession, x: f32, y: f32, w: &WxData, shadow: bool, land: bool) -> f32 {
    let cw = if land { CARD_W_LAND } else { CARD_W };
    let h = if land { WX_CARD_H_LAND } else { WX_CARD_H };
    if shadow {
        p.shadow_rrect(s, x, y, cw, h, 13.0, 25.0, 13.0, rgba(8, 45, 95, 0.45));
    }
    if crate::ui::glass_enabled() {
        // 全局液态玻璃：玻璃底 + 半透明蓝调 + 水滴高光与亮边，透出下方背景
        let tint = |gx: f32, gy: f32| {
            p.fill_rrect_linear(
                s,
                gx,
                gy,
                cw,
                h,
                13.0,
                168.0,
                &[
                    (0.0, rgba(0x43, 0xa6, 0xf4, 0.72)),
                    (0.55, rgba(0x24, 0x84, 0xe2, 0.68)),
                    (1.0, rgba(0x13, 0x67, 0xc9, 0.66)),
                ],
            );
        };
        crate::ui::fill_card_tinted(p, s, x, y, cw, h, 13.0, Some(&tint));
    } else {
        p.fill_rrect_linear(
            s,
            x,
            y,
            cw,
            h,
            13.0,
            168.0,
            &[(0.0, WXC_A), (0.55, WXC_B), (1.0, WXC_C)],
        );
        p.inset_border(s, x, y, cw, h, 13.0, white(0.16), 1.0);
    }
    if land {
        draw_wx_card_land_body(p, s, x, y, w);
    } else {
        draw_wx_card_portrait_body(p, s, x, y, cw, w);
    }
    h
}

/// 横版横向悬停卡内部：与 index.html `.flyout.landscape .wxc` 坐标一致
fn draw_wx_card_land_body(p: &Painter, s: &DrawingSession, x: f32, y: f32, w: &WxData) {
    let cur = w.cur();
    // 左栏（x+12 .. x+170，宽 158）：城市 / 现在 / 3 行实况
    let t_city = Ts::new(12.5, fw(650), 0.0).ls(0.2);
    p.text(s, x + 12.0, y + 10.0, &w.city, &t_city, WHITE);

    p.icon(s, cur.kind.icon(), x + 8.0, y + 34.0, 38.0, WHITE);
    let t_temp = Ts::new(25.0, W_NORMAL, 25.0).ls(-1.0).tab();
    p.text(s, x + 50.0, y + 40.5, &format!("{}°", wx::js_round(w.current.temp)), &t_temp, WHITE);

    let col1_right = x + 170.0;
    let t_cond = Ts::new(11.0, W_NORMAL, 15.0);
    p.text_right(s, col1_right, y + 38.2, cur.desc, &t_cond, WHITE);
    let t_pub = Ts::new(10.0, W_NORMAL, 13.5);
    p.text_right(s, col1_right, y + 53.5, &w.pub_text(), &t_pub, white(0.72));

    // 3 行 × 2 列实况（两列 space-between：左列 x+12，右列右缘对齐 x+170）
    let t_fact = Ts::new(10.5, W_NORMAL, 15.2);
    let t_fact_b = Ts::new(10.5, W_SEMI, 15.2);
    let facts = w.card_facts();
    for row in 0..3usize {
        let fy = y + 78.0 + row as f32 * 17.2;
        for (col, idx) in [(0usize, row * 2), (1usize, row * 2 + 1)] {
            if idx >= facts.len() {
                continue;
            }
            let (lab, val) = &facts[idx];
            let vw = p.text_width(&t_fact_b, val);
            let lw = if lab.is_empty() { 0.0 } else { p.text_width_full(&t_fact, lab) + 2.0 };
            let fx = if col == 0 { x + 12.0 } else { col1_right - (lw + vw) };
            if !lab.is_empty() {
                p.text(s, fx, fy, lab, &t_fact, WHITE);
            }
            p.text(s, fx + lw, fy, val, &t_fact_b, WHITE);
        }
    }

    // 分隔竖线 + 右栏三天预报（文字起点 x+199，右缘 x+318）
    p.fill_rect(s, x + 178.0, y + 11.0, 1.0, 92.0, white(0.2));
    let t_h = Ts::new(10.0, fw(650), 14.0).ls(0.4);
    p.text(s, x + 199.0, y + 11.5, "三天预报", &t_h, white(0.82));
    let t_day = Ts::new(11.0, W_NORMAL, 15.0);
    let t_dt = Ts::new(11.0, W_NORMAL, 15.0).ls(0.2).tab();
    for (i, d) in wx::card_days(w).iter().enumerate() {
        let ry = y + 29.0 + i as f32 * 22.0;
        p.text(s, x + 199.0, ry + 2.6, &d.name, &t_day, white(0.94));
        p.icon(s, d.kind.icon(), x + 232.0, ry, 20.0, WHITE);
        p.text_right(s, x + 318.0, ry + 2.6, &d.range, &t_dt, WHITE);
    }
}

fn draw_wx_card_portrait_body(p: &Painter, s: &DrawingSession, x: f32, y: f32, card_w: f32, w: &WxData) {
    let split_y = 82.5f32;
    let fact_title_y = 92.0f32;
    let facts_y = 109.5f32;
    let facts_step = 18.95f32;
    let fc_title_y = 173.84f32;
    let day_y = 191.34f32;
    let day_step = 23.0f32;
    let left = x + 13.0;
    let right = x + card_w - 13.0;
    let cur = w.cur();

    let t_city = Ts::new(12.5, fw(650), 0.0).ls(0.2);
    p.text(s, left, y + 12.5, &w.city, &t_city, WHITE);

    p.icon(s, cur.kind.icon(), x + 8.0, y + 32.5, 42.0, WHITE);
    let t_temp = Ts::new(27.0, W_NORMAL, 27.0).ls(-1.0).tab();
    p.text(s, x + 57.0, y + 40.0, &format!("{}°", wx::js_round(w.current.temp)), &t_temp, WHITE);

    let t_cond = Ts::new(12.0, W_NORMAL, 16.2);
    p.text_right(s, right, y + 38.8, cur.desc, &t_cond, WHITE);
    let t_pub = Ts::new(10.0, W_NORMAL, 13.5);
    p.text_right(s, right, y + 56.0, &w.pub_text(), &t_pub, white(0.72));

    p.fill_rect(s, left, y + split_y, right - left, 1.0, white(0.22));

    let t_h = Ts::new(10.5, fw(650), 0.0).ls(0.6);
    p.text(s, left, y + fact_title_y, "实况详情", &t_h, white(0.82));

    let t_fact = Ts::new(11.0, W_NORMAL, 15.95);
    let t_fact_b = Ts::new(11.0, W_SEMI, 15.95);
    let facts = w.card_facts();
    let cell_w = |i: usize| -> (f32, f32) {
        let (lab, val) = &facts[i];
        (p.text_width_full(&t_fact, lab), p.text_width(&t_fact_b, val))
    };
    let mut rw = 0.0f32;
    for i in (1..facts.len()).step_by(2) {
        let (a, b) = cell_w(i);
        rw = rw.max(a + b);
    }
    let col2 = right - rw;
    for row in 0..3usize {
        let fy = y + facts_y + row as f32 * facts_step;
        for (col, idx) in [(0usize, row * 2), (1usize, row * 2 + 1)] {
            if idx >= facts.len() {
                continue;
            }
            let (lab, val) = &facts[idx];
            let cx = if col == 0 { left } else { col2 };
            let a = p.text_width_full(&t_fact, lab);
            if !lab.is_empty() {
                p.text(s, cx, fy, lab, &t_fact, WHITE);
            }
            p.text(s, cx + a, fy, val, &t_fact_b, WHITE);
        }
    }

    p.text(s, left, y + fc_title_y, "三天预报", &t_h, white(0.82));
    let t_day = Ts::new(11.5, W_NORMAL, 14.95);
    let t_dt = Ts::new(11.5, W_NORMAL, 14.95).ls(0.2).tab();
    for (i, d) in wx::card_days(w).iter().enumerate() {
        let ry = y + day_y + i as f32 * day_step;
        let ty = ry + 3.0;
        p.text(s, left, ty, &d.name, &t_day, white(0.94));
        p.icon(s, d.kind.icon(), x + 47.0, ry, 20.0, WHITE);
        p.text_right(s, right, ty, &d.range, &t_dt, WHITE);
    }
}

/// 加载中 / 获取失败的悬停卡（无天气数据时）。`w` 为卡片宽度（竖版 236 / 横版 330）。
pub fn draw_wx_card_msg(p: &Painter, s: &DrawingSession, x: f32, y: f32, w: f32, city: &str, msg: Option<&str>, loading: bool, shadow: bool) -> f32 {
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
        p.shadow_rrect(s, x, y, w, h, 13.0, 25.0, 13.0, rgba(8, 45, 95, 0.45));
    }
    if crate::ui::glass_enabled() {
        let tint = |gx: f32, gy: f32| {
            p.fill_rrect_linear(
                s,
                gx,
                gy,
                w,
                h,
                13.0,
                168.0,
                &[
                    (0.0, rgba(0x43, 0xa6, 0xf4, 0.72)),
                    (0.55, rgba(0x24, 0x84, 0xe2, 0.68)),
                    (1.0, rgba(0x13, 0x67, 0xc9, 0.66)),
                ],
            );
        };
        crate::ui::fill_card_tinted(p, s, x, y, w, h, 13.0, Some(&tint));
    } else {
        p.fill_rrect_linear(s, x, y, w, h, 13.0, 168.0, &[(0.0, WXC_A), (0.55, WXC_B), (1.0, WXC_C)]);
        p.inset_border(s, x, y, w, h, 13.0, white(0.16), 1.0);
    }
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

/// 横版详情弹窗提示文字高度与总高度（两种标签共用，切换标签不改变尺寸）
pub fn wxw_height_land(p: &Painter, w: &WxData) -> f32 {
    241.5 + wxw_land_tip_h(p, w) + 15.0
}

fn wxw_land_tip_h(p: &Painter, w: &WxData) -> f32 {
    let t = Ts::new(11.0, W_NORMAL, 16.5);
    p.fonts.layout_wrap(&t, &w.tip(), 198.0).metrics().height.max(16.5)
}

/// 绘制天气详情弹窗，`(x, y)` 为卡片左上角，`width` 为弹窗宽度（452 或 336 / 横版 652），返回卡片高度。
#[allow(clippy::too_many_arguments)]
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
    land: bool,
) -> f32 {
    if land {
        return draw_wx_window_land(p, s, ui, x, y, w, tab, shadow);
    }
    let hero_h = wxw_hero_height(p, w, width);
    let pane_h = pane_height(tab);
    let height = hero_h + 40.0 + 12.0 + pane_h + 16.0;
    let inner_w = width - 36.0;

    // 整个弹窗作为事件目标（遮罩点击关闭；弹窗内点击不关闭）
    ui.add_hot(Hot::WxwDialog, x, y, width, height);

    if shadow {
        p.shadow_rrect(s, x, y, width, height, 16.0, 46.0, 20.0, black(0.6));
    }
    if crate::ui::glass_enabled() {
        // 全局液态玻璃：玻璃底 + 深色藏青半透明色调，弹窗像一块浮在磨砂水面上的深色玻璃
        let tint = |gx: f32, gy: f32| {
            p.fill_rrect(s, gx, gy, width, height, 16.0, rgba(14, 28, 42, 0.80));
        };
        crate::ui::fill_card_tinted(p, s, x, y, width, height, 16.0, Some(&tint));
    } else {
        p.fill_rrect(s, x, y, width, height, 16.0, WXW_BG);
        p.inset_border(s, x, y, width, height, 16.0, white(0.08), 1.0);
    }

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

/// 横版天气详情弹窗：左侧天空实况（228 宽），右侧标签页 + 预报内容；尺寸与标签无关。
fn draw_wx_window_land(
    p: &Painter,
    s: &DrawingSession,
    ui: &Ui,
    x: f32,
    y: f32,
    w: &WxData,
    tab: WxTab,
    shadow: bool,
) -> f32 {
    let width = WXW_W_LAND;
    let height = wxw_height_land(p, w);
    ui.add_hot(Hot::WxwDialog, x, y, width, height);

    if shadow {
        p.shadow_rrect(s, x, y, width, height, 16.0, 46.0, 20.0, black(0.6));
    }
    if crate::ui::glass_enabled() {
        // 全局液态玻璃：玻璃底 + 深色藏青半透明色调，弹窗像一块浮在磨砂水面上的深色玻璃
        let tint = |gx: f32, gy: f32| {
            p.fill_rrect(s, gx, gy, width, height, 16.0, rgba(14, 28, 42, 0.80));
        };
        crate::ui::fill_card_tinted(p, s, x, y, width, height, 16.0, Some(&tint));
    } else {
        p.fill_rrect(s, x, y, width, height, 16.0, WXW_BG);
        p.inset_border(s, x, y, width, height, 16.0, white(0.08), 1.0);
    }

    // 左侧天空实况背景：裁剪到左栏矩形内绘制大圆角渐变，得到「左圆角、右直角」
    let clip = windows_canvas::Rect::from_xywh(x, y, WXW_HERO_W_LAND, height);
    s.with_clip(&clip, || {
        let hw = WXW_HERO_W_LAND + 16.0;
        p.fill_rrect_linear(
            s,
            x,
            y,
            hw,
            height,
            WXW_HERO_R,
            150.0,
            &[(0.0, WXW_HERO_TOP), (0.52, WXW_HERO_MID), (1.0, WXW_HERO_BOT)],
        );
        p.fill_rect_radial(
            s,
            x,
            y,
            hw,
            height,
            WXW_HERO_R,
            windows_canvas::Vector2::new(x + 0.88 * WXW_HERO_W_LAND, y + 0.12 * height),
            1.1 * WXW_HERO_W_LAND,
            0.9 * height,
            &[(0.0, rgba(170, 205, 235, 0.35)), (0.6, rgba(170, 205, 235, 0.0))],
        );
    });
    // 重新描一遍外边框，保证边缘干净
    p.inset_border(s, x, y, width, height, 16.0, white(0.08), 1.0);

    // ---------- 左侧内容 ----------
    let cur = w.cur();
    let t_loc = Ts::new(15.0, fw(650), 0.0);
    let t_sw = Ts::new(11.0, W_NORMAL, 0.0);
    let name_w = p.text_width(&t_loc, &w.city);
    let sw_w = p.text_width(&t_sw, "切换城市");
    let loc_x = x + 10.0;
    let loc_y = y + 15.0;
    let loc_w = 26.0 + name_w + 5.0 + sw_w;
    ui.add_hot(Hot::WxwLoc, loc_x, loc_y, loc_w, 26.0);
    let h_loc = ui.ham(Hot::WxwLoc);
    if h_loc > 0.001 {
        p.fill_rrect(s, loc_x, loc_y, loc_w, 26.0, 8.0, white(0.14 * h_loc));
    }
    p.icon(s, &icons::LOCATE, x + 16.0, y + 20.5, 15.0, WHITE);
    p.text(s, x + 36.0, y + 19.5, &w.city, &t_loc, WHITE);
    p.text(s, x + 36.0 + name_w + 5.0, y + 22.0, "切换城市", &t_sw, white(0.72));

    let xb_x = x + WXW_HERO_W_LAND - 15.0 - 28.0;
    let xb_y = y + 14.0;
    ui.add_hot(Hot::WxwClose, xb_x, xb_y, 28.0, 28.0);
    let h_x = ui.ham(Hot::WxwClose);
    if h_x > 0.001 {
        p.fill_rrect(s, xb_x, xb_y, 28.0, 28.0, 8.0, white(0.18 * h_x));
    }
    p.icon(s, &icons::CLOSE, xb_x + 7.0, xb_y + 7.0, 14.0, mix(white(0.85), WHITE, h_x));

    let t_pub = Ts::new(10.5, W_NORMAL, 0.0);
    let mut pub_text = w.pub_text();
    if w.stale {
        pub_text.push_str(" · 网络异常，当前显示上次数据");
    }
    p.text_trim(s, x + 15.0, y + 43.0, 198.0, &pub_text, &t_pub, white(0.72));

    let t_temp = Ts::new(54.0, fw(300), 50.0).ls(-2.0).tab();
    let temp_text = format!("{}°", wx::js_round(w.current.temp));
    let temp_w = p.text(s, x + 15.0, y + 63.0, &temp_text, &t_temp, WHITE);

    let cond_x = x + 15.0 + temp_w + 8.0;
    let t_desc = Ts::new(16.0, fw(500), 0.0);
    let max_dw = ((x + 166.0) - cond_x).max(24.0);
    let desc_w = p.text_trim(s, cond_x, y + 71.0, max_dw, cur.desc, &t_desc, WHITE);
    let ref_x = (cond_x + desc_w + 6.0).min(x + 176.0);
    let ref_y = y + 70.0;
    ui.add_hot(Hot::WxwRefresh, ref_x, ref_y, 24.0, 24.0);
    let h_ref = ui.ham(Hot::WxwRefresh);
    p.fill_ellipse(s, ref_x + 12.0, ref_y + 12.0, 12.0, 12.0, white(0.16 + 0.12 * h_ref));
    let spin = match ui.wxw.as_ref().and_then(|m| m.spin) {
        Some(t) => {
            let pr = ((ui.now - t) / 0.7).clamp(0.0, 1.0) as f32;
            if pr >= 1.0 { 0.0 } else { pr * 360.0 }
        }
        None => 0.0,
    };
    if spin.abs() > 0.001 {
        p.icon_rotated(s, &icons::REFRESH, ref_x + 12.0, ref_y + 12.0, 13.0, spin, WHITE);
    } else {
        p.icon(s, &icons::REFRESH, ref_x + 5.5, ref_y + 5.5, 13.0, WHITE);
    }

    let facts = w.detail_facts();
    let t_fact = Ts::new(11.5, W_NORMAL, 15.0).tab();
    for (i, (icon, text)) in facts.iter().take(6).enumerate() {
        let iy = y + 123.0 + i as f32 * 19.0;
        p.icon(s, icon, x + 15.0, iy + 1.5, 13.0, white(0.85));
        p.text_trim(s, x + 34.0, iy + 0.5, 184.0, text, &t_fact, WHITE);
    }

    let t_tip = Ts::new(11.0, W_NORMAL, 16.5);
    p.text_wrap(s, x + 15.0, y + 241.5, 198.0, &w.tip(), &t_tip, white(0.86), 16.5);

    // ---------- 右侧标签页 ----------
    let t_tab = Ts::new(11.5, W_NORMAL, 0.0);
    let t_tab_b = Ts::new(11.5, W_SEMI, 0.0);
    let tab_y = y + 14.0;
    let mut tx = x + WXW_HERO_W_LAND + 18.0;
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

    // ---------- 右侧内容 ----------
    let inner_w = width - WXW_HERO_W_LAND - 36.0;
    let pane_x = x + WXW_HERO_W_LAND + 18.0;
    match tab {
        WxTab::Daily => draw_daily_pane(p, s, pane_x, y + 77.5, inner_w, w),
        WxTab::Hourly => draw_hourly_pane(p, s, pane_x, y + 109.6, inner_w, w),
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
        p.text_center(s, cx, top + 4.0, &c.label, &t_t, white(0.72));
        p.icon(s, c.kind.icon(), cx - 12.0, top + 24.0, 24.0, WHITE);
        p.text_center(s, cx, top + 53.0, &c.temp, &t_temp, WHITE);
        if !c.pop.is_empty() {
            p.text_center(s, cx, top + 74.0, &c.pop, &t_p, WXW_POP);
        }
    }
}
