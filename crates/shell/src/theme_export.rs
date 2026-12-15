//! `zee export-theme DIR`: zee's look as plain files, for the parts of the
//! desktop that aren't GPUI (plans/0001 §1): the KWin lock screen (QML), the
//! KDE color scheme and KWin decoration (plans/0003 §2), niri's config.
//!
//! Everything comes from what zee itself renders with: the theme from the
//! same registry `theme::init` uses, fonts and sizes from zee's own constants.
//! So the files can't drift from zee; regenerate them when zee changes.
//!
//! Writes, into DIR:
//! - `tokens.json`: the tokens, for scripts and generators. Colors are
//!   `#rrggbbaa`; sizes are logical pixels.
//! - `Tokens.qml` + `qmldir`: the same tokens as a QML singleton
//!   (`import "DIR"` then `Tokens.background`). QML colors are `#aarrggbb`.

use std::{fmt::Write as _, path::Path};

use anyhow::{Context as _, Result};
use gpui::Hsla;
use serde_json::{Map, Value, json};
use theme::{DEFAULT_DARK_THEME, Theme, ThemeRegistry};

use crate::{panel::PANEL_HEIGHT, theme_settings};

/// Bumped when a token is renamed or removed; adding tokens keeps it.
const VERSION: u32 = 1;

/// GPUI's rem size: zee doesn't change it.
const REM: f32 = 16.;

pub fn export(dir: &Path) -> Result<()> {
    let tokens = tokens()?;
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let write = |name: &str, contents: String| {
        let path = dir.join(name);
        std::fs::write(&path, contents).with_context(|| format!("writing {}", path.display()))
    };
    write("tokens.json", serde_json::to_string_pretty(&tokens)? + "\n")?;
    write("Tokens.qml", qml(&tokens))?;
    write("qmldir", "singleton Tokens 1.0 Tokens.qml\n".to_string())?;
    Ok(())
}

/// The theme zee renders with (see `theme::init` with `LoadThemes::JustBase`).
fn theme() -> Result<std::sync::Arc<Theme>> {
    ThemeRegistry::new(Box::new(()))
        .get(DEFAULT_DARK_THEME)
        .map_err(|err| anyhow::anyhow!("theme {DEFAULT_DARK_THEME:?}: {err}"))
}

fn tokens() -> Result<Value> {
    let theme = theme()?;
    let c = theme.colors();
    let s = theme.status();
    let colors: Vec<(&str, Hsla)> = vec![
        // Surfaces, back to front.
        ("background", c.background),
        ("surface", c.surface_background),
        ("editorBackground", c.editor_background),
        ("elevatedSurface", c.elevated_surface_background),
        ("panel", c.panel_background),
        ("titleBar", c.title_bar_background),
        ("titleBarInactive", c.title_bar_inactive_background),
        // Lines.
        ("border", c.border),
        ("borderVariant", c.border_variant),
        ("borderFocused", c.border_focused),
        // Text and icons.
        ("text", c.text),
        ("textMuted", c.text_muted),
        ("textPlaceholder", c.text_placeholder),
        ("textAccent", c.text_accent),
        ("icon", c.icon),
        ("iconMuted", c.icon_muted),
        ("iconAccent", c.icon_accent),
        // Interactive elements (buttons, rows).
        ("elementBackground", c.element_background),
        ("elementHover", c.element_hover),
        ("elementActive", c.element_active),
        ("elementSelected", c.element_selected),
        ("ghostElementHover", c.ghost_element_hover),
        // Status.
        ("error", s.error),
        ("warning", s.warning),
        ("success", s.success),
        ("info", s.info),
    ];
    let colors: Map<String, Value> = colors
        .into_iter()
        .map(|(name, color)| (name.to_string(), Value::String(hex_rgba(color))))
        .collect();
    let fonts = theme_settings::fonts();
    Ok(json!({
        "version": VERSION,
        "theme": theme.name.to_string(),
        "appearance": if theme.appearance().is_light() { "light" } else { "dark" },
        "colors": colors,
        "fonts": {
            "ui": { "family": fonts.ui_family, "size": fonts.ui_size },
            "mono": { "family": fonts.mono_family, "size": fonts.mono_size },
        },
        // GPUI's rounded_sm / _md / _lg, as zee's popovers and cards use them.
        "radius": {
            "sm": 0.125 * REM,
            "md": 0.375 * REM,
            "lg": 0.5 * REM,
        },
        // Zed's spacing steps at the default density (ui::DynamicSpacing).
        "spacing": [0, 1, 2, 3, 4, 6, 8, 12, 16, 20, 24],
        "panel": { "height": PANEL_HEIGHT },
    }))
}

