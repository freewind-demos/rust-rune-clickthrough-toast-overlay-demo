//! 一个不抢前台应用焦点、鼠标点击完全穿透的短时提示胶囊（HUD Toast）。
//!
//! 结构分两层：普通主窗口只负责「触发」，真正的提示画在一个独立原生浮窗里。
//! 浮窗把鼠标事件整块放过去（点它等于点它下面的应用），倒计时走完自己隐藏。

mod toast;

use std::time::Duration;

use rune::{
    Align, App, AppSpec, Color, Cx, El, OverlayHandle, OverlayInput, OverlayOptions,
    OverlayPlacement, OverlaySpec, RunOptions, ScreenEdge, Tx, WindowSpec, col, el, text,
};
use toast::Countdown;

/// 浮窗画布尺寸（点）。画布比胶囊略大，四周留白必须保持全透明。
const CANVAS: (f32, f32) = (320.0, 64.0);
/// 胶囊实体尺寸（点）：高度定死，圆角直接取半径 = 高度 / 2，得到标准胶囊形。
const CAPSULE: (f32, f32) = (296.0, 48.0);
/// 胶囊左右内边距（点），文案和进度条都从这里开始。
const INSET: f32 = 16.0;
/// 提示文案。界面上只留这一句内容，其他说明都在 README。
const MESSAGE: &str = "已保存";
/// 进度条的帧间隔：33ms ≈ 30fps，够顺滑，又不会让浮窗常驻满速出帧。
const TICK: Duration = Duration::from_millis(33);

const INK: Color = Color { r: 0.93, g: 0.94, b: 0.96, a: 1.0 };
/// 胶囊底色带一点透明度：浮在任意桌面上都不像一块实心色板。
const CAPSULE_FILL: Color = Color { r: 0.07, g: 0.08, b: 0.10, a: 0.94 };
/// 胶囊描边，只在浅色桌面上勾出轮廓。
const CAPSULE_EDGE: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.10 };
const ACCENT: Color = Color { r: 0.33, g: 0.85, b: 0.55, a: 1.0 };
/// 主窗口的「桌面」底色：用一个偏浅的中性灰，胶囊贴上去能看清对比度。
const DESKTOP: Color = Color { r: 0.62, g: 0.65, b: 0.70, a: 1.0 };
const TRIGGER: Color = Color { r: 0.20, g: 0.23, b: 0.28, a: 1.0 };

/// 胶囊本体：内容与倒计时比例共同决定样子，主窗口预览和真实浮窗共用这一个函数。
fn capsule(fraction: f64, message: &str) -> El {
    let track = CAPSULE.0 - INSET * 2.0; // 进度条满长
    let mut body = el()
        .size(CAPSULE.0, CAPSULE.1)
        .radius(CAPSULE.1 / 2.0)
        .fill(CAPSULE_FILL)
        .border(1.0, CAPSULE_EDGE);
    if !message.is_empty() {
        // 文案绝对定位：胶囊高度固定，不靠内边距撑，避免不同字号把胶囊撑变形。
        body = body.child(text(message).absolute(INSET + 4.0, 15.0).color(INK));
        // 剩余时间进度条：宽度跟着 fraction 收缩，归零那一刻正好消失。
        body = body.child(
            el()
                .absolute(INSET, CAPSULE.1 - 11.0)
                .size(track * fraction as f32, 2.0)
                .radius(1.0)
                .fill(ACCENT),
        );
    }
    body
}

/// 浮窗自身的状态。倒计时和文案都在这里，浮窗只画它。
struct ToastState {
    countdown: Countdown,
    /// 到期要清空，所以不能直接用常量。
    message: &'static str,
    /// 上一次 poll 的绝对时钟，用来算帧间隔；`None` 表示刚 arm 过，下一帧 dt 按 0 算。
    last_t: Option<f64>,
    /// 自己的句柄：到期时从 poll 里调 `hide()` 自关闭。
    handle: Option<OverlayHandle<ToastState>>,
}

impl ToastState {
    /// 重新武装：回满时长、恢复文案、清掉时间基准。
    ///
    /// 清 `last_t` 是关键：浮窗可能隐藏了十几分钟才被再次弹出，
    /// 如果沿用上一次的时间戳，第一帧的 dt 会把整段空档算进倒计时，胶囊闪现即消失。
    fn arm(&mut self) {
        self.countdown.reset();
        self.message = MESSAGE;
        self.last_t = None;
    }
}

