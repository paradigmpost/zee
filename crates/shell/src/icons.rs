use std::{borrow::Cow, collections::HashSet, sync::Mutex};

use anyhow::Result;
use gpui::{AssetSource, SharedString};
use lucide_static_svg::Icon as Lucide;
use ui::IconName;

/// Zed's `IconName`s, as drawn by `ui` components, mapped to Lucide icons.
///
/// Only icons zee actually renders are listed: most of Zed's icons are
/// Lucide-derived, but names differ and some are Zed's own. Both sides are
/// enums, so a rename on either side fails the build. An unlisted icon renders
/// as empty space and is logged once.
const ICONS: &[(IconName, Lucide)] = &[
    (IconName::Box, Lucide::Box),
    (IconName::Check, Lucide::Check),
    (IconName::MagnifyingGlass, Lucide::Search),
    (IconName::ChevronDown, Lucide::ChevronDown),
    (IconName::Settings, Lucide::Settings),
    (IconName::Close, Lucide::X),
    // OSDs (osd.rs, audio.rs).
    (IconName::AudioOn, Lucide::Volume2),
    (IconName::AudioOff, Lucide::VolumeX),
    (IconName::Mic, Lucide::Mic),
    (IconName::MicMute, Lucide::MicOff),
    (IconName::Screen, Lucide::Sun),
    (IconName::Keyboard, Lucide::Keyboard),
    (IconName::Info, Lucide::Info),
    (IconName::Power, Lucide::Power),
];

/// Serves icons from the embedded Lucide catalog. Fonts come from the system
/// (see SYS_DEPS.md), not from here.
#[derive(Default)]
pub struct Icons {
    missing: Mutex<HashSet<String>>,
}

impl Icons {
    fn lucide(path: &str) -> Option<Lucide> {
        ICONS
            .iter()
            .find(|(zed, _)| &*zed.path() == path)
            .map(|(_, lucide)| *lucide)
    }
}

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(icon) = Self::lucide(path) {
            return Ok(Some(Cow::Borrowed(icon.svg_bytes())));
        }
        if self
            .missing
            .lock()
            .is_ok_and(|mut missing| missing.insert(path.to_owned()))
        {
            log::warn!("no icon for {path}: add it to ICONS in icons.rs");
        }
        Ok(None)
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_zed_icon_is_mapped_once() {
        let mut seen = HashSet::new();
        for (zed, _) in ICONS {
            assert!(seen.insert(zed.path()), "{} mapped twice", zed.path());
        }
    }

    #[test]
    fn mapped_icons_load() {
        let icons = Icons::default();
        for (zed, lucide) in ICONS {
            let bytes = icons.load(&zed.path()).unwrap().unwrap();
            assert_eq!(&*bytes, lucide.svg_bytes());
        }
        assert!(icons.load("icons/not_an_icon.svg").unwrap().is_none());
    }
}
