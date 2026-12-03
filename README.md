# rust-rune-clickthrough-toast-overlay-demo

## 简介

用 rune 画一个短时浮动提示胶囊（HUD Toast）：贴在屏幕底部中央弹出，鼠标点击完全穿透，不抢前台应用焦点，3 秒倒计时走完自己隐藏。

它只验证一件事：一个**独立**的、穿透的、非激活的浮窗，能不能在任何桌面状态下稳定地把一句结果提示画出来又收回去。

## 快速开始

### 环境要求

macOS 14 或更高。Rust 需要支持 edition 2024 的工具链（rustc 1.85+）。首次编译要从 git 拉 rune 及其依赖，需要能访问网络，耗时约一分钟以上。

依赖里 `[patch.crates-io]` 的那一串不是可选项：rune 用的是自己 fork 的 `winit` / `wgpu-hal` / `naga`，patch 的 rev 必须和 `rune` 的 rev 一模一样，否则 cargo 会同时解析出上游 `winit`，运行时窗口事件和浮窗后端对不上。

### 运行

```bash
cargo run
```

会打开一个 360×260 的小窗口：里面是胶囊的预览和一个「显示提示」按钮。点按钮，屏幕底部中央（距底边 140 点）弹出真正的胶囊，绿色进度条从满走到零，然后胶囊消失。再点可以反复触发。

无头出图（真实 GPU 渲染，不弹窗）：

```bash
cargo run -- --snap /tmp/toast.png --scale 2 --size 360x260
```

倒计时逻辑的单元测试：

```bash
cargo test
```

## 注意事项

无头模式（`--snap`）下 rune 不创建浮窗，拍到的是主窗口里的同款胶囊预览。预览和真浮窗共用同一个 `capsule()` 函数，所以样式是等价的，但「穿透」「不抢焦点」「隐藏」这些行为只能在真实桌面上看。

**手动验证穿透**：打开任意前台应用（比如文本编辑器）并把光标停在屏幕下方，回到本 demo 点「显示提示」，然后在胶囊出现的位置点击、拖动、滚动滚轮。预期是这个前台应用照常收到这些操作，胶囊完全没有反应，并且触发时前台应用的标题栏没有变灰——它始终没有被抢走过焦点。

**为什么提示不能画在父浮层里**：短时反馈提示（后台浮层关闭后的「已保存」之类）如果画在即将隐藏的那个父浮层内部，它就继承了父浮层的生命周期——父浮层一 `hide()`，提示跟着一起消失，或者父浮层本身正在做退出动画、尺寸变化、被调用方改成不可见，提示就被裁掉、被动画带走、或者干脆一帧都没画出来。父浮层的状态是不受提示控制的：调用方可能随时关闭它、移动它、把它切到别的显示器。所以短时提示必须是平级的独立浮窗，只有它自己的倒计时能决定它什么时候消失，这样父浮层关不关、怎么关，都不影响这句提示画不画出来。

**为什么还留一个主窗口**：rune 允许 `App::windowless()` 只挂浮窗，但那样就没有可点的触发源。本 demo 需要一个能反复点的按钮来观察「弹出 → 倒计时 → 自动消失」的完整循环，所以保留一个普通窗口只做触发器。

**不要长时间挂着**：这个 demo 的浮窗只活 3 秒，`hide()` 之后 macOS 上整块 NSPanel 会被 order out，没有残留的透明窗口吃掉点击。

## 教程

### 两个状态，两条运行时

`ToastState` 是浮窗自己的状态（倒计时、文案、自己的句柄），`MainState` 是主窗口的状态（只存一个浮窗句柄）。rune 里每个 window / overlay 各有一个 `Runtime`，状态类型互不相干，`ToastState::default()` 和 `MainState::default()` 各自独立，浮窗的 `poll` 不会碰窗口的状态。

浮窗和窗口之间靠 `OverlayHandle<T>` 通信，它是 `Clone` 的，可以从任意线程调用：

```rust
let self_handle = overlay.clone();
overlay.update(move |s, _| s.handle = Some(self_handle)); // 浮窗拿自己的句柄，供 poll 里 hide()
let window_handle = overlay.clone();
app.handle().update(move |s, _| s.toast = Some(window_handle)); // 窗口拿浮窗句柄，供按钮 pop()
```

这两个 `update` 只是把闭包排进对应运行时的队列，在事件线程上执行，所以 `ToastState` 里出现「自己持有自己的句柄」这种环形引用是安全的（进程退出时一起释放，不需要打破）。

