//! `operandi-mcp`: a headless Operandi session served over MCP stdio.
//!
//! `operandi-mcp`                 serve MCP on stdin/stdout (headless scene)
//! `operandi-mcp --attach [SOCK]` forward MCP on stdin/stdout to the running
//!                                app (Window > MCP Bridge), so the agent
//!                                drives the scene on screen. SOCK is a
//!                                socket path, or a number for the Nth copy
//!                                of the app (`--attach 2`); without it, the
//!                                lowest-numbered running copy
//! `operandi-mcp --list`          list the running copies' addresses
//! `operandi-mcp --kits [FOLDER]` the headless session with the kits that are
//!                                on in the installed Operandi, or in the
//!                                data folder FOLDER; `--recipe` may follow
//! `operandi-mcp --recipe FILE`   run a JSON recipe (array of
//!                                `{"tool": name, "arguments": {...}}`) and
//!                                print one result line per step
use operandi_mcp::kits::{self, HeadlessKits};
use operandi_mcp::{Bridge, client, protocol};
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};

/// The name errors start with.
const PROGRAM: &str = "operandi-mcp";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The kits' program is this one, started again.
    operandi_kit_host::run_child_if_requested(&args);
    // A damaged Alembic file ends the helper this starts, not the session.
    operandi_core::interchange::serve_alembic_if_asked();
    let code = match args.as_slice() {
        [] => serve(None),
        [flag, path] if flag == "--recipe" => recipe(path, None),
        [kits] if kits == "--kits" => serve(Some(kits::default_folder())),
        [kits, folder] if kits == "--kits" => serve(Some(folder.into())),
        [kits, flag, path] if kits == "--kits" && flag == "--recipe" => {
            recipe(path, Some(kits::default_folder()))
        }
        [kits, folder, flag, path] if kits == "--kits" && flag == "--recipe" => {
            recipe(path, Some(folder.into()))
        }
        [flag] if flag == "--attach" => client::attach_command(None, PROGRAM),
        [flag, path] if flag == "--attach" => client::attach_command(Some(path), PROGRAM),
        [flag] if flag == "--list" => client::list_command(),
        _ => {
            eprintln!(
                "usage: operandi-mcp [--kits [FOLDER]] [--recipe FILE] | --attach [SOCKET | N] | --list"
            );
            2
        }
    };
    std::process::exit(code);
}

/// Turns on the kits of the data folder `kits`; their words go to stderr.
fn start_kits(bridge: &mut Bridge, kits: Option<PathBuf>) -> Option<HeadlessKits> {
    let folder = kits?;
    operandi_core::kit_manifest::set_operandi_version(operandi_version());
    Some(HeadlessKits::start(bridge, &folder, |line| {
        eprintln!("{line}")
    }))
}

/// The version of the app this was built with: kits ask for that one.
fn operandi_version() -> &'static str {
    let app = include_str!("../../operandi-app/Cargo.toml");
    let line = app.lines().find_map(|l| l.strip_prefix("version = "));
    line.expect("the app has a version").trim_matches('"')
}

fn serve(kits: Option<PathBuf>) -> i32 {
    let mut bridge = Bridge::new();
    let mut kits = start_kits(&mut bridge, kits);
    // Kits' timers go on while no request comes.
    let (send, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    let mut out = std::io::stdout().lock();
    let code = loop {
        let wait = kits.as_mut().and_then(|kits| kits.turn(&mut bridge));
        let line = match wait {
            Some(wait) => lines.recv_timeout(wait),
            None => lines.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let line = match line {
            Ok(Ok(line)) => line,
            Ok(Err(_)) => break 1,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break 0,
        };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(response) = protocol::handle_line(&mut bridge, &line)
            && (writeln!(out, "{response}").is_err() || out.flush().is_err())
        {
            break 1;
        }
    };
    if let Some(kits) = kits {
        kits.stop(&mut bridge);
    }
    code
}

fn recipe(path: &str, kits: Option<PathBuf>) -> i32 {
    let steps: Vec<Value> = match std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
    {
        Ok(steps) => steps,
        Err(e) => {
            eprintln!("{path}: {e}");
            return 2;
        }
    };
    let mut bridge = Bridge::new();
    let mut kits = start_kits(&mut bridge, kits);
    let mut failed = false;
    for (i, step) in steps.iter().enumerate() {
        let name = step["tool"].as_str().unwrap_or_default();
        if let Some(kits) = &mut kits {
            kits.turn(&mut bridge);
        }
        let line = match bridge.call(name, &step["arguments"]) {
            Ok(result) => json!({"step": i, "tool": name, "ok": true, "result": result}),
            Err(error) => {
                failed = true;
                json!({"step": i, "tool": name, "ok": false, "error": error})
            }
        };
        println!("{line}");
        if failed {
            break;
        }
    }
    if let Some(kits) = kits {
        kits.stop(&mut bridge);
    }
    i32::from(failed)
}
