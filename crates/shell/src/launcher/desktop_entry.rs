//! Desktop entries: finding and parsing `.desktop` files per the freedesktop
//! Desktop Entry and Base Directory specifications.
//!
//! Only what a launcher needs: the `[Desktop Entry]` group of `Type=Application`
//! entries, localized `Name`/`GenericName`/`Comment`/`Keywords`, and the
//! visibility rules (`NoDisplay`, `Hidden`, `OnlyShowIn`/`NotShowIn`, `TryExec`).

use std::{
    collections::{HashMap, HashSet},
    env,
    path::{Path, PathBuf},
};

/// A launchable application.
#[derive(Clone, Debug, PartialEq)]
pub struct DesktopEntry {
    /// The desktop file ID, e.g. `org.gnome.Nautilus.desktop` (subdirectories
    /// of `applications/` joined with `-`).
    pub id: String,
    /// The file it came from (`%k`).
    pub source: PathBuf,
    pub name: String,
    pub generic_name: Option<String>,
    pub comment: Option<String>,
    pub keywords: Vec<String>,
    pub icon: Option<String>,
    /// The file `icon` resolves to in the icon theme; filled in after the scan
    /// (`app_icons::resolve`), since lookups are slow.
    pub icon_path: Option<PathBuf>,
    /// `StartupWMClass`: the app id (X11 class) its windows report.
    pub startup_wm_class: Option<String>,
    /// The `Exec` value with string escapes resolved; quoting and field codes
    /// are handled by [`super::exec`].
    pub exec: String,
    /// Working directory (`Path=`).
    pub path: Option<PathBuf>,
    pub terminal: bool,
}

/// The `[Desktop Entry]` group of a file: keys (including any `[locale]`
/// suffix) to raw values.
#[derive(Debug, Default)]
struct Group(HashMap<String, String>);

impl Group {
    fn parse(contents: &str) -> Self {
        let mut group = HashMap::new();
        let mut in_entry = false;
        for line in contents.lines() {
            let line = line.trim_start();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                // Only the first group may be [Desktop Entry]; later groups are actions etc.
                if in_entry {
                    break;
                }
                in_entry = line.trim_end() == "[Desktop Entry]";
                continue;
            }
            if !in_entry {
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                // First occurrence wins (duplicate keys are invalid anyway).
                group
                    .entry(key.trim_end().to_string())
                    .or_insert_with(|| value.trim_start().to_string());
            }
        }
        Self(group)
    }

    fn raw(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str)
    }

    fn string(&self, key: &str) -> Option<String> {
        self.raw(key).map(unescape)
    }

    fn localized(&self, key: &str, locale: &Locale) -> Option<String> {
        locale
            .variants
            .iter()
            .find_map(|variant| self.raw(&format!("{key}[{variant}]")))
            .or_else(|| self.raw(key))
            .map(unescape)
            .filter(|value| !value.is_empty())
    }

    fn localized_list(&self, key: &str, locale: &Locale) -> Vec<String> {
        locale
            .variants
            .iter()
            .find_map(|variant| self.raw(&format!("{key}[{variant}]")))
            .or_else(|| self.raw(key))
            .map(split_list)
            .unwrap_or_default()
    }

    fn list(&self, key: &str) -> Vec<String> {
        self.raw(key).map(split_list).unwrap_or_default()
    }

    fn bool(&self, key: &str) -> bool {
        self.raw(key).is_some_and(|value| value.trim() == "true")
    }
}

/// Resolves the string escapes `\s \n \t \r \\`. Others (such as `\"` in
/// `Exec`) are kept for the next layer to interpret.
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Splits a `;`-separated list (`\;` is a literal semicolon) and unescapes
/// each item. Empty items are dropped.
fn split_list(value: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut current = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some(';') => current.push(';'),
                Some(other) => {
                    current.push('\\');
                    current.push(other);
                }
                None => current.push('\\'),
            },
            ';' => items.push(std::mem::take(&mut current)),
            _ => current.push(c),
        }
    }
    items.push(current);
    items
        .iter()
        .map(|item| unescape(item.trim()))
        .filter(|item| !item.is_empty())
        .collect()
}

/// The locale's `[xx_YY@mod]` key suffixes, most specific first.
#[derive(Clone, Debug, Default)]
pub struct Locale {
    variants: Vec<String>,
}

impl Locale {
    /// From `LC_ALL`, `LC_MESSAGES` or `LANG`, the first one set.
    pub fn from_env() -> Self {
        let value = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .find_map(|name| env::var(name).ok().filter(|value| !value.is_empty()))
            .unwrap_or_default();
        Self::parse(&value)
    }

