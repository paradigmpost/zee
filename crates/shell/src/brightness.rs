//! Screen brightness key commands (plans/0005, Order 1.3).
//!
//! PowerDevil runs standalone on every zee login and handles backlight and DDC
//! brightness. Under KWin, PowerDevil registers brightness keys with
//! kglobalaccel; on niri (which has no kglobalaccel), niri `binds` call
//! `zee msg brightness-up|brightness-down|brightness-up-small|brightness-down-small`,
//! which call PowerDevil's `org.kde.ScreenBrightness.AdjustBrightnessStep`
//! D-Bus API. PowerDevil then sends the OSD back through zee's
//! `org.kde.osdService` (`osd.rs`).

use anyhow::{Context as _, Result};
use gpui::App;
use zbus::blocking::Connection;

use crate::commands;

const BUS_NAME: &str = "org.kde.ScreenBrightness";
const OBJECT_PATH: &str = "/org/kde/ScreenBrightness";
const INTERFACE: &str = "org.kde.ScreenBrightness";

/// PowerDevil's `BrightnessLogic::StepAdjustmentAction` enum values (checked
/// against `libpowerdevilcore.so.6.8.4`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
enum StepAction {
    Increase = 0,
    Decrease = 1,
    IncreaseSmall = 2,
    DecreaseSmall = 3,
}

/// PowerDevil's `ScreenBrightnessController::IndicatorHint::ShowIndicator`.
const SHOW_INDICATOR: u32 = 0;

impl StepAction {
    fn command(self) -> &'static str {
        match self {
            StepAction::Increase => "brightness-up",
            StepAction::Decrease => "brightness-down",
            StepAction::IncreaseSmall => "brightness-up-small",
            StepAction::DecreaseSmall => "brightness-down-small",
        }
    }
}

/// Registers `brightness-up`, `brightness-down`, `brightness-up-small` and
/// `brightness-down-small`.
pub fn init(cx: &mut App) {
    for action in [
        StepAction::Increase,
        StepAction::Decrease,
        StepAction::IncreaseSmall,
        StepAction::DecreaseSmall,
    ] {
        commands::register(action.command(), move |cx| adjust(action, cx), cx);
    }
}

fn adjust(action: StepAction, cx: &mut App) {
    cx.spawn(async move |cx| {
        let result = cx
            .background_executor()
            .spawn(async move { adjust_step(action) })
            .await;
        match result {
            Ok(()) => log::info!("brightness: {}", action.command()),
            Err(err) => log::error!("brightness: {} failed: {err:#}", action.command()),
        }
    })
    .detach();
}

fn adjust_step(action: StepAction) -> Result<()> {
    let bus = Connection::session().context("connecting to the session bus")?;
    bus.call_method(
        Some(BUS_NAME),
        OBJECT_PATH,
        Some(INTERFACE),
        "AdjustBrightnessStep",
        &(action as u32, SHOW_INDICATOR),
    )
    .context("org.kde.ScreenBrightness.AdjustBrightnessStep")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_action_values_match_powerdevil() {
        assert_eq!(StepAction::Increase as u32, 0);
        assert_eq!(StepAction::Decrease as u32, 1);
        assert_eq!(StepAction::IncreaseSmall as u32, 2);
        assert_eq!(StepAction::DecreaseSmall as u32, 3);
    }
}
