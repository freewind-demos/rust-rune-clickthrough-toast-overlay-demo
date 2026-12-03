//! 短时提示的倒计时纯逻辑。
//!
//! 这里故意不碰 rune、不碰 Overlay、不碰真实时钟：胶囊什么时候过期是纯函数，
//! 可以脱离窗口系统用 `cargo test` 断言，不必真的把浮窗挂在屏幕上等 3 秒。

/// 默认存活时长（秒）。短到不打扰，长到来得及看清一行字。
pub const DURATION: f64 = 3.0;

/// 一个只会往下走的倒计时。
///
/// 存「剩余秒数」而不是「截止时间戳」，是因为调用方拿到的是相邻两帧的时间差：
/// 用累减的剩余量，帧率高帧率低都只影响平滑度，不影响总时长。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Countdown {
    /// 满时长，`reset()` 回到这里。
    duration: f64,
    /// 剩余秒数，恒在 `0.0..=duration`。
    remaining: f64,
}

impl Countdown {
    /// 用给定时长新建。非法时长（0、负数、NaN、无穷）一律回落到 [`DURATION`]，
    /// 免得写成 0 时提示一帧都看不见。
    pub fn new(duration: f64) -> Self {
        let duration = if duration.is_finite() && duration > 0.0 { duration } else { DURATION };
        Self { duration, remaining: duration }
    }

    /// 只有当测试要断言具体秒数时才需要读内部值，界面侧只看 [`Countdown::fraction`]。
    #[cfg(test)]
    pub fn duration(&self) -> f64 {
        self.duration
    }

    #[cfg(test)]
    pub fn remaining(&self) -> f64 {
        self.remaining
    }

    /// 是否还在计时（还有剩余时间）。
    pub fn is_visible(&self) -> bool {
        self.remaining > 0.0
    }

    /// 回满时长：再次触发 `show()` 时调用，让同一个浮窗可以反复弹出。
    pub fn reset(&mut self) {
        self.remaining = self.duration;
    }

    /// 前进 `dt` 秒，返回「这一步正好走到 0」。
    ///
    /// 返回值只在归零的那一次为 `true`，调用方据此播放一次收尾动作（清空文案 + 隐藏浮窗），
    /// 不会每帧重复隐藏。`dt` 为 0、负数或 NaN 时直接忽略：显示器休眠唤醒、
    /// 两帧时间戳相同这类情况，不该让倒计时凭空跳变。
    pub fn tick(&mut self, dt: f64) -> bool {
        if self.remaining <= 0.0 || !(dt > 0.0) {
            return false;
        }
        self.remaining = (self.remaining - dt).max(0.0);
        self.remaining == 0.0
    }

    /// 剩余比例 `0.0..=1.0`，给胶囊底部的进度条用。
    pub fn fraction(&self) -> f64 {
        (self.remaining / self.duration).clamp(0.0, 1.0)
    }
}

impl Default for Countdown {
    fn default() -> Self {
        Self::new(DURATION)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_full_and_visible() {
        let c = Countdown::new(2.0);
        assert_eq!(c.duration(), 2.0);
        assert_eq!(c.remaining(), 2.0);
        assert_eq!(c.fraction(), 1.0);
        assert!(c.is_visible());
    }

    #[test]
    fn invalid_duration_falls_back() {
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(Countdown::new(bad).duration(), DURATION, "bad duration {bad}");
        }
    }

    #[test]
    fn tick_counts_down_and_shrinks_fraction() {
        let mut c = Countdown::new(1.0);
        assert!(!c.tick(0.25));
        assert_eq!(c.remaining(), 0.75);
        assert_eq!(c.fraction(), 0.75);
        assert!(!c.tick(0.25));
        assert_eq!(c.remaining(), 0.5);
        assert!(c.is_visible());
    }

    #[test]
    fn expiry_reports_once_and_stays_hidden() {
        let mut c = Countdown::new(0.5);
        assert!(!c.tick(0.3));
        // 这一步越过 0：返回 true，且剩余量被夹到 0，不会出现负数进度。
        assert!(c.tick(0.3));
        assert_eq!(c.remaining(), 0.0);
        assert_eq!(c.fraction(), 0.0);
        assert!(!c.is_visible());
        // 已经归零后再 tick 不该重复报告，否则调用方会反复 hide。
        assert!(!c.tick(0.3));
        assert!(!c.tick(1e9));
    }

    #[test]
    fn oversized_step_expires_immediately() {
        // 大跳变（比如帧被卡住很久）也应该一次性走完，而不是补帧补齐。
        let mut c = Countdown::new(1.0);
        assert!(c.tick(10.0));
        assert_eq!(c.remaining(), 0.0);
    }

    #[test]
    fn non_positive_and_nan_steps_are_ignored() {
        let mut c = Countdown::new(1.0);
        for dt in [0.0, -0.5, f64::NAN, f64::NEG_INFINITY] {
            assert!(!c.tick(dt), "dt {dt} should be ignored");
            assert_eq!(c.remaining(), 1.0, "dt {dt} should not change state");
        }
    }

    #[test]
    fn reset_restores_full_duration() {
        let mut c = Countdown::new(1.0);
        assert!(c.tick(2.0));
        assert!(!c.is_visible());
        c.reset();
        assert_eq!(c.remaining(), 1.0);
        assert!(c.is_visible());
    }
}
