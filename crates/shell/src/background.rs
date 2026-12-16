//! The desktop background: one layer surface per output, on the Background
//! layer, under everything (plans/0001-lock-osd-polish.md §4).
//!
//! The image comes from, in order:
//! 1. `$ZEE_WALLPAPER`: an image file or a wallpaper package directory;
//! 2. Plasma's own wallpaper setting (`plasma-org.kde.plasma.desktop-appletsrc`),
//!    so a zee session looks like the Plasma one it replaces;
//! 3. nothing: the theme's background color.
//!
//! A wallpaper package (`contents/images/<W>x<H>.<ext>`) resolves to its
//! smallest image covering the output, else its largest. Resolving touches the
//! filesystem, so it runs in the background; the color shows until then.
//! Log line for tests: `background ready: display=N source=<path|color>`.

use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

use anyhow::Result;
use gpui::{
    App, Bounds, Context, DisplayId, ObjectFit, Render, Size, Task, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, img,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px,
};
use ui::prelude::*;

/// The background window per display. `None` while it's opening.
#[derive(Clone, Default)]
pub struct Backgrounds(Rc<RefCell<HashMap<DisplayId, Option<WindowHandle<Background>>>>>);

impl Backgrounds {
    pub fn open(&self, id: DisplayId, cx: &mut App) {
        if self.0.borrow().contains_key(&id) {
            return;
        }
        self.0.borrow_mut().insert(id, None);
        let open = Background::open(id, cx);
        let backgrounds = self.clone();
        cx.spawn(async move |cx| {
            let handle = match open.await {
                Ok(handle) => handle,
                Err(err) => {
                    log::error!("failed to open the background on display {id:?}: {err:#}");
                    backgrounds.0.borrow_mut().remove(&id);
                    return;
                }
            };
            if let Some(slot) = backgrounds.0.borrow_mut().get_mut(&id) {
                *slot = Some(handle);
            }
            // The output's size in device pixels, to pick a package image for.
            let want = handle
                .update(cx, |_, window, _| {
                    let size = window.bounds().size;
                    let scale = window.scale_factor();
                    (
                        f32::from(size.width) * scale,
                        f32::from(size.height) * scale,
                    )
                })
                .unwrap_or((3840., 2160.));
            let image = cx
                .background_spawn(
                    async move { configured_wallpaper().and_then(|w| resolve(&w, want)) },
                )
                .await;
            // Stable format: tests/ui/background.sh matches on it.
            log::info!(
                "background ready: display={} source={}",
                u64::from(id),
                image
                    .as_ref()
                    .map_or("color".into(), |path| path.display().to_string())
            );
            handle
                .update(cx, |background, _, cx| {
                    background.image = image;
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }

    pub fn close(&self, id: DisplayId, cx: &mut App) {
        if let Some(Some(handle)) = self.0.borrow_mut().remove(&id) {
            handle
                .update(cx, |_, window, _| window.remove_window())
                .ok();
        }
    }
}

pub struct Background {
    image: Option<PathBuf>,
}

impl Background {
    fn open(display_id: DisplayId, cx: &mut App) -> Task<Result<WindowHandle<Self>>> {
        let options = WindowOptions {
            titlebar: None,
            display_id: Some(display_id),
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: point(px(0.), px(0.)),
                // Anchored to every edge: the compositor sizes it to the output.
                size: Size::new(px(0.), px(0.)),
            })),
            app_id: Some("zee".to_string()),
            window_background: WindowBackgroundAppearance::Opaque,
            kind: WindowKind::LayerShell(LayerShellOptions {
                namespace: "desktop".to_string(),
                layer: Layer::Background,
                anchor: Anchor::all(),
                // Under the panel too, not beside it.
                exclusive_zone: Some(px(-1.)),
                keyboard_interactivity: KeyboardInteractivity::None,
                ..Default::default()
            }),
            ..Default::default()
        };
        cx.open_window(options, |_, cx| cx.new(|_| Background { image: None }))
    }
}

impl Render for Background {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(cx.theme().colors().background)
            // Our own surface: the compositor won't dismiss our popups for us.
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                crate::popover::dismiss_all(cx)
            })
            .on_mouse_down(gpui::MouseButton::Right, |_, _, cx| {
                crate::popover::dismiss_all(cx)
            })
            .when_some(self.image.clone(), |this, path| {
                this.child(img(path).size_full().object_fit(ObjectFit::Cover))
            })
    }
}