/// `#rrggbbaa`, CSS order.
fn hex_rgba(color: Hsla) -> String {
    let [r, g, b, a] = rgba8(color);
    format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
}

/// `#aarrggbb`, QML's order.
fn hex_argb(color: Hsla) -> String {
    let [r, g, b, a] = rgba8(color);
    format!("#{a:02x}{r:02x}{g:02x}{b:02x}")
}

fn rgba8(color: Hsla) -> [u8; 4] {
    let rgba = color.to_rgb();
    [rgba.r, rgba.g, rgba.b, rgba.a].map(|v| (v.clamp(0., 1.) * 255.).round() as u8)
}

/// Parses `#rrggbbaa` back, for the QML file.
fn parse_rgba(hex: &str) -> Option<Hsla> {
    let v = u32::from_str_radix(hex.strip_prefix('#')?, 16).ok()?;
    Some(
        gpui::Rgba {
            r: ((v >> 24) & 0xff) as f32 / 255.,
            g: ((v >> 16) & 0xff) as f32 / 255.,
            b: ((v >> 8) & 0xff) as f32 / 255.,
            a: (v & 0xff) as f32 / 255.,
        }
        .into(),
    )
}

fn qml(tokens: &Value) -> String {
    let mut out = String::from(
        "// Generated by `zee export-theme`; don't edit. See tokens.json.\n\
         pragma Singleton\n\
         import QtQuick\n\n\
         QtObject {\n",
    );
    let _ = writeln!(
        out,
        "    readonly property int version: {}",
        tokens["version"]
    );
    let _ = writeln!(
        out,
        "    readonly property string theme: {}",
        tokens["theme"]
    );
    let _ = writeln!(
        out,
        "    readonly property string appearance: {}",
        tokens["appearance"]
    );
    out.push('\n');
    if let Some(colors) = tokens["colors"].as_object() {
        for (name, value) in colors {
            let color = value.as_str().and_then(parse_rgba).map(hex_argb);
            let _ = writeln!(
                out,
                "    readonly property color {name}: \"{}\"",
                color.unwrap_or_default()
            );
        }
    }
    out.push('\n');
    for (prefix, font) in [
        ("ui", &tokens["fonts"]["ui"]),
        ("mono", &tokens["fonts"]["mono"]),
    ] {
        let _ = writeln!(
            out,
            "    readonly property string {prefix}FontFamily: {}",
            font["family"]
        );
        let _ = writeln!(
            out,
            "    readonly property real {prefix}FontSize: {}",
            font["size"]
        );
    }
    out.push('\n');
    for size in ["sm", "md", "lg"] {
        let name = format!("radius{}{}", size[..1].to_uppercase(), &size[1..]);
        let _ = writeln!(
            out,
            "    readonly property real {name}: {}",
            tokens["radius"][size]
        );
    }
    let _ = writeln!(
        out,
        "    readonly property var spacing: {}",
        tokens["spacing"]
    );
    let _ = writeln!(
        out,
        "    readonly property real panelHeight: {}",
        tokens["panel"]["height"]
    );
    out.push_str("}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_round_trip_between_orders() {
        let color = parse_rgba("#11223344").unwrap();
        assert_eq!(hex_rgba(color), "#11223344");
        assert_eq!(hex_argb(color), "#44112233");
    }

    #[test]
    fn tokens_come_from_the_theme_zee_renders_with() {
        let tokens = tokens().unwrap();
        let theme = theme().unwrap();
        assert_eq!(tokens["theme"], DEFAULT_DARK_THEME);
        assert_eq!(
            tokens["colors"]["background"],
            hex_rgba(theme.colors().background)
        );
        assert_eq!(tokens["fonts"]["ui"]["family"], "IBM Plex Sans");
        assert_eq!(tokens["panel"]["height"], PANEL_HEIGHT as f64);
        for value in tokens["colors"].as_object().unwrap().values() {
            assert!(parse_rgba(value.as_str().unwrap()).is_some(), "{value}");
        }
    }

    #[test]
    fn qml_has_every_color() {
        let tokens = tokens().unwrap();
        let qml = qml(&tokens);
        assert!(qml.starts_with("// Generated"));
        for name in tokens["colors"].as_object().unwrap().keys() {
            assert!(
                qml.contains(&format!("property color {name}: \"#")),
                "{name}"
            );
        }
    }
}
