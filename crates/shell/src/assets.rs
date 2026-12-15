use std::{borrow::Cow, fs, path::PathBuf};

use anyhow::Result;
use gpui::{AssetSource, SharedString};

/// Serves assets (icons for now) from a directory on disk.
///
/// Phase 0 spike: point `ZEE_ASSETS_DIR` at a directory with `icons/` and `fonts/`
/// (e.g. the `assets/` of a Zed checkout at the pinned tag). Missing icons
/// render as empty space. The real icon source is a Phase 0 decision recorded
/// in plans/0000-gpui-shell.md §3.1.
pub struct DirAssets {
    root: Option<PathBuf>,
}

impl DirAssets {
    pub fn from_env() -> Self {
        let root = std::env::var_os("ZEE_ASSETS_DIR").map(PathBuf::from);
        if root.is_none() {
            log::warn!("ZEE_ASSETS_DIR is unset; icons will not render");
        }
        Self { root }
    }
}

impl DirAssets {
    /// Loads every `.ttf`/`.otf` under `fonts/` into GPUI's text system.
    pub fn load_fonts(&self, cx: &gpui::App) {
        let Some(root) = &self.root else { return };
        let mut fonts = Vec::new();
        let mut dirs = vec![root.join("fonts")];
        while let Some(dir) = dirs.pop() {
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    dirs.push(path);
                } else if matches!(
                    path.extension().and_then(|e| e.to_str()),
                    Some("ttf" | "otf")
                ) && let Ok(bytes) = fs::read(&path)
                {
                    fonts.push(Cow::Owned(bytes));
                }
            }
        }
        log::info!("loading {} bundled fonts", fonts.len());
        if let Err(err) = cx.text_system().add_fonts(fonts) {
            log::error!("failed to load bundled fonts: {err:#}");
        }
    }
}

impl AssetSource for DirAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let Some(root) = &self.root else {
            return Ok(None);
        };
        match fs::read(root.join(path)) {
            Ok(bytes) => Ok(Some(Cow::Owned(bytes))),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(err.into()),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let Some(root) = &self.root else {
            return Ok(Vec::new());
        };
        let mut entries = Vec::new();
        for entry in fs::read_dir(root.join(path))? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            entries.push(format!("{}/{}", path.trim_end_matches('/'), name).into());
        }
        Ok(entries)
    }
}
