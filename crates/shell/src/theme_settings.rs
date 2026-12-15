use gpui::{App, Font, Pixels, font, px};
use theme::{ThemeSettingsProvider, UiDensity};

/// Fixed theme settings until the shell has its own config.
pub struct ShellThemeSettings {
    ui_font: Font,
    buffer_font: Font,
}

impl ShellThemeSettings {
    pub fn new() -> Self {
        Self {
            // Zed's UI font (IBM Plex Sans), loaded from the bundled fonts.
            ui_font: font(".ZedSans"),
            buffer_font: font("Lilex"),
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
        px(14.)
    }

    fn buffer_font_size(&self, _cx: &App) -> Pixels {
        px(14.)
    }

    fn ui_density(&self, _cx: &App) -> UiDensity {
        UiDensity::Default
    }
}
