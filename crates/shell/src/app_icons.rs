//! Application icons from the freedesktop icon theme, for the launcher, the
//! window list and Alt-Tab (plans/0100-system-tray.md §"Icons").
//!
//! Lookups touch the filesystem, so desktop-entry icons are resolved on a
//! background thread when the launcher scans entries ([`resolve`]); windows
//! find theirs by app id through the same scan ([`AppIcons::for_app_id`]).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use gpui::{App, Global, ImageSource, IntoElement, Pixels, Styled as _, img};
use ui::{Color, Icon, IconName, IconSize, prelude::*};

use crate::launcher::desktop_entry::DesktopEntry;

/// Pixel size asked of the theme: rows draw icons at 16–20px, at up to 2x.
const LOOKUP_SIZE: u16 = 32;

/// The icon theme in use: KDE's setting, then GTK's, then hicolor.
fn theme() -> &'static str {
    static THEME: OnceLock<String> = OnceLock::new();
    THEME.get_or_init(|| {
        let theme = kde_icon_theme()
            .or_else(|| {
                let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
                desktops
                    .split(':')
                    .any(|desktop| desktop.eq_ignore_ascii_case("KDE"))
                    .then(|| "breeze".to_string())
            })
            .or_else(freedesktop_icons::default_theme_gtk)
            .unwrap_or_else(|| "hicolor".to_string());
        log::info!("icon theme: {theme}");
        theme
    })
}

/// `[Icons] Theme=` from `$XDG_CONFIG_HOME/kdeglobals`.
fn kde_icon_theme() -> Option<String> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".config")))?;
    let contents = std::fs::read_to_string(config.join("kdeglobals")).ok()?;
    let mut in_icons = false;
    for line in contents.lines().map(str::trim) {
        if line.starts_with('[') {
            in_icons = line == "[Icons]";
        } else if in_icons && let Some(theme) = line.strip_prefix("Theme=") {
            return Some(theme.trim().to_string()).filter(|theme| !theme.is_empty());
        }
    }
    None
}

/// Finds the file for an `Icon=` value: an absolute path, a themed icon name,
/// or a file in `/usr/share/pixmaps`. Blocking; call it off the main thread.
pub fn lookup(icon: &str) -> Option<PathBuf> {
    let path = Path::new(icon);
    if path.is_absolute() {
        return path.is_file().then(|| path.to_path_buf());
    }
    freedesktop_icons::lookup(icon)
        .with_theme(theme())
        .with_size(LOOKUP_SIZE)
        .with_cache()
        .find()
        .or_else(|| {
            ["svg", "png", "xpm"]
                .iter()
                .map(|ext| Path::new("/usr/share/pixmaps").join(format!("{icon}.{ext}")))
                .find(|path| path.is_file())
        })
        // GPUI decodes SVG and raster formats, but not XPM.
        .filter(|path| path.extension().is_none_or(|ext| ext != "xpm"))
}

/// Resolves the icons of freshly scanned entries. Blocking.
pub fn resolve(entries: &mut [DesktopEntry]) {
    for entry in entries {
        entry.icon_path = entry.icon.as_deref().and_then(lookup);
    }
}

/// Icons for windows, by app id.
#[derive(Default)]
pub struct AppIcons {
    by_app_id: HashMap<String, PathBuf>,
    /// Misses that were looked up directly as icon names.
    looked_up: HashMap<String, Option<PathBuf>>,
}

impl Global for AppIcons {}

impl AppIcons {
    /// Indexes scanned entries (with resolved icons) by the app ids a window
    /// from them reports: the desktop file ID without `.desktop` (Wayland
    /// apps) and `StartupWMClass` (X11 apps), case-insensitively.
    pub fn update(entries: &[DesktopEntry], cx: &mut App) {
        let mut by_app_id = HashMap::new();
        for entry in entries {
            let Some(path) = &entry.icon_path else {
                continue;
            };
            let stem = entry.id.strip_suffix(".desktop").unwrap_or(&entry.id);
            for key in [Some(stem), entry.startup_wm_class.as_deref()]
                .into_iter()
                .flatten()
            {
                by_app_id
                    .entry(key.to_lowercase())
                    .or_insert_with(|| path.clone());
            }
        }
        let icons = cx.default_global::<AppIcons>();
        icons.by_app_id = by_app_id;
        icons.looked_up.clear();
    }

    /// The icon for a window's app id. A miss is looked up once as an icon
    /// name (many apps name their icon after their app id) and remembered.
    pub fn for_app_id(app_id: &str, cx: &mut App) -> Option<PathBuf> {
        if app_id.is_empty() {
            return None;
        }
        let key = app_id.to_lowercase();
        let icons = cx.default_global::<AppIcons>();
        if let Some(path) = icons.by_app_id.get(&key) {
            return Some(path.clone());
        }
        icons
            .looked_up
            .entry(key)
            .or_insert_with(|| lookup(app_id))
            .clone()
    }
}

/// An app icon at `size`, or a muted placeholder of the same size.
pub fn app_icon(path: Option<PathBuf>, size: Pixels) -> AnyElement {
    match path {
        Some(path) => img(ImageSource::from(path))
            .size(size)
            .flex_none()
            .into_any_element(),
        None => div()
            .size(size)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .child(
                Icon::new(IconName::Box)
                    .color(Color::Muted)
                    .size(IconSize::Small),
            )
            .into_any_element(),
    }
}
