//! Connecting an AI app to Operandi with no Terminal and no second program
//! (Window > Copy MCP Setup; docs/guide/src/menus/mcp-setup.md).
//!
//! The app is its own MCP helper: `Operandi --mcp-attach` does what
//! `operandi-mcp --attach` does. An AI app's settings need a path that stays
//! the same from build to build, but a test build's folder is named after
//! its commit, so the app keeps one small launcher at a fixed place,
//! `~/.operandi/bin/operandi-mcp` (Windows `operandi-mcp.cmd`), that starts
//! whichever Operandi rewrote it last. Every copy rewrites it when its bridge
//! turns on, so setting up once lasts across new builds.
use std::path::{Path, PathBuf};

/// The app's switch that forwards stdin/stdout to a running copy's bridge
/// (an optional copy number or socket path follows).
pub const ATTACH_ARG: &str = "--mcp-attach";
/// The app's switch that lists the running copies' bridges.
pub const LIST_ARG: &str = "--mcp-list";
/// The server name the copied setup gives Operandi in the AI app.
pub const SERVER_NAME: &str = "operandi";
/// Names the launcher folder instead of `~/.operandi/bin` (tests, and
/// anyone who wants it elsewhere).
pub const LAUNCHER_DIR_ENV: &str = "OPERANDI_MCP_LAUNCHER_DIR";

/// The launcher on disk and how an AI app starts it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launcher {
    pub path: PathBuf,
    /// The program the AI app runs.
    pub command: String,
    pub args: Vec<String>,
}

/// The launcher's folder: `OPERANDI_MCP_LAUNCHER_DIR`, else
/// `<home>/.operandi/bin` (no spaces, so it pastes into any command line).
pub fn launcher_dir() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os(LAUNCHER_DIR_ENV).filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    std::env::home_dir()
        .map(|home| home.join(".operandi").join("bin"))
        .ok_or_else(|| "can't find your home folder".to_owned())
}

/// The launcher's file name.
pub fn launcher_name(windows: bool) -> &'static str {
    if windows {
        "operandi-mcp.cmd"
    } else {
        "operandi-mcp"
    }
}

/// The launcher's text: a shell script (macOS, Linux) or a batch file
/// (Windows) that runs `app --mcp-attach`, passing its arguments on.
pub fn launcher_text(app: &Path, windows: bool) -> String {
    let app = app.to_string_lossy();
    if windows {
        // Batch files read % as a variable; a path can't hold a quote.
        let app = app.replace('%', "%%");
        format!(
            "@echo off\r\n\
             rem Written by Operandi (Window > MCP Bridge): starts the MCP helper of the\r\n\
             rem Operandi that turned its bridge on last. Each copy rewrites this file.\r\n\
             \"{app}\" {ATTACH_ARG} %*\r\n"
        )
    } else {
        // Single quotes keep every character; a quote inside closes,
        // escapes and reopens them.
        let app = app.replace('\'', r"'\''");
        format!(
            "#!/bin/sh\n\
             # Written by Operandi (Window > MCP Bridge): starts the MCP helper of the\n\
             # Operandi that turned its bridge on last. Each copy rewrites this file.\n\
             exec '{app}' {ATTACH_ARG} \"$@\"\n"
        )
    }
}

/// How an AI app starts the launcher at `path`. Windows runs a batch file
/// only through `cmd /c` (an AI app starts programs without a shell).
pub fn launcher_for(path: PathBuf, windows: bool) -> Launcher {
    let shown = path.to_string_lossy().into_owned();
    if windows {
        Launcher {
            path,
            command: "cmd".into(),
            args: vec!["/c".into(), shown],
        }
    } else {
        Launcher {
            path,
            command: shown,
            args: Vec::new(),
        }
    }
}

/// Writes (or refreshes) the launcher in `dir` so it starts `app`, and says
/// how to start it. Leaves the file alone when it already says the same.
pub fn install_launcher(dir: &Path, app: &Path) -> Result<Launcher, String> {
    let windows = cfg!(windows);
    let path = dir.join(launcher_name(windows));
    let text = launcher_text(app, windows);
    if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("can't make the folder {} ({e})", dir.display()))?;
        std::fs::write(&path, &text)
            .map_err(|e| format!("can't write {} ({e})", path.display()))?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("can't make {} runnable ({e})", path.display()))?;
    }
    Ok(launcher_for(path, windows))
}

