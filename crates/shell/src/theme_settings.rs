use gpui::{App, Font, Pixels, font, px};
use theme::{ThemeSettingsProvider, UiDensity};

/// Zed's UI font, by its GPUI alias: GPUI maps `.ZedSans` to IBM Plex Sans
/// (gpui `text_system.rs`), loaded from the bundled fonts.
const UI_FONT: &str = ".ZedSans";
const UI_FONT_FAMILY: &str = "IBM Plex Sans";
const UI_FONT_SIZE: f32 = 14.;
pub const MONO_FONT_FAMILY: &str = "Lilex";
const MONO_FONT_SIZE: f32 = 14.;

/// The fonts zee uses, by their real family names: for `theme_export`.
pub struct Fonts {
    pub ui_family: &'static str,
    pub ui_size: f32,
    pub mono_family: &'static str,
    pub mono_size: f32,
}

pub fn fonts() -> Fonts {
    Fonts {
        ui_family: UI_FONT_FAMILY,
        ui_size: UI_FONT_SIZE,
        mono_family: MONO_FONT_FAMILY,
        mono_size: MONO_FONT_SIZE,
    }
}

/// Fixed theme settings until the shell has its own config.
pub struct ShellThemeSettings {
    ui_font: Font,
    buffer_font: Font,
}

impl ShellThemeSettings {
    pub fn new() -> Self {
        Self {
            ui_font: font(UI_FONT),
            buffer_font: font(MONO_FONT_FAMILY),
        }
    }
}

impl ThemeSettingsProvider for ShellThemeSettings {
    fn ui_font<'a>(&'a self, _cx: &'a App) -> &'a Font {
        &self.ui_font
    }

    fn buffer_font<'a>(&'a self, _cx: &'a App) -> &'a Font {
        &self.buffer_font
    }

    fn ui_font_size(&self, _cx: &App) -> Pixels {
        px(UI_FONT_SIZE)
    }

    fn buffer_font_size(&self, _cx: &App) -> Pixels {
        px(MONO_FONT_SIZE)
    }

    fn ui_density(&self, _cx: &App) -> UiDensity {
        UiDensity::Default
    }
}