impl Default for ToastState {
    fn default() -> Self {
        Self { countdown: Countdown::default(), message: MESSAGE, last_t: None, handle: None }
    }
}

/// 浮窗视图。根元素绝对不能有任何填充：留白处才是真透明，鼠标才能穿过去。
fn toast_view(s: &ToastState, _: &mut Cx<ToastState>) -> El {
    el().size(CANVAS.0, CANVAS.1).child(
        capsule(s.countdown.fraction(), s.message)
            .absolute((CANVAS.0 - CAPSULE.0) / 2.0, (CANVAS.1 - CAPSULE.1) / 2.0),
    )
}

/// 浮窗的每帧回调：递减倒计时，走到 0 就清空文案并隐藏自己。
fn toast_poll(s: &mut ToastState, t: f64, tx: &mut Tx) -> bool {
    // poll 拿到的 t 是运行时的绝对时钟，倒计时需要的是差值。
    let dt = s.last_t.map_or(0.0, |last| t - last);
    s.last_t = Some(t);
    if !s.countdown.is_visible() {
        return false;
    }
    // 显式排下一帧：不做常驻动画，只在这 3 秒里以 30fps 出帧推进进度条。
    tx.wake_after(TICK);
    if s.countdown.tick(dt) {
        // 先清文案再隐藏：即使某些平台隐藏有一帧延迟，也不会闪出过期内容。
        s.message = "";
        if let Some(handle) = &s.handle {
            handle.hide();
        }
    }
    true
}

/// 主窗口状态：只存浮窗句柄，触发按钮要用。
#[derive(Default)]
struct MainState {
    toast: Option<OverlayHandle<ToastState>>,
}

/// 主窗口视图：上面是胶囊预览（和浮窗同一个 `capsule` 函数），下面一个触发按钮。
fn main_view(_: &MainState, _: &mut Cx<MainState>) -> El {
    col()
        .w_full()
        .h_full()
        .center()
        .gap(28.0)
        .fill(DESKTOP)
        .child(capsule(1.0, MESSAGE))
        .child(
            el()
                .padding(12.0)
                .radius(10.0)
                .fill(TRIGGER)
                .child(text("显示提示").color(INK))
                .on_press(|s: &mut MainState| {
                    let Some(toast) = &s.toast else { return };
                    // 先 arm 再 show：浮窗出现的第一帧就是满时长，不会从半截开始。
                    toast.update(|t, _| t.arm());
                    toast.show();
                }),
        )
}

fn main() {
    // accessory：这个 demo 不该抢 Dock 和菜单栏，浮窗才是主角。
    rune::run_windows_with(RunOptions { accessory: true }, |_| {
        let mut app =
            App::new(AppSpec::new("HUD toast", (360.0, 260.0), MainState::default, main_view));

        let overlay = app.overlay(
            // `interactive: false` 是 OverlaySpec::new 的默认值；这里再显式写 `OverlayInput::None`，
            // 意思是「整块画布一次点击都不接收」，连 hover 都不进，点击直接落到下面的应用上。
            OverlaySpec::new("hud-toast", CANVAS, toast_view)
                .options(OverlayOptions {
                    input: OverlayInput::None,
                    // 贴屏幕底边、居中、距离底边 140 点：避开 Dock 大概高度与常见水印位置。
                    placement: Some(OverlayPlacement::Edge {
                        edge: ScreenEdge::Bottom,
                        margin: 140.0,
                        align: Align::Center,
                        inset: 0.0,
                    }),
                    ..Default::default()
                })
                // macOS 上抬到 5 级：压住普通窗口，但仍然是非激活面板，不会把前台应用抢走。
                .macos_level(5)
                .poll(toast_poll),
            ToastState::default(),
        );

        // 浮窗需要自己的句柄来自关闭（poll 里 hide）。
        let self_handle = overlay.clone();
        overlay.update(move |s, _| s.handle = Some(self_handle));
        // 主窗口需要浮窗句柄来 pop 提示。
        let window_handle = overlay.clone();
        app.handle().update(move |s, _| s.toast = Some(window_handle));

        vec![WindowSpec::from_app("hud-toast-trigger", app)]
    });
}
