//! A program with nothing but the Alembic helper, for tests/helper.rs: the
//! app answers the same argument. Not shipped.

/// A file of this name crashes the helper, whatever is in it.
const CRASH: &str = "crash-on-purpose.abc";

/// A file of this name keeps the helper busy.
const HANG: &str = "hang-on-purpose.abc";

fn main() {
    let file = std::env::args_os().nth(2).unwrap_or_default();
    let file = std::path::Path::new(&file);
    if file.ends_with(CRASH) {
        // The start of a good answer, then nothing.
        print!("OPABC-1\nN");
        std::process::abort();
    }
    if file.ends_with(HANG) {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
    operandi_alembic::serve_if_asked();
}