    /// `lang_COUNTRY.ENCODING@MODIFIER`; the encoding is ignored.
    pub fn parse(value: &str) -> Self {
        if value.is_empty() || value == "C" || value == "POSIX" {
            return Self::default();
        }
        let (rest, modifier) = match value.split_once('@') {
            Some((rest, modifier)) => (rest, Some(modifier)),
            None => (value, None),
        };
        let rest = rest.split('.').next().unwrap_or(rest);
        let (lang, country) = match rest.split_once('_') {
            Some((lang, country)) => (lang, Some(country)),
            None => (rest, None),
        };
        let mut variants = Vec::new();
        if let (Some(country), Some(modifier)) = (country, modifier) {
            variants.push(format!("{lang}_{country}@{modifier}"));
        }
        if let Some(country) = country {
            variants.push(format!("{lang}_{country}"));
        }
        if let Some(modifier) = modifier {
            variants.push(format!("{lang}@{modifier}"));
        }
        variants.push(lang.to_string());
        Self { variants }
    }
}

/// What an entry's visibility depends on besides its own contents.
pub struct Environment {
    pub locale: Locale,
    /// `XDG_CURRENT_DESKTOP`, split on `:`.
    pub desktops: Vec<String>,
    /// Whether a `TryExec` program exists.
    pub program_exists: Box<dyn Fn(&str) -> bool + Send + Sync>,
}

impl Environment {
    pub fn from_env() -> Self {
        Self {
            locale: Locale::from_env(),
            desktops: env::var("XDG_CURRENT_DESKTOP")
                .unwrap_or_default()
                .split(':')
                .filter(|desktop| !desktop.is_empty())
                .map(str::to_string)
                .collect(),
            program_exists: Box::new(|program| find_program(program).is_some()),
        }
    }
}

/// Parses a desktop file. `None` if it isn't a visible application in `environment`.
pub fn parse(
    id: &str,
    source: &Path,
    contents: &str,
    environment: &Environment,
) -> Option<DesktopEntry> {
    let group = Group::parse(contents);
    if group.raw("Type") != Some("Application") || group.bool("NoDisplay") || group.bool("Hidden") {
        return None;
    }
    let shown_in = |key| {
        group
            .list(key)
            .iter()
            .any(|listed| environment.desktops.iter().any(|desktop| desktop == listed))
    };
    if group.raw("OnlyShowIn").is_some() && !shown_in("OnlyShowIn") {
        return None;
    }
    if shown_in("NotShowIn") {
        return None;
    }
    if let Some(try_exec) = group.string("TryExec").filter(|t| !t.is_empty())
        && !(environment.program_exists)(&try_exec)
    {
        return None;
    }
    let exec = group
        .string("Exec")
        .filter(|exec| !exec.trim().is_empty())?;
    let name = group.localized("Name", &environment.locale)?;
    Some(DesktopEntry {
        id: id.to_string(),
        source: source.to_path_buf(),
        name,
        generic_name: group.localized("GenericName", &environment.locale),
        comment: group.localized("Comment", &environment.locale),
        keywords: group.localized_list("Keywords", &environment.locale),
        icon: group.string("Icon").filter(|icon| !icon.is_empty()),
        icon_path: None,
        startup_wm_class: group
            .string("StartupWMClass")
            .filter(|class| !class.is_empty()),
        exec,
        path: group
            .string("Path")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from),
        terminal: group.bool("Terminal"),
    })
}

