//! Connecting an AI app with no Terminal (Window > Copy MCP Setup).
//!
//! The app is its own MCP helper: started as `Operandi --mcp-attach`, it
//! forwards stdin/stdout to the running copy's bridge and opens no window.
//! A fixed launcher in the home folder starts whichever copy turned its
//! bridge on last, so an AI app set up once keeps working with every new
//! build (operandi_mcp::client_setup; docs/MCP_BRIDGE.md).
use super::command_handlers::{Commands, on_words};
use crate::*;
use operandi_core::command_runtime::CommandState;
use operandi_mcp::{client, client_setup};

/// The command behind Window > Copy MCP Setup.
const COPY_SETUP: &str = "operandi.mcp.copySetup";

/// Registers Window > Copy MCP Setup and its menu state.
pub(crate) fn register(commands: &mut Commands) {
    on_words(commands, &[COPY_SETUP], |a, _| match a.frame_ctx.clone() {
        Some(ctx) => a.copy_mcp_setup(&ctx),
        None => a.status = "No window to run the MCP bridge in".into(),
    });
    commands
        .answer(COPY_SETUP, |_, _| {
            CommandState::unless(crate::unavailable::unless(
                crate::mcp::McpState::available(),
                "The MCP bridge needs macOS, Linux or Windows 10 (1803) or later",
            ))
        })
        .unwrap_or_else(|error| panic!("{error}"));
}

/// The name the helper's error lines start with.
const PROGRAM: &str = "Operandi";

/// Runs the helper modes, `--mcp-attach [N | SOCKET]` and `--mcp-list`;
/// `None` for an ordinary launch. Returns the exit code.
pub(crate) fn helper_mode(args: &[String]) -> Option<i32> {
    match args {
        [flag] if flag == client_setup::ATTACH_ARG => Some(client::attach_command(None, PROGRAM)),
        [flag, choice] if flag == client_setup::ATTACH_ARG => {
            Some(client::attach_command(Some(choice), PROGRAM))
        }
        [flag] if flag == client_setup::LIST_ARG => Some(client::list_command()),
        _ => None,
    }
}

/// Points the fixed launcher at this copy of the app.
pub(crate) fn refresh_launcher() -> std::result::Result<client_setup::Launcher, String> {
    let app = client_setup::app_executable()?;
    let dir = client_setup::launcher_dir()?;
    client_setup::install_launcher(&dir, &app)
}

/// The file in the data folder that remembers the person's last Window >
/// MCP Bridge choice ("on" or "off"), so a tester who switched it on once
/// gets it on at every launch, in every build (Jason 2026-12-17).
const REMEMBER_FILE: &str = "mcp-bridge.txt";

/// The last menu choice, if there was one.
pub(crate) fn remembered(data_root: &std::path::Path) -> Option<bool> {
    match std::fs::read_to_string(data_root.join(REMEMBER_FILE))
        .ok()?
        .trim()
    {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

/// Keeps the menu choice for the next launch; a failure only goes to the
/// log (the bridge itself still switched).
pub(crate) fn remember(data_root: &std::path::Path, on: bool) {
    let text = if on { "on\n" } else { "off\n" };
    if let Err(e) = std::fs::write(data_root.join(REMEMBER_FILE), text) {
        log_ring::log_line!("MCP bridge choice not saved: {e}");
    }
}

/// Called whenever the bridge turns on, so a new build takes the launcher
/// over without the person doing anything. Tests never touch the home
/// folder. A failure only goes to the log: Copy MCP Setup reports it.
pub(crate) fn refresh_launcher_quietly() {
    if cfg!(test) {
        return;
    }
    if let Err(e) = refresh_launcher() {
        log_ring::log_line!("MCP launcher not updated: {e}");
    }
}

impl Operandi {
    /// At launch: the bridge starts on when `OPERANDI_MCP`, the remembered
    /// menu choice or the build's default says so (`mcp::on_at_launch`).
    pub(crate) fn start_mcp_at_launch(&mut self, ctx: &Context) {
        if crate::mcp::on_at_launch(remembered(self.environment.paths().data_root())) {
            self.switch_mcp(ctx, true);
        }
    }

    /// Window > Copy MCP Setup: turns the bridge on if it's off, points the
    /// launcher at this copy, and copies the AI app setup to the clipboard.
    pub(crate) fn copy_mcp_setup(&mut self, ctx: &Context) {
        if !self.mcp.is_on() {
            // On failure the status bar already says why.
            self.set_mcp(ctx, true);
            if !self.mcp.is_on() {
                return;
            }
        }
        match refresh_launcher() {
            Ok(launcher) => {
                ctx.copy_text(client_setup::client_config(&launcher));
                self.status = format!(
                    "MCP setup copied. Paste it into your AI app's MCP settings, or into its \
                     chat and ask it to add this MCP server (helper: {})",
                    launcher.path.display()
                );
            }
            Err(e) => self.status = format!("Couldn't set up MCP: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bridge_choice_is_remembered_across_launches() {
        let dir = std::env::temp_dir().join(format!("operandi-mcp-choice-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            remembered(&dir),
            None,
            "nothing chosen yet: the build decides"
        );
        remember(&dir, true);
        assert_eq!(remembered(&dir), Some(true));
        remember(&dir, false);
        assert_eq!(remembered(&dir), Some(false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_app_runs_as_its_helper_only_when_asked() {
        let words = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(helper_mode(&words(&[])), None);
        assert_eq!(helper_mode(&words(&["scene.opscene"])), None);
        assert_eq!(helper_mode(&words(&["--console"])), None);
    }
}
