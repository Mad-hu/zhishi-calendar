//! 交互：命中测试、hover 过渡、点击 / 键盘 / 文本输入的状态机与对外动作（Act）。

use windows_canvas::Rect;

use crate::anim::{ease, OneShot};
use crate::calendar::Date;
use crate::ui::{Picker, PickerKind, Ui, WxModal, WxView};
use crate::ui_settings::{Settings, StTab, WxMode};
use crate::ui_wx::WxTab;

/// 可交互 / 可悬停区域标识。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hot {
    Titlebar,
    /// 标题栏「记事」入口（插件启用时显示在设置齿轮左侧）
    EventsBtn,
    SkinBtn,
    SettingsBtn,
    CloseBtn,
    WxTrigger,
    WxCard,
    WxwMask,
    WxwDialog,
    WxwLoc,
    WxwClose,
    WxwRefresh,
    WxwTab(WxTab),
    YearBtn,
    MonthBtn,
    PrevBtn,
    TodayBtn,
    NextBtn,
    Cell(usize),
    PickerBg,
    PickerNav(i32),
    PickerCell(usize),
    SettingsBg,
    StClose,
    StTab(StTab),
    Opt(WxMode),
    StChip(usize),
    StInput,
    SgBox,
    SgItem(usize),
    /// 常规设置里的「开机自动启动」开关
    AutoStart,
    /// 常规设置里的「显示托盘图标」开关
    TrayIcon,
    /// 关于页的「项目主页」卡片（跳转仓库）
    RepoLink,
    /// 关于页「软件更新」行：立即更新 / 检查更新
    UpdateAction,
    /// 外观选择（0=跟随系统 1=浅色 2=深色）
    Theme(u8),
    /// 布局选择（0=自动 1=竖版 2=左右）
    Layout(u8),
    /// 「天气位置」旁问号：悬停显示说明气泡
    Help,
    /// 设置→功能：记事插件开关
    StEvSw,
    /// 设置→功能：报时与提醒开关 / 时段下拉 / 音色 / 试听 / 自定义音频 / 全天提醒时刻下拉
    StChimeSw,
    StChimeFrom,
    StChimeTo,
    StChimeSound(u8),
    /// 自定义音频音色 chip（索引对应 Settings.chime.files）
    StChimeCustom(usize),
    /// 自定义音频 chip 右上角删除 X（弹出二次确认）
    StChimeCustomDel(usize),
    StChimeTest,
    StChimeFile,
    /// 设置→功能：打开数据目录 / 打开 AI 技能说明
    StDataDir,
    StSkills,
    /// 设置→功能：分别手动重载系统配置（config.json）与待办数据（notes.json）
    StReloadCfg,
    StReloadNotes,
    /// 删除自定义音频二次确认：遮罩 / 取消 / 确认删除
    StDelMask,
    StDelCancel,
    StDelOk,
    /// 功能页选择弹层：遮罩（点空白/关闭）与选项（0..=23 小时；100+m 分钟）
    StPickMask,
    StPickVal(u16),
    /// 设置→皮肤：预设皮肤色卡（0..4）或自定义图片卡（5）
    StSkin(u8),
    /// 设置→皮肤：上传自定义皮肤图片按钮
    StSkinUpload,
    /// 设置→皮肤：图片浓度档位（0..4）
    StSkinLevel(u8),
}

