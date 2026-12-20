//! The client end of Window > MCP Bridge: forward an MCP client's stdin and
//! stdout to the running app's socket, or list the running copies.
//!
//! Two programs run it: `operandi-mcp --attach` / `--list` (the developer
//! sidecar) and the app itself, `Operandi --mcp-attach` / `--mcp-list`, so a
//! test build needs no second program (and nobody has to build one).

/// `--attach [SOCKET | N]`: connect stdin/stdout to a running copy of the
/// app; returns the process exit code.
#[cfg(any(unix, windows))]
pub fn attach_command(choice: Option<&str>, program: &str) -> i32 {
    let path = match attach_path(choice, program) {
        Ok(path) => path,
        Err(e) => {
            eprintln!("{program}: {e}");
            return 1;
        }
    };
    match crate::server::attach(&path) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{program}: {e}");
            1
        }
    }
}
#[cfg(not(any(unix, windows)))]
pub fn attach_command(_: Option<&str>, program: &str) -> i32 {
    eprintln!("{program}: attaching needs macOS, Linux or Windows 10 (1803) or later");
    2
}

/// Where attaching connects: a path as given; a number as that copy's
/// address; nothing as `OPERANDI_MCP_SOCKET`, else the lowest-numbered
/// copy running (saying so when there are several), else the default.
#[cfg(any(unix, windows))]
fn attach_path(choice: Option<&str>, program: &str) -> Result<std::path::PathBuf, String> {
    use crate::server::{default_base, numbered_socket_path, running, socket_override};
    if let Some(choice) = choice {
        return Ok(match choice.parse::<u32>() {
            Ok(number) if number >= 1 => numbered_socket_path(&default_base(), number),
            Ok(_) => return Err("copy numbers start at 1".into()),
            Err(_) => std::path::PathBuf::from(choice),
        });
    }
    if let Some(path) = socket_override() {
        return Ok(path);
    }
    let copies = running(&default_base());
    if copies.len() > 1 {
        let others: Vec<String> = copies[1..].iter().map(|c| c.number.to_string()).collect();
        eprintln!(
            "{program}: {} copies of Operandi are serving; attaching to copy {} \
             (pass {} for another; list them with the list switch)",
            copies.len(),
            copies[0].number,
            others.join(" or ")
        );
    }
    Ok(copies
        .first()
        .map(|c| c.path.clone())
        .unwrap_or_else(default_base))
}

/// `--list`: one line per running copy (number, address, process id).
#[cfg(any(unix, windows))]
pub fn list_command() -> i32 {
    let copies = crate::server::running(&crate::server::default_base());
    if copies.is_empty() {
        println!("No Operandi is serving MCP (Window > MCP Bridge).");
    }
    for copy in copies {
        let pid = copy.pid.map(|p| format!("  pid {p}")).unwrap_or_default();
        println!("{}  {}{pid}", copy.number, copy.path.display());
    }
    0
}
#[cfg(not(any(unix, windows)))]
pub fn list_command() -> i32 {
    eprintln!("listing needs macOS, Linux or Windows 10 (1803) or later");
    2
}