### 穿透、位置、层级三件事

```rust
OverlayOptions {
    input: OverlayInput::None,                 // 整块画布一次点击都不接收，连 hover 都不进
    placement: Some(OverlayPlacement::Edge {
        edge: ScreenEdge::Bottom,
        margin: 140.0,                         // 距屏幕底边 140 点
        align: Align::Center,
        inset: 0.0,
    }),
    ..Default::default()
}
.macos_level(5)                                // 压在普通窗口之上，但仍是不可激活面板
.poll(toast_poll)
```

`OverlayInput::None` 是「完全穿透」，比 `Regions` 更彻底：`Regions` 下带 `El::hit()` 的元素仍会拦截指针，这里一个都不留，整块画布从输入区域里摘掉。不抢焦点则是另一条链路：默认的 `KeyPolicy::None` 让 macOS 后端把浮窗放进非激活的 `NSPanel`，`order front` 时不取 key window，所以出现和消失都不会把前台应用顶下去。`macos_level(5)` 只影响叠放顺序（普通窗口是 0，浮动窗口是 3），跟激活策略是两码事——觉得「浮窗一出现就抢焦点」，九成是把 level 和 key window 搞混了。

`OverlayPlacement::Edge` 的 `margin` 是距边距离、`inset` 是沿边方向的额外内缩；居中对齐时 `inset` 无所谓，写 0 最省心。

### 根元素必须真的空

浮窗视图的根节点不能有填充：

```rust
fn toast_view(s: &ToastState, _: &mut Cx<ToastState>) -> El {
    el().size(CANVAS.0, CANVAS.1).child(capsule(...).absolute(...))  // 根没有 .fill()
}
```

根节点不填色，留白处才会是真正的透明像素（`OverlaySpec::view` 的约定：根节点留给空白，空白就保持透明）。要是给根节点铺一层半透明底色，整块 320×64 的画布会变成一个灰方块，胶囊再圆也没用。点击要不要穿透跟填充无关，只看 `OverlayInput`：填充只影响「看得见什么」，输入策略才决定「点得到谁」。胶囊用 `.absolute()` 摆在画布正中，不靠 flex 居中——画布尺寸是常量，绝对定位比居中约束更好推理，也不会因为文案长度变化把画布撑开。

### 倒计时为什么不用「截止时间戳」

`poll` 每帧拿到的是运行时的绝对时钟 `t`，倒计时需要的是「距离上一次过了多久」，所以状态里存 `last_t`，用 `t - last_t` 得到 `dt`，再交给纯逻辑 `Countdown::tick(dt)` 累减。

这里有个必踩的坑：浮窗可能隐藏十几分钟才被再次弹出。如果 `arm()` 不清掉 `last_t`，重新 `show()` 后的第一帧 `dt` 会是「隐藏的整段时间」，倒计时一步跨到 0——胶囊闪一下就没。所以 `arm()` 把 `last_t` 置 `None`，下一帧的 `dt` 按 0 算。

`Countdown::tick(dt)` 的返回值语义是「这一步正好归零」，只在归零那一次为 `true`，调用方据此做一次收尾（清文案 + `hide()`），不会每帧重复隐藏。`dt` 为 0、负数或 NaN 一律忽略：显示器休眠唤醒、两帧时间戳相同这类情况不该让倒计时凭空跳变。

### 帧从哪来

浮窗平时不出帧。倒计时需要进度条真的在动，只能在 `poll` 里显式排下一帧：

```rust
tx.wake_after(TICK);   // TICK = 33ms
```

倒计时归零后 `poll` 提前 return `false`，`wake_after` 不再排，浮窗彻底静止。这比常驻一个 60fps 的动画循环省得多，也不会让一个 3 秒的提示变成常驻的 GPU 占用。

### 纯逻辑单独出来

`src/toast.rs` 里的 `Countdown` 不依赖 rune、不读真实时钟、不碰窗口：`tick(dt)` 是纯函数，`fraction()` 给出 0..=1 的剩余比例给进度条用。`cargo test` 里 7 条断言覆盖了满时长起步、非法时长回落、递增递减、归零只报告一次、大跳变一次性走完、非法 `dt` 忽略、`reset()` 复原。这样「3 秒后消失」这件事不用真的把浮窗挂在屏幕上等三秒来验证。