/// 需要宿主（窗口 / 网络 / 持久化）处理的动作。
#[derive(Clone, Debug)]
pub enum Act {
    CloseWindow,
    /// 用当前城市重新获取天气
    Refresh,
    /// 重新定位（自动模式）
    Locate,
    /// 切换到“指定城市”模式（使用已保存城市或默认城市）
    SetModeCity,
    /// 选择快捷城市（索引见 ui_settings::QUICK_CITIES）
    PickChip(usize),
    /// 选择搜索结果城市
    PickSuggest { name: String, lat: f64, lon: f64 },
    /// 搜索城市关键字（已做 320ms 防抖）
    SearchCity(String),
    /// 切换开机自动启动
    SetAutoStart(bool),
    /// 切换系统托盘图标显隐（并持久化）
    SetTrayIcon(bool),
    /// 手动重读磁盘上的 config.json（系统配置）
    ReloadCfg,
    /// 手动重读磁盘上的 notes.json（待办数据）
    ReloadNotes,
    /// 用系统默认浏览器打开项目仓库
    OpenRepo,
    /// 软件更新：已就绪则立即更新，否则重新检查
    UpdateAction,
    /// 切换外观（0=跟随系统 1=浅色 2=深色）
    SetTheme(u8),
    /// 切换布局（0=自动 1=竖版 2=左右）
    SetLayout(u8),
    /// 启用 / 关闭记事插件（加载或卸载 DLL，并持久化偏好）
    SetEventsEnabled(bool),
    /// 打开记事独立窗口（标题栏 ✎ / 双击日期 / 徽标 / 右键菜单）
    OpenEvents,
    /// 整点报时与全天默认提醒时刻变更（写入宿主配置）
    ChimeSet,
    /// 试听整点报时音色（chime / bell / wood / custom）；播放中再次触发为停止
    ChimeTest(String),
    /// 停止试听（关闭设置页或切走功能标签时）
    StopAudio,
    /// 选择本地自定义提示音（打开系统文件选择框）
    ChimePickFile,
    /// 用资源管理器打开数据目录（config.json / notes.json / skills）
    OpenDataDir,
    /// 打开 AI 技能说明（skills\zhishi-calendar\SKILL.md）
    OpenSkills,
    /// 切换皮肤（0..4 预设索引；5 = 启用自定义图片皮肤，若尚未上传过图片则弹出上传对话框）
    SetSkin(u8),
    /// 打开本地图片选择框上传自定义皮肤图片
    SkinPickFile,
    /// 调整自定义皮肤图片浓度档位（0..4）
    SetSkinLevel(u8),
}

impl Ui {
    // ------------------------------------------------------------------
    // 布局记录与命中测试
    // ------------------------------------------------------------------

    /// 绘制时登记一个可交互区域（后登记的层级更高）。
    pub fn add_hot(&self, h: Hot, x: f32, y: f32, w: f32, hgt: f32) {
        let (ox, oy) = self.hot_off.get();
        self.hots.borrow_mut().push((h, Rect::from_xywh(x + ox, y + oy, w, hgt)));
    }

