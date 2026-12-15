//! Turning a desktop entry's `Exec` into a command line, and running it.
//!
//! Desktop Entry spec, "The Exec key": arguments are separated by spaces;
//! an argument may be quoted in double quotes, inside which `"`, `` ` ``,
//! `$` and `\` are escaped with a backslash. Field codes (`%f`, `%U`, …) are
//! expanded with no files or URLs, since the launcher opens none.

use std::{
    path::Path,
    process::{Command, Stdio},
};

use anyhow::{Context as _, Result, bail};

use super::desktop_entry::{DesktopEntry, find_program};

/// Splits `exec` (string escapes already resolved) into arguments, honoring
/// double quotes.
pub fn split(exec: &str) -> Result<Vec<Arg>> {
    let mut args = Vec::new();
    let mut current: Option<Arg> = None;
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' | '\n' => {
                if let Some(arg) = current.take() {
                    args.push(arg);
                }
            }
            '"' => {
                let arg = current.get_or_insert_with(Arg::default);
                arg.quoted = true;
                loop {
                    match chars.next() {
                        None => bail!("unterminated quote in Exec={exec:?}"),
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(escaped @ ('"' | '`' | '$' | '\\')) => arg.text.push(escaped),
                            Some(other) => {
                                arg.text.push('\\');
                                arg.text.push(other);
                            }
                            None => bail!("unterminated quote in Exec={exec:?}"),
                        },
                        Some(other) => arg.text.push(other),
                    }
                }
            }
            _ => current.get_or_insert_with(Arg::default).text.push(c),
        }
    }
    args.extend(current);
    Ok(args)
}

/// One argument of `Exec`; quoted ones aren't scanned for field codes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arg {
    pub text: String,
    pub quoted: bool,
}

/// The argv for launching `entry` with no files: field codes expanded or
/// removed, `%%` turned into `%`.
pub fn command_line(entry: &DesktopEntry) -> Result<Vec<String>> {
    let mut argv = Vec::new();
    for arg in split(&entry.exec)? {
        if arg.quoted {
            // Field codes aren't allowed inside quotes; only `%%` is meaningful.
            argv.push(arg.text.replace("%%", "%"));
            continue;
        }
        match arg.text.as_str() {
            // Files/URLs (none here) and deprecated codes: the argument goes away.
            "%f" | "%F" | "%u" | "%U" | "%d" | "%D" | "%n" | "%N" | "%v" | "%m" => {}
            "%i" => {
                if let Some(icon) = &entry.icon {
                    argv.push("--icon".to_string());
                    argv.push(icon.clone());
                }
            }
            _ => argv.push(expand_inline(&arg.text, entry)),
        }
    }
    if argv.is_empty() {
        bail!("empty Exec");
    }
    Ok(argv)
}

/// Field codes in the middle of an argument.
fn expand_inline(text: &str, entry: &DesktopEntry) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('%') => out.push('%'),
            Some('c') => out.push_str(&entry.name),
            Some('k') => out.push_str(&entry.source.to_string_lossy()),
            // %f %u %i and the deprecated ones: nothing to put here.
            Some(_) => {}
            None => out.push('%'),
        }
    }
    out
}

/// Starts `argv` detached from zee: its own process group, no inherited
/// stdio, reaped by a thread so it never lingers as a zombie. It keeps
/// running when zee exits.
pub fn spawn(argv: &[String], working_dir: Option<&Path>) -> Result<u32> {
    use std::os::unix::process::CommandExt as _;
    let (program, args) = argv.split_first().context("empty command line")?;
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        // zee's own launch context means nothing to the app.
        .env_remove("DESKTOP_STARTUP_ID")
        .env_remove("XDG_ACTIVATION_TOKEN");
    if let Some(dir) = working_dir.filter(|dir| dir.is_dir()) {
        command.current_dir(dir);
    }
    let mut child = command
        .spawn()
        .with_context(|| format!("spawning {program:?}"))?;
    let pid = child.id();
    std::thread::Builder::new()
        .name(format!("reap-{pid}"))
        .spawn(move || {
            child.wait().ok();
        })
        .ok();
    Ok(pid)
}