/// The setup to paste into an AI app: the `mcpServers` JSON that Claude
/// Desktop, Cursor and most others read (and that an AI agent can apply
/// for you when you paste it into the chat).
pub fn client_config(launcher: &Launcher) -> String {
    let config = serde_json::json!({
        "mcpServers": {
            SERVER_NAME: {
                "command": launcher.command,
                "args": launcher.args,
            }
        }
    });
    serde_json::to_string_pretty(&config).unwrap_or_default()
}

/// The program the launcher should start: this running app. On Linux an
/// AppImage runs from a mount that changes every launch, so the AppImage
/// file itself (`APPIMAGE`) is used.
pub fn app_executable() -> Result<PathBuf, String> {
    let appimage = std::env::var_os("APPIMAGE").filter(|v| !v.is_empty());
    let path = match appimage {
        Some(path) if cfg!(target_os = "linux") => PathBuf::from(path),
        _ => std::env::current_exe().map_err(|e| format!("can't tell where Operandi is ({e})"))?,
    };
    check_app_path(&path)?;
    Ok(path)
}

/// Refuses a path the launcher can't rely on. macOS runs a downloaded app
/// that was never moved from a temporary read-only copy ("App
/// Translocation") whose path is gone after it quits.
pub fn check_app_path(path: &Path) -> Result<(), String> {
    if path.to_string_lossy().contains("/AppTranslocation/") {
        return Err(
            "macOS is running this Operandi from a temporary copy. Move the \
                    Operandi app into your Applications folder, open it from there, and \
                    try again"
                .into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unix_launcher_execs_the_app_with_its_arguments() {
        let text = launcher_text(Path::new("/Applications/Operandi Test 1.app/x"), false);
        assert!(text.starts_with("#!/bin/sh\n"), "{text}");
        assert!(
            text.ends_with("exec '/Applications/Operandi Test 1.app/x' --mcp-attach \"$@\"\n"),
            "{text}"
        );
        // A quote in the path stays inside the quoting.
        let text = launcher_text(Path::new("/tmp/it's/app"), false);
        assert!(
            text.contains(r"exec '/tmp/it'\''s/app' --mcp-attach"),
            "{text}"
        );
    }

    #[test]
    fn the_windows_launcher_is_a_batch_file_run_through_cmd() {
        let text = launcher_text(Path::new(r"C:\Op 100%\Operandi.exe"), true);
        assert!(
            text.ends_with("\"C:\\Op 100%%\\Operandi.exe\" --mcp-attach %*\r\n"),
            "{text}"
        );
        let launcher = launcher_for(PathBuf::from(r"C:\u\.operandi\bin\operandi-mcp.cmd"), true);
        assert_eq!(launcher.command, "cmd");
        assert_eq!(
            launcher.args,
            ["/c", r"C:\u\.operandi\bin\operandi-mcp.cmd"]
        );
    }

    #[test]
    fn the_copied_setup_names_operandi_and_the_launcher() {
        let launcher = launcher_for(PathBuf::from("/home/u/.operandi/bin/operandi-mcp"), false);
        let config: serde_json::Value = serde_json::from_str(&client_config(&launcher)).unwrap();
        assert_eq!(
            config,
            serde_json::json!({"mcpServers": {"operandi": {
                "command": "/home/u/.operandi/bin/operandi-mcp", "args": []
            }}})
        );
    }

    #[test]
    fn installing_twice_keeps_one_launcher_pointing_at_the_newest_app() {
        let dir = std::env::temp_dir().join(format!("operandi-launcher-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = install_launcher(&dir, Path::new("/builds/one/app")).unwrap();
        let second = install_launcher(&dir, Path::new("/builds/two/app")).unwrap();
        // Same place every time, so the AI app's setup never changes.
        assert_eq!(first, second);
        let text = std::fs::read_to_string(&second.path).unwrap();
        assert!(text.contains("/builds/two/app"), "{text}");
        assert!(!text.contains("/builds/one/app"), "{text}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&second.path)
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o111, 0o111, "runnable");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_translocated_mac_app_is_refused_with_a_way_out() {
        let moved = Path::new("/private/var/folders/x/T/AppTranslocation/ABC/d/Operandi.app/c");
        let error = check_app_path(moved).unwrap_err();
        assert!(error.contains("Applications"), "{error}");
        assert!(check_app_path(Path::new("/Applications/Operandi.app/c")).is_ok());
    }
}