    pub fn clear_hots(&self) {
        self.hots.borrow_mut().clear();
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Hot> {
        let hs = self.hots.borrow();
        for (h, r) in hs.iter().rev() {
            if x >= r.left && y >= r.top && x < r.right && y < r.bottom {
                return Some(*h);
            }
        }
        None
    }

    /// 当前 hover 过渡量（0..1，已缓动）。
    pub fn ham(&self, h: Hot) -> f32 {
        for (k, v) in &self.hov {
            if *k == h {
                return ease(*v);
            }
        }
        0.0
    }

    pub fn take_acts(&mut self) -> Vec<Act> {
        std::mem::take(&mut self.acts)
    }

    // ------------------------------------------------------------------
    // 每帧推进
    // ------------------------------------------------------------------

    pub fn step(&mut self, now: f64) {
        let dt = if self.now <= 0.0 {
            0.016
        } else {
            ((now - self.now) as f32).clamp(0.0, 0.1)
        };
        self.now = now;

        // hover 过渡（.12s ease）
        let cur = self.hover;
        if let Some(h) = cur {
            if !self.hov.iter().any(|(k, _)| *k == h) {
                self.hov.push((h, 0.0));
            }
        }
        let dd = dt / 0.12;
        for (k, v) in self.hov.iter_mut() {
            let tgt = if Some(*k) == cur { 1.0 } else { 0.0 };
            if *v < tgt {
                *v = (*v + dd).min(tgt);
            } else if *v > tgt {
                *v = (*v - dd).max(tgt);
            }
        }
        self.hov.retain(|(k, v)| *v > 0.0 || Some(*k) == cur);

        // 悬停天气卡显隐（.14s ease）
        let card_ok = self.wxw.is_none()
            && self.settings.is_none()
            && matches!(cur, Some(Hot::WxTrigger) | Some(Hot::WxCard));
        self.wxc.target = if self.hover_wx || card_ok { 1.0 } else { 0.0 };
        self.wxc.step(dt, 0.14);

        // 搜索防抖
        if let Some(due) = self.search_due {
            if now >= due {
                self.search_due = None;
                let q = std::mem::take(&mut self.search_q);
                self.acts.push(Act::SearchCity(q));
            }
        }
    }

    /// 是否仍有动画在播放（决定下一帧的定时器间隔）。
    pub fn animating(&self, now: f64) -> bool {
        if self.wxc.active() || self.pop.running(now) || self.picker_anim.running(now) || self.settings_anim.running(now) || self.al_anim.running(now) {
            return true;
        }
        if let Some(m) = &self.wxw {
            if m.anim.running(now) || m.spin.map_or(false, |t| now - t < 0.7) {
                return true;
            }
        }
        for (k, v) in &self.hov {
            if Some(*k) != self.hover || (*v > 0.0 && *v < 1.0) {
                return true;
            }
        }
        false
    }

    // ------------------------------------------------------------------
    // 指针事件
    // ------------------------------------------------------------------

    pub fn pointer_move(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        if !self.dragging {
            self.hover = self.hit(x, y);
        }
    }

    pub fn pointer_leave(&mut self) {
        self.pointer = (-1.0, -1.0);
        self.hover = None;
    }

    pub fn mouse_down(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        let h = self.hit(x, y);
        self.down = h;
        self.hover = h;
        if h == Some(Hot::Titlebar) {
            self.dragging = true;
        }
    }

    pub fn mouse_up(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        let was_drag = self.dragging;
        self.dragging = false;
        let up = self.hit(x, y);
        let down = self.down.take();
        self.hover = up;
        if let (Some(d), Some(u)) = (down, up) {
            if d == u && !was_drag {
                self.click(d);
            }
        }
    }

    // ------------------------------------------------------------------
    // 点击分派
    // ------------------------------------------------------------------

    fn click(&mut self, h: Hot) {
        // 1) 具体控件行为
        match h {
            Hot::Titlebar | Hot::WxwDialog | Hot::PickerBg | Hot::SettingsBg | Hot::SgBox | Hot::Help => {}
            Hot::WxCard => {
                if matches!(self.wx, WxView::Ok(_)) {
                    self.open_modal();
                }
            }
            Hot::EventsBtn => self.acts.push(Act::OpenEvents),
            Hot::SkinBtn => self.open_settings_skin(),
            Hot::SettingsBtn => self.open_settings(),
            Hot::CloseBtn => self.acts.push(Act::CloseWindow),
            Hot::WxTrigger => {
                if matches!(self.wx, WxView::Ok(_)) {
                    self.open_modal();
                } else {
                    self.acts.push(Act::Refresh);
                }
            }
            Hot::WxwMask | Hot::WxwClose => self.close_modal(),
            Hot::WxwLoc => {
                self.close_modal();
                self.open_settings();
            }
            Hot::WxwRefresh => {
                if let Some(m) = &mut self.wxw {
                    m.spin = Some(self.now);
                }
                self.acts.push(Act::Refresh);
            }
            Hot::WxwTab(t) => {
                if let Some(m) = &mut self.wxw {
                    m.tab = t;
                }
            }
            Hot::YearBtn => self.toggle_picker(PickerKind::Year),
            Hot::MonthBtn => self.toggle_picker(PickerKind::Month),
            Hot::PrevBtn => {
                self.close_picker();
                self.shift_month(-1);
            }
            Hot::TodayBtn => self.go_today(),
            Hot::NextBtn => {
                self.close_picker();
                self.shift_month(1);
            }
            Hot::Cell(i) => {
                if let Some(c) = self.cells.get(i) {
                    let d = c.date;
                    self.select_date(d);
                    // 点在格子右上角数字徽标上 → 直接打开记事窗口
                    if self.events_on && self.badge_at(self.pointer.0, self.pointer.1) == Some(crate::ui::day_key(d)) {
                        self.acts.push(Act::OpenEvents);
                    }
                }
            }
            Hot::PickerNav(d) => {
                if let Some(pk) = &mut self.picker {
                    pk.base += d;
                }
            }
            Hot::PickerCell(i) => {
                if let Some(pk) = self.picker {
                    match pk.kind {
                        PickerKind::Year => {
                            let y = pk.base + i as i32;
                            self.close_picker();
                            self.set_view(y, self.view_m, true);
                            self.al_anim.fire(self.now);
                        }
                        PickerKind::Month => {
                            let m = i as u32 + 1;
                            self.close_picker();
                            self.set_view(self.view_y, m, true);
                            self.al_anim.fire(self.now);
                        }
                    }
                }
            }
            Hot::StClose => self.close_settings(),
            Hot::StTab(t) => {
                let mut stop_audio = false;
                if let Some(st) = &mut self.settings {
                    if st.tab != t {
                        stop_audio = st.tab == StTab::Features;
                        st.tab = t;
                        st.scroll = 0.0;
                    }
                }
                if stop_audio {
                    self.acts.push(Act::StopAudio);
                }
            }
            Hot::Opt(mode) => self.click_mode(mode),
            Hot::StChip(i) => self.click_chip(i),
            Hot::StInput => self.focus_input(),
            Hot::SgItem(i) => self.pick_suggest(i),
            Hot::AutoStart => {
                if let Some(st) = &mut self.settings {
                    let v = !st.auto_start;
                    st.auto_start = v;
                    self.auto_start = v;
                    self.acts.push(Act::SetAutoStart(v));
                }
            }
            Hot::TrayIcon => {
                let v = !self.tray_icon;
                self.tray_icon = v;
                if let Some(st) = &mut self.settings {
                    st.tray_icon = v;
                }
                self.acts.push(Act::SetTrayIcon(v));
            }
            Hot::StReloadCfg => {
                self.cfg_reload_flash_until = self.now + 1.8;
                self.acts.push(Act::ReloadCfg);
            }
            Hot::StReloadNotes => {
                self.notes_reload_flash_until = self.now + 1.8;
                self.acts.push(Act::ReloadNotes);
            }
            Hot::RepoLink => self.acts.push(Act::OpenRepo),
            Hot::StDataDir => self.acts.push(Act::OpenDataDir),
            Hot::StSkills => self.acts.push(Act::OpenSkills),
            Hot::UpdateAction => self.acts.push(Act::UpdateAction),
            Hot::Theme(i) => {
                if self.theme != i {
                    self.theme = i;
                    self.acts.push(Act::SetTheme(i));
                }
            }
            Hot::Layout(i) => {
                if self.layout != i {
                    self.layout = i;
                    self.acts.push(Act::SetLayout(i));
                }
            }
            Hot::StEvSw => {
                let v = !self.events_on;
                self.events_on = v;
                if let Some(st) = &mut self.settings {
                    st.ev_on = v;
                }
                self.acts.push(Act::SetEventsEnabled(v));
            }
            Hot::StChimeSw => {
                if let Some(st) = &mut self.settings {
                    st.chime.on = !st.chime.on;
                    self.chime = st.chime.clone();
                    self.acts.push(Act::ChimeSet);
                }
            }
            Hot::StChimeFrom if self.settings.as_ref().is_none_or(|st| st.chime.on) => {
                if let Some(st) = &mut self.settings {
                    st.pick = Some(crate::ui_settings::StPickKind::StartHour);
                }
            }
            Hot::StChimeTo if self.settings.as_ref().is_none_or(|st| st.chime.on) => {
                if let Some(st) = &mut self.settings {
                    st.pick = Some(crate::ui_settings::StPickKind::EndHour);
                }
            }
            Hot::StPickMask => {
                if let Some(st) = &mut self.settings {
                    st.pick = None;
                }
            }
            Hot::StPickVal(v) => self.click_pick_val(v),
            Hot::StChimeSound(idx) if self.settings.as_ref().is_none_or(|st| st.chime.on) => {
                if let Some(st) = &mut self.settings {
                    let s = match idx {
                        1 => "bell",
                        2 => "wood",
                        _ => "chime",
                    };
                    st.chime.sound = s.to_string();
                    self.chime = st.chime.clone();
                    self.acts.push(Act::ChimeSet);
                }
            }
            Hot::StChimeCustom(i) if self.settings.as_ref().is_none_or(|st| st.chime.on) => {
                if let Some(st) = &mut self.settings {
                    if let Some(path) = st.chime.files.get(i).cloned() {
                        st.chime.sound = "custom".into();
                        st.chime.file = path;
                        self.chime = st.chime.clone();
                        self.acts.push(Act::ChimeSet);
                    }
                }
            }
            Hot::StChimeCustomDel(i) if self.settings.as_ref().is_none_or(|st| st.chime.on) => {
                if let Some(st) = &mut self.settings {
                    if let Some(path) = st.chime.files.get(i).cloned() {
                        st.confirm_del = Some(path);
                    }
                }
            }
            Hot::StDelMask | Hot::StDelCancel => {
                if let Some(st) = &mut self.settings {
                    st.confirm_del = None;
                }
            }
            Hot::StDelOk => {
                if let Some(st) = &mut self.settings {
                    if let Some(path) = st.confirm_del.take() {
                        st.chime.remove_file(&path);
                        self.chime = st.chime.clone();
                        self.acts.push(Act::ChimeSet);
                    }
                }
            }
            Hot::StChimeTest if self.settings.as_ref().is_none_or(|st| st.chime.on) => {
                if let Some(st) = &self.settings {
                    self.acts.push(Act::ChimeTest(st.chime.sound.clone()));
                }
            }
            Hot::StChimeFile if self.settings.as_ref().is_none_or(|st| st.chime.on) => {
                self.acts.push(Act::ChimePickFile);
            }
            Hot::StSkin(i) => {
                self.acts.push(Act::SetSkin(i));
            }
            Hot::StSkinUpload => {
                self.acts.push(Act::SkinPickFile);
            }
            Hot::StSkinLevel(lv) => {
                self.acts.push(Act::SetSkinLevel(lv));
            }
            _ => {}
        }

        // 2) 点击日历头部以外区域 → 收起年月选择器
        let in_cal_head = matches!(
            h,
            Hot::YearBtn
                | Hot::MonthBtn
                | Hot::PrevBtn
                | Hot::TodayBtn
                | Hot::NextBtn
                | Hot::PickerBg
                | Hot::PickerNav(_)
                | Hot::PickerCell(_)
        );
        if self.picker.is_some() && !in_cal_head {
            self.close_picker();
        }

        // 3) 点击搜索框区域以外 → 收起建议并失焦
        if let Some(st) = &mut self.settings {
            if !matches!(h, Hot::StInput | Hot::SgItem(_) | Hot::SgBox) {
                st.suggest = None;
                st.focus = false;
            }
        }
    }

    fn click_mode(&mut self, mode: WxMode) {
        let Some(st) = &mut self.settings else { return };
        if st.mode == mode {
            if mode == WxMode::Auto {
                self.acts.push(Act::Locate);
            }
            return;
        }
        st.mode = mode;
        st.suggest = None;
        st.focus = false;
        st.scroll = 0.0;
        self.wx_mode = mode;
        match mode {
            WxMode::Auto => self.acts.push(Act::Locate),
            WxMode::City => self.acts.push(Act::SetModeCity),
        }
    }

    fn click_chip(&mut self, i: usize) {
        let Some(st) = &mut self.settings else { return };
        let Some(name) = st.chips.get(i).copied() else { return };
        st.mode = WxMode::City;
        st.city_name = name.to_string();
        self.city_name = name.to_string();
        self.wx_mode = WxMode::City;
        st.suggest = None;
        st.focus = false;
        self.acts.push(Act::PickChip(i));
    }

    /// 功能页选择弹层点选：整点报时开始 / 结束时段小时。
    fn click_pick_val(&mut self, v: u16) {
        use crate::ui_settings::StPickKind;
        let Some(st) = &mut self.settings else { return };
        let Some(kind) = st.pick else { return };
        match kind {
            StPickKind::StartHour => {
                let h = (v as u32).min(23);
                st.chime.from = h;
                if st.chime.to <= st.chime.from {
                    st.chime.to = (st.chime.from + 1).min(24);
                }
                st.pick = None;
                self.chime = st.chime.clone();
                self.acts.push(Act::ChimeSet);
            }
            StPickKind::EndHour => {
                let h = (v as u32).clamp(1, 24);
                st.chime.to = h;
                if st.chime.to <= st.chime.from {
                    st.chime.from = st.chime.to.saturating_sub(1).min(23);
                }
                st.pick = None;
                self.chime = st.chime.clone();
                self.acts.push(Act::ChimeSet);
            }
        }
    }

    fn focus_input(&mut self) {
        if let Some(st) = &mut self.settings {
            st.focus = true;
        }
    }

    fn pick_suggest(&mut self, i: usize) {
        let Some(st) = &mut self.settings else { return };
        let Some(list) = &st.suggest else { return };
        let Some(it) = list.get(i).cloned() else { return };
        st.query = it.name.clone();
        st.city_name = it.name.clone();
        st.mode = WxMode::City;
        st.suggest = None;
        st.focus = false;
        self.city_name = it.name.clone();
        self.wx_mode = WxMode::City;
        self.acts.push(Act::PickSuggest {
            name: it.name,
            lat: it.lat,
            lon: it.lon,
        });
    }

    // ------------------------------------------------------------------
    // 面板状态切换
    // ------------------------------------------------------------------

    pub fn open_settings(&mut self) {
        self.close_picker();
        self.settings = Some(Settings::new(self.wx_mode, &self.city_name));
        if let Some(st) = &mut self.settings {
            st.geo_failed = self.geo_failed;
            st.auto_start = self.auto_start;
            st.tray_icon = self.tray_icon;
            st.ev_on = self.events_on;
            st.ev_count = self.ev_count;
            st.ev_mem = self.ev_mem.clone();
            st.chime = self.chime.clone();
        }
        self.settings_anim.fire(self.now);
        self.search_due = None;
    }

    /// 打开设置并直接进入「皮肤」页（标题栏快捷皮肤按钮）。
    pub fn open_settings_skin(&mut self) {
        self.open_settings();
        if let Some(st) = &mut self.settings {
            st.tab = StTab::Skin;
            st.scroll = 0.0;
        }
    }

    /// 设置页滚轮滚动（delta 为 WM_MOUSEWHEEL 的原始增量，120 = 一格）。
    /// 接管时同步刷新 hover（滚动后指针下的控件可能已变化）。
    pub fn settings_wheel(&mut self, delta: f32) -> bool {
        let max = self.settings_max_scroll.get();
        let Some(st) = &mut self.settings else { return false };
        if st.pick.is_some() || st.confirm_del.is_some() || max <= 0.5 {
            return true;
        }
        let next = (st.scroll - delta * 0.35).clamp(0.0, max);
        if (next - st.scroll).abs() > 0.01 {
            st.scroll = next;
            self.hover = self.hit(self.pointer.0, self.pointer.1);
        }
        true
    }

    pub fn close_settings(&mut self) {
        if self.settings.is_some() {
            self.acts.push(Act::StopAudio);
        }
        self.settings = None;
        self.search_due = None;
    }

    fn open_modal(&mut self) {
        let mut a = OneShot::new(0.2);
        a.fire(self.now);
        self.wxw = Some(WxModal {
            tab: WxTab::Daily,
            anim: a,
            spin: None,
        });
        self.wxc.set_now(0.0);
    }

    fn close_modal(&mut self) {
        self.wxw = None;
    }

    fn toggle_picker(&mut self, kind: PickerKind) {
        let same = matches!(&self.picker, Some(pk) if pk.kind == kind);
        if same {
            self.close_picker();
            return;
        }
        let was_none = self.picker.is_none();
        self.picker = Some(Picker {
            kind,
            base: self.view_y.div_euclid(12) * 12,
        });
        if was_none {
            self.picker_anim.fire(self.now);
        }
    }

    fn close_picker(&mut self) {
        self.picker = None;
    }

    fn set_view(&mut self, y: i32, m: u32, keep_day: bool) {
        self.view_y = y;
        self.view_m = m;
        let max_d = crate::calendar::days_in_month(y, m);
        let day = if keep_day { self.selected.d.min(max_d) } else { self.selected.d.min(max_d) };
        self.selected = Date::new(y, m, day);
        self.rebuild();
    }

    pub fn shift_month(&mut self, delta: i32) {
        let total = self.view_y * 12 + (self.view_m as i32 - 1) + delta;
        let y = total.div_euclid(12);
        let m = total.rem_euclid(12) as u32 + 1;
        self.set_view(y, m, true);
        self.al_anim.fire(self.now);
    }

    pub fn go_today(&mut self) {
        self.selected = self.today;
        self.view_y = self.today.y;
        self.view_m = self.today.m;
        self.close_picker();
        self.rebuild();
        self.al_anim.fire(self.now);
    }

    pub fn move_selected(&mut self, days: i64) {
        let s = self.selected.add_days(days);
        self.selected = s;
        self.view_y = s.y;
        self.view_m = s.m;
        self.rebuild();
        self.al_anim.fire(self.now);
    }

    pub fn select_date(&mut self, d: Date) {
        self.selected = d;
        self.view_y = d.y;
        self.view_m = d.m;
        self.close_picker();
        self.rebuild();
        self.al_anim.fire(self.now);
    }

    // ------------------------------------------------------------------
    // 键盘 / 文本输入
    // ------------------------------------------------------------------

    const VK_BACK: u32 = 0x08;
    const VK_RETURN: u32 = 0x0D;
    const VK_ESCAPE: u32 = 0x1B;
    const VK_LEFT: u32 = 0x25;
    const VK_UP: u32 = 0x26;
    const VK_RIGHT: u32 = 0x27;
    const VK_DOWN: u32 = 0x28;
    const VK_T: u32 = 0x54;

    /// 键盘按下（WM_KEYDOWN）；返回是否已处理（拦截系统默认行为）。
    pub fn key_down(&mut self, vk: u32) -> bool {
        // 搜索框获得焦点时的编辑键
        if self.in_search_input() {
            match vk {
                Self::VK_ESCAPE => {
                    if let Some(st) = &mut self.settings {
                        st.suggest = None;
                        st.focus = false;
                    }
                    self.search_due = None;
                    return true;
                }
                Self::VK_BACK => {
                    if let Some(st) = &mut self.settings {
                        if st.query.pop().is_some() {
                            self.on_query_changed();
                        }
                    }
                    return true;
                }
                Self::VK_RETURN => {
                    let first = self
                        .settings
                        .as_ref()
                        .and_then(|st| st.suggest.as_ref().and_then(|l| if l.is_empty() { None } else { Some(()) }));
                    if first.is_some() {
                        self.pick_suggest(0);
                    }
                    return true;
                }
                _ => return false,
            }
        }

        if vk == Self::VK_ESCAPE {
            if self.settings.as_ref().map_or(false, |st| st.suggest.is_some()) {
                if let Some(st) = &mut self.settings {
                    st.suggest = None;
                }
                return true;
            }
            if self.wxw.is_some() {
                self.close_modal();
                return true;
            }
            if let Some(st) = &mut self.settings {
                if st.confirm_del.is_some() {
                    st.confirm_del = None;
                    return true;
                }
                if st.pick.is_some() {
                    st.pick = None;
                    return true;
                }
            }
            if self.settings.is_some() {
                self.close_settings();
                return true;
            }
            if self.picker.is_some() {
                self.close_picker();
                return true;
            }
            return false;
        }

        // 天气详情打开时，方向键等不作用于日历
        if self.wxw.is_some() {
            return false;
        }
        if self.settings.is_some() {
            return false;
        }
        match vk {
            Self::VK_LEFT => {
                self.close_picker();
                self.shift_month(-1);
                true
            }
            Self::VK_RIGHT => {
                self.close_picker();
                self.shift_month(1);
                true
            }
            Self::VK_UP => {
                self.move_selected(-7);
                true
            }
            Self::VK_DOWN => {
                self.move_selected(7);
                true
            }
            Self::VK_T => {
                self.go_today();
                true
            }
            _ => false,
        }
    }

    fn in_search_input(&self) -> bool {
        matches!(&self.settings, Some(st) if st.focus && st.tab == StTab::General && st.mode == WxMode::City)
    }

    /// 字符输入（WM_CHAR）。
    pub fn char_input(&mut self, ch: char) {
        if !self.in_search_input() {
            return;
        }
        if ch.is_control() {
            return;
        }
        if let Some(st) = &mut self.settings {
            if st.query.chars().count() >= 40 {
                return;
            }
            st.query.push(ch);
        }
        self.on_query_changed();
    }

    fn on_query_changed(&mut self) {
        let q = self.settings.as_ref().map(|st| st.query.trim().to_string()).unwrap_or_default();
        if q.is_empty() {
            self.search_due = None;
            if let Some(st) = &mut self.settings {
                st.suggest = None;
            }
        } else {
            self.search_q = q;
            self.search_due = Some(self.now + 0.32);
        }
    }
}