/// The full argv for `entry`, wrapped for a terminal if it asks for one.
pub fn launch_command(entry: &DesktopEntry) -> Result<Vec<String>> {
    let mut argv = command_line(entry)?;
    if entry.terminal {
        // xdg-terminal-exec runs a command in the user's preferred terminal.
        let Some(terminal) = find_program("xdg-terminal-exec") else {
            bail!("Terminal=true needs xdg-terminal-exec, which isn't installed");
        };
        argv.insert(0, terminal.to_string_lossy().into_owned());
    }
    Ok(argv)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn entry(exec: &str) -> DesktopEntry {
        DesktopEntry {
            id: "app.desktop".into(),
            source: PathBuf::from("/usr/share/applications/app.desktop"),
            name: "My App".into(),
            generic_name: None,
            comment: None,
            keywords: Vec::new(),
            icon: Some("app-icon".into()),
            icon_path: None,
            startup_wm_class: None,
            exec: exec.into(),
            path: None,
            terminal: false,
        }
    }

    fn argv(exec: &str) -> Vec<String> {
        command_line(&entry(exec)).unwrap()
    }

    #[test]
    fn strips_file_codes() {
        assert_eq!(argv("firefox %u"), ["firefox"]);
        assert_eq!(argv("gimp-2.10 %U"), ["gimp-2.10"]);
        assert_eq!(argv("app %f --flag %F"), ["app", "--flag"]);
        assert_eq!(argv("app %d %D %n %N %v %m"), ["app"]);
    }

    #[test]
    fn expands_codes() {
        assert_eq!(argv("app %i"), ["app", "--icon", "app-icon"]);
        assert_eq!(argv("app --name=%c"), ["app", "--name=My App"]);
        assert_eq!(
            argv("app %k"),
            ["app", "/usr/share/applications/app.desktop"]
        );
        assert_eq!(argv("printf 100%%"), ["printf", "100%"]);
        let mut no_icon = entry("app %i");
        no_icon.icon = None;
        assert_eq!(command_line(&no_icon).unwrap(), ["app"]);
    }

    #[test]
    fn quoting() {
        assert_eq!(
            argv(r#""/opt/My App/bin/app" --title "a b" x"#),
            ["/opt/My App/bin/app", "--title", "a b", "x"]
        );
        // Escapes inside quotes: \" \` \$ \\ .
        assert_eq!(
            argv(r#"sh -c "echo \"\$HOME\" \`x\` \\""#),
            ["sh", "-c", r#"echo "$HOME" `x` \"#]
        );
        // A quoted field code is literal text, except %%.
        assert_eq!(argv(r#"app "%u" "50%%""#), ["app", "%u", "50%"]);
        // Quotes can join with unquoted text.
        assert_eq!(argv(r#"app --x="a b""#), ["app", "--x=a b"]);
        assert_eq!(argv("  app   a  "), ["app", "a"]);
        assert!(command_line(&entry(r#"app "open"#)).is_err());
        assert!(command_line(&entry("%U")).is_err());
    }

    #[test]
    fn desktop_file_double_escaping() {
        // In the file: Exec=sh -c "echo \\\\" — the string layer makes it
        // `echo \\` in quotes, the quote layer a single backslash.
        let group = "[Desktop Entry]\nType=Application\nName=X\nExec=sh -c \"echo \\\\\\\\\"\n";
        let environment = super::super::desktop_entry::Environment {
            locale: Default::default(),
            desktops: Vec::new(),
            program_exists: Box::new(|_| true),
        };
        let parsed = super::super::desktop_entry::parse(
            "x.desktop",
            Path::new("/x.desktop"),
            group,
            &environment,
        )
        .unwrap();
        assert_eq!(command_line(&parsed).unwrap(), ["sh", "-c", r"echo \"]);
    }
}