/// `$XDG_DATA_HOME` then `$XDG_DATA_DIRS`, most important first.
pub fn data_dirs() -> Vec<PathBuf> {
    let home = env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let data_home = env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"));
    let data_dirs = env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
    let mut dirs = vec![data_home];
    for dir in data_dirs.split(':').filter(|dir| !dir.is_empty()) {
        let dir = PathBuf::from(dir);
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// Every visible application in `<data dir>/applications/` (recursively),
/// sorted by name. A desktop file ID found in an earlier directory shadows
/// the same ID later on, even when the earlier one is hidden.
pub fn scan(data_dirs: &[PathBuf], environment: &Environment) -> Vec<DesktopEntry> {
    let mut seen = HashSet::new();
    let mut entries = Vec::new();
    for dir in data_dirs {
        let mut files = Vec::new();
        collect(&dir.join("applications"), "", 0, &mut files);
        // Directory order isn't defined; make shadowing within a dir deterministic.
        files.sort();
        for (id, path) in files {
            if !seen.insert(id.clone()) {
                continue;
            }
            let Ok(contents) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Some(entry) = parse(&id, &path, &contents, environment) {
                entries.push(entry);
            }
        }
    }
    entries.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    entries
}

/// Finds `*.desktop` files under `dir`, with their desktop file IDs.
fn collect(dir: &Path, prefix: &str, depth: usize, files: &mut Vec<(String, PathBuf)>) {
    // Symlinked directories could loop.
    if depth > 8 {
        return;
    }
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    for dirent in read_dir.flatten() {
        let path = dirent.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if path.is_dir() {
            collect(&path, &format!("{prefix}{name}-"), depth + 1, files);
        } else if name.ends_with(".desktop") {
            files.push((format!("{prefix}{name}"), path));
        }
    }
}

/// An executable named `program`: an absolute path as is, otherwise looked up
/// in `$PATH`.
pub fn find_program(program: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt as _;
    let executable = |path: &Path| {
        path.metadata()
            .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
    };
    if program.contains('/') {
        let path = PathBuf::from(program);
        return executable(&path).then_some(path);
    }
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join(program))
        .find(|path| executable(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment(desktops: &[&str], locale: &str) -> Environment {
        Environment {
            locale: Locale::parse(locale),
            desktops: desktops.iter().map(|d| d.to_string()).collect(),
            program_exists: Box::new(|program| program == "present"),
        }
    }

    fn parse_str(contents: &str, environment: &Environment) -> Option<DesktopEntry> {
        parse(
            "test.desktop",
            Path::new("/x/test.desktop"),
            contents,
            environment,
        )
    }

    const BASIC: &str = "\
# comment
[Desktop Entry]
Type=Application
Name=Files
Name[de]=Dateien
Name[de_AT]=Dateien (AT)
GenericName=File Manager
Comment=Access and organize files
Keywords=folder;manager;explore;disk\\;filesystem;
Icon=org.gnome.Nautilus
Exec=nautilus --new-window %U
Path=/tmp
Terminal=false

[Desktop Action new-window]
Name=New Window
Exec=nautilus --new-window
";

    #[test]
    fn parses_application() {
        let entry = parse_str(BASIC, &environment(&[], "C")).unwrap();
        assert_eq!(entry.name, "Files");
        assert_eq!(entry.generic_name.as_deref(), Some("File Manager"));
        assert_eq!(entry.comment.as_deref(), Some("Access and organize files"));
        assert_eq!(
            entry.keywords,
            ["folder", "manager", "explore", "disk;filesystem"]
        );
        assert_eq!(entry.icon.as_deref(), Some("org.gnome.Nautilus"));
        assert_eq!(entry.exec, "nautilus --new-window %U");
        assert_eq!(entry.path, Some(PathBuf::from("/tmp")));
        assert!(!entry.terminal);
    }

    #[test]
    fn localized_keys() {
        let name = |locale| parse_str(BASIC, &environment(&[], locale)).unwrap().name;
        assert_eq!(name("de_DE.UTF-8"), "Dateien");
        assert_eq!(name("de_AT.UTF-8@euro"), "Dateien (AT)");
        assert_eq!(name("fr_FR.UTF-8"), "Files");
    }

    #[test]
    fn locale_variants() {
        assert_eq!(
            Locale::parse("sr_RS.UTF-8@latin").variants,
            ["sr_RS@latin", "sr_RS", "sr@latin", "sr"]
        );
        assert!(Locale::parse("C").variants.is_empty());
    }

    #[test]
    fn string_escapes() {
        assert_eq!(unescape(r"a\sb\tc\\d\ne"), "a b\tc\\d\ne");
        // Unknown escapes are left for the Exec parser.
        assert_eq!(unescape(r#"say \"hi\""#), r#"say \"hi\""#);
        assert_eq!(unescape(r"\\\\"), r"\\");
    }

    #[test]
    fn visibility() {
        let env = environment(&["KDE"], "C");
        let with = |extra: &str| {
            parse_str(
                &format!("[Desktop Entry]\nType=Application\nName=X\nExec=x\n{extra}"),
                &env,
            )
        };
        assert!(with("").is_some());
        assert!(with("NoDisplay=true").is_none());
        assert!(with("NoDisplay=false").is_some());
        assert!(with("Hidden=true").is_none());
        assert!(with("OnlyShowIn=GNOME;XFCE;").is_none());
        assert!(with("OnlyShowIn=GNOME;KDE;").is_some());
        assert!(with("NotShowIn=KDE;").is_none());
        assert!(with("NotShowIn=GNOME;").is_some());
        assert!(with("TryExec=missing").is_none());
        assert!(with("TryExec=present").is_some());
        assert!(parse_str("[Desktop Entry]\nType=Link\nName=X\nURL=https://x\n", &env).is_none());
        assert!(parse_str("[Desktop Entry]\nType=Application\nName=X\n", &env).is_none());
        // Keys outside [Desktop Entry] don't count.
        assert!(parse_str("[Other]\nType=Application\nName=X\nExec=x\n", &env).is_none());
    }

    #[test]
    fn scan_ids_and_shadowing() {
        let root = std::env::temp_dir().join(format!("zee-launcher-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let write = |path: &str, name: &str, extra: &str| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(
                path,
                format!("[Desktop Entry]\nType=Application\nName={name}\nExec=x\n{extra}"),
            )
            .unwrap();
        };
        write("home/applications/a.desktop", "A home", "");
        write("home/applications/hidden.desktop", "Hidden", "Hidden=true");
        write("sys/applications/a.desktop", "A system", "");
        write("sys/applications/hidden.desktop", "Not hidden", "");
        write("sys/applications/kde/b.desktop", "B nested", "");
        write("sys/applications/not-desktop.txt", "Ignored", "");

        let entries = scan(
            &[root.join("home"), root.join("missing"), root.join("sys")],
            &environment(&[], "C"),
        );
        let found: Vec<_> = entries
            .iter()
            .map(|e| (e.id.as_str(), e.name.as_str()))
            .collect();
        assert_eq!(
            found,
            [("a.desktop", "A home"), ("kde-b.desktop", "B nested")]
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
