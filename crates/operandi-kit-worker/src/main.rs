//! Command-line echo fixture for testing without a window or an installed kit.
use operandi_kit_api::fixture::Reply;
use operandi_kit_worker::{echo, serve_bulk};
use std::io;
use std::time::Duration;

fn main() -> io::Result<()> {
    let mode = std::env::args().nth(1);
    serve_bulk(io::stdin().lock(), io::stdout(), || {
        Ok(move |request, packet| match mode.as_deref() {
            Some("stall") => {
                std::thread::sleep(Duration::from_secs(30));
                echo(request).map(|reply| (reply, Vec::new()))
            }
            Some("crash") => std::process::exit(2),
            Some("wrong") => Ok((
                Reply::Tool {
                    pick: operandi_kit_api::interaction::Pick::Miss,
                    draw: Vec::new(),
                    edit: None,
                },
                Vec::new(),
            )),
            Some("mesh") => Ok((
                Reply::Evaluated {
                    basis: request.basis,
                    values: Vec::new(),
                },
                packet,
            )),
            _ => echo(request).map(|reply| (reply, packet)),
        })
    })
}