/// The wallpaper image for an output of `size` (pixels), if one is configured.
pub fn wallpaper_for(size: (f32, f32)) -> Option<PathBuf> {
    resolve(&configured_wallpaper()?, size)
}

/// The configured wallpaper: a file or a package directory, not yet resolved.
fn configured_wallpaper() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("ZEE_WALLPAPER").filter(|path| !path.is_empty()) {
        return Some(PathBuf::from(path));
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".config")))?;
    let contents =
        std::fs::read_to_string(config.join("plasma-org.kde.plasma.desktop-appletsrc")).ok()?;
    plasma_wallpaper(&contents)
}

/// The first `Image=` of an `org.kde.image` wallpaper in Plasma's applet config.
fn plasma_wallpaper(contents: &str) -> Option<PathBuf> {
    let mut in_image_group = false;
    for line in contents.lines().map(str::trim) {
        if line.starts_with('[') {
            in_image_group = line.starts_with("[Containments][")
                && line.ends_with("[Wallpaper][org.kde.image][General]");
        } else if in_image_group && let Some(value) = line.strip_prefix("Image=") {
            let path = value.strip_prefix("file://").unwrap_or(value);
            if !path.is_empty() {
                return Some(PathBuf::from(path));
            }
        }
    }
    None
}

/// An image file as is; a package directory to the best of its images.
fn resolve(path: &Path, want: (f32, f32)) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    let images = std::fs::read_dir(path.join("contents/images")).ok()?;
    let sized: Vec<((u32, u32), PathBuf)> = images
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter_map(|path| Some((image_size(&path)?, path)))
        .collect();
    pick(&sized, want).cloned()
}

/// `1920x1080.jpg` → (1920, 1080).
fn image_size(path: &Path) -> Option<(u32, u32)> {
    let (w, h) = path.file_stem()?.to_str()?.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// The smallest image covering `want` (both dimensions), else the largest.
fn pick(images: &[((u32, u32), PathBuf)], want: (f32, f32)) -> Option<&PathBuf> {
    let area = |(w, h): (u32, u32)| u64::from(w) * u64::from(h);
    images
        .iter()
        .filter(|((w, h), _)| *w as f32 >= want.0 && *h as f32 >= want.1)
        .min_by_key(|(size, _)| area(*size))
        .or_else(|| images.iter().max_by_key(|(size, _)| area(*size)))
        .map(|(_, path)| path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_plasmas_wallpaper() {
        let config = "[Containments][1]\nplugin=org.kde.plasma.folder\n\n\
            [Containments][1][Wallpaper][org.kde.image][General]\n\
            Image=file:///home/me/.local/share/wallpapers/Pack/\n\
            [Containments][2][General]\nImage=nope\n";
        assert_eq!(
            plasma_wallpaper(config),
            Some(PathBuf::from("/home/me/.local/share/wallpapers/Pack/"))
        );
        assert_eq!(
            plasma_wallpaper("[Containments][2][General]\nImage=x\n"),
            None
        );
    }

    #[test]
    fn picks_the_smallest_covering_image_else_the_largest() {
        let images: Vec<_> = [(1920, 1080), (2560, 1440), (3440, 1440), (5041, 2160)]
            .into_iter()
            .map(|(w, h)| ((w, h), PathBuf::from(format!("{w}x{h}.jpg"))))
            .collect();
        assert_eq!(
            pick(&images, (2560., 1440.)).unwrap(),
            &PathBuf::from("2560x1440.jpg")
        );
        assert_eq!(
            pick(&images, (3000., 1500.)).unwrap(),
            &PathBuf::from("5041x2160.jpg")
        );
        assert_eq!(
            pick(&images, (8000., 4000.)).unwrap(),
            &PathBuf::from("5041x2160.jpg")
        );
        assert_eq!(
            image_size(Path::new("/a/1440x2960.png")),
            Some((1440, 2960))
        );
        assert_eq!(image_size(Path::new("/a/screenshot.png")), None);
    }
}
