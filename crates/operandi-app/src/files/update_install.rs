//! Installing an update in the app (Jason, 2026-12-19: "add a built-in
//! auto-updater so we don't have to copy the new files into the folder").
//! update_check.rs finds the newer build; with Install Updates on, OK on
//! its prompt starts here:
//!
//! 1. Where this copy lives (`this_place`): the Mac's `.app` bundle, the
//!    Windows folder holding `Operandi.exe`, or the Linux AppImage file. A
//!    development build, a copy macOS runs from a temporary place (App
//!    Translocation) or a folder Operandi can't write to can't update
//!    itself; the prompt then falls back to the browser and says why. On
//!    Windows a folder only an administrator may change (Program Files)
//!    still works: Windows asks for permission (update_admin.rs).
//! 2. The download (`start`), on a thread, by the system's `curl` from the
//!    release's fixed GitHub address (no user data sent). The file must
//!    have GitHub's SHA-256 (`Asset::sha256`) and match it, or nothing is
//!    installed.
//! 3. Unpacking next to the download in `<data>/Updates/<build>/new`: the
//!    Mac's zip by `ditto` (or the release `.dmg` by `hdiutil`), then
//!    `codesign --verify --deep --strict` so a bundle whose signature
//!    doesn't hold is never swapped in; Windows' zip by its own `tar.exe`.
//!    Nothing touches the running copy yet.
//! 4. When Operandi quits (restart or a normal quit), `spawn_helper`
//!    writes a small script and starts it on its own: it waits for this
//!    process to end, moves the old copy aside, moves the new one in (the
//!    old one comes back if that fails), deletes the old one, writes
//!    `last-install.txt` and, for a restart, opens the new copy.
//! 5. The next launch reads `last-install.txt` (`take_result`) and says
//!    how it went, then clears `<data>/Updates`.
//!
//! Only the app itself is replaced: preferences, layouts, kits and scenes
//! live elsewhere and are never touched. The Mac bundle is moved whole,
//! byte for byte as published, so its signature (ad-hoc for test builds,
//! Developer ID + notarization for releases) stays intact; `curl` adds no
//! quarantine flag, so Gatekeeper doesn't stop the new copy.
use crate::update_check::{Asset, Offer, Platform};
use operandi_core::kit_progress::ImportWatch;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// The helper's report for the next launch, in `<data>/Updates`.
pub const RESULT_FILE: &str = "last-install.txt";
/// The longest a download may take before curl gives up (seconds).
const DOWNLOAD_TIMEOUT: &str = "3600";
/// How often a running download looks for Cancel.
const CANCEL_POLL: Duration = Duration::from_millis(100);
/// Why a canceled download ended.
const CANCELED: &str = "canceled";

const DEV_BUILD: &str = "This is a development build, not an installed copy, so it can't \
     update itself";
const TRANSLOCATED: &str = "macOS is running this copy from a temporary place. Move Operandi \
     into Applications (or any folder), open it from there and check again";
const NOT_APPIMAGE: &str = "Operandi updates itself on Linux only when it runs as the AppImage";

// ------------------------------------------------------------ this copy

/// What an update replaces: this copy of Operandi.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub platform: Platform,
    /// The `.app` bundle, the folder holding `Operandi.exe`, or the
    /// AppImage file.
    pub path: PathBuf,
    /// Windows: only an administrator may change the folder it's in, so
    /// the swap asks for permission first (update_admin.rs).
    pub admin: bool,
}

/// This copy's place, or why it can't update itself.
pub fn this_place() -> Result<Place, String> {
    let exe = std::env::current_exe().map_err(|e| format!("Operandi can't find itself ({e})"))?;
    let mut place = place_for(
        Platform::current(),
        &exe,
        std::env::var_os("APPIMAGE").map(PathBuf::from),
    )?;
    if let Err((kind, why)) = writable_beside(&place.path) {
        place.admin = asks_admin(place.platform, kind);
        if !place.admin {
            return Err(why);
        }
    }
    Ok(place)
}

/// Whether a folder that refused a file (`kind`) can still be updated by
/// asking for an administrator's permission: Windows only.
fn asks_admin(platform: Platform, kind: std::io::ErrorKind) -> bool {
    platform == Platform::Windows && kind == std::io::ErrorKind::PermissionDenied
}

/// `exe`'s place on `platform` (`appimage`: Linux's `$APPIMAGE`).
pub fn place_for(
    platform: Platform,
    exe: &Path,
    appimage: Option<PathBuf>,
) -> Result<Place, String> {
    let path = match platform {
        Platform::Mac => {
            // Operandi.app/Contents/MacOS/<exe>
            let macos = exe.parent().filter(|p| p.ends_with("Contents/MacOS"));
            let bundle = macos
                .and_then(|m| m.parent()?.parent())
                .filter(|b| b.extension().is_some_and(|e| e == "app"))
                .ok_or(DEV_BUILD)?;
            if bundle.to_string_lossy().contains("/AppTranslocation/") {
                return Err(TRANSLOCATED.into());
            }
            bundle.to_path_buf()
        }
        Platform::Windows => {
            let named = exe
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("Operandi.exe"));
            // A cargo build (target\release\operandi-app.exe) isn't a copy
            // anyone installed.
            let folder = exe.parent().filter(|_| named).ok_or(DEV_BUILD)?;
            folder.to_path_buf()
        }
        Platform::Linux => appimage
            .filter(|p| p.is_absolute() && p.file_name().is_some())
            .ok_or(NOT_APPIMAGE)?,
    };
    Ok(Place {
        platform,
        path,
        admin: false,
    })
}

/// Whether Operandi may create files beside `path` (where the swap
/// happens): a quick test file, removed at once.
fn writable_beside(path: &Path) -> Result<(), (std::io::ErrorKind, String)> {
    let parent = path
        .parent()
        .ok_or((std::io::ErrorKind::NotFound, DEV_BUILD.to_owned()))?;
    let probe = parent.join(format!(".operandi-update-check-{}", std::process::id()));
    match std::fs::write(&probe, b"") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            Ok(())
        }
        Err(e) => Err((
            e.kind(),
            format!(
                "Operandi can't write to {} ({e}), so it can't replace itself there",
                parent.display()
            ),
        )),
    }
}

// ------------------------------------------------------------ download

/// A downloaded, checked and unpacked update, waiting for Operandi to
/// quit.
#[derive(Clone, Debug, PartialEq)]
pub struct Staged {
    pub place: Place,
    /// The new copy, unpacked (bundle, folder or AppImage). With
    /// `place.admin`, the checked zip: the administrator's part unpacks it
    /// itself.
    pub new: PathBuf,
    /// The download's SHA-256, lowercase hex.
    pub sha256: String,
    /// Where the new copy goes: `place.path`, or on the Mac a test build's
    /// new name beside it (`final_path`).
    pub final_path: PathBuf,
    /// `<data>/Updates/<build>`: the download, the unpacked copy, the
    /// helper script.
    pub work: PathBuf,
}

/// A download running on its thread.
pub struct Download {
    /// The file being written; its size is the progress.
    pub file: PathBuf,
    pub total: u64,
    /// The step after the download (checking, unpacking), and Cancel.
    watch: Arc<ImportWatch>,
    result: mpsc::Receiver<Result<Staged, String>>,
}
impl Download {
    /// Bytes downloaded so far: the file's size.
    pub fn got(&self) -> u64 {
        std::fs::metadata(&self.file).map_or(0, |m| m.len())
    }
    /// Percent done, from the file's size so far.
    pub fn percent(&self) -> Option<u64> {
        (self.total > 0).then(|| (self.got() * 100 / self.total).min(100))
    }
    /// What happens once the file is here; empty while it downloads.
    pub fn step(&self) -> String {
        self.watch.progress().text
    }
    /// Stops the download; `take` then gives an error once it has.
    pub fn cancel(&self) {
        self.watch.cancel();
    }
    pub fn is_canceled(&self) -> bool {
        self.watch.is_canceled()
    }
    /// The finished result, once there is one.
    pub fn take(&self) -> Option<Result<Staged, String>> {
        match self.result.try_recv() {
            // Cancel came just as the last step finished: Cancel wins.
            Ok(Ok(staged)) if self.is_canceled() => {
                let _ = std::fs::remove_dir_all(&staged.work);
                Some(Err(CANCELED.into()))
            }
            Ok(r) => Some(r),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err("The download stopped".into())),
        }
    }
}

#[cfg(test)]
impl Download {
    /// A download that writes nothing itself and ends when told to.
    pub fn for_test(file: PathBuf, total: u64) -> (Self, mpsc::Sender<Result<Staged, String>>) {
        let (send, result) = mpsc::channel();
        let watch = Arc::new(ImportWatch::new());
        let download = Self {
            file,
            total,
            watch,
            result,
        };
        (download, send)
    }
}

/// Starts downloading `offer`'s file into `updates` for `place`; `wake`
/// is called from the thread when it's done.
pub fn start(
    offer: &Offer,
    place: Place,
    updates: &Path,
    wake: impl Fn() + Send + 'static,
) -> Result<Download, String> {
    let asset = offer
        .asset
        .clone()
        .ok_or("GitHub doesn't list this platform's file for that build")?;
    if asset.sha256.is_none() {
        return Err("GitHub gave no checksum for the file, so it can't be checked".into());
    }
    let url = offer.download_url().ok_or("no download address")?;
    let work = updates.join(folder_name(&offer.key));
    if work.exists() {
        std::fs::remove_dir_all(&work).map_err(|e| format!("couldn't clear {e}"))?;
    }
    std::fs::create_dir_all(&work).map_err(|e| format!("couldn't make a folder for it ({e})"))?;
    let file = work.join(&asset.name);
    let (send, result) = mpsc::channel();
    let watch = Arc::new(ImportWatch::new());
    let job = (url, asset.clone(), place, work, file.clone(), watch.clone());
    std::thread::Builder::new()
        .name("update-download".into())
        .spawn(move || {
            let (url, asset, place, work, file, watch) = job;
            let staged = prepare(&url, &asset, place, &work, &file, &watch);
            if watch.is_canceled() {
                let _ = std::fs::remove_dir_all(&work);
            }
            let _ = send.send(staged);
            wake();
        })
        .map_err(|e| format!("couldn't start the download ({e})"))?;
    Ok(Download {
        file,
        total: asset.size,
        watch,
        result,
    })
}

/// A folder name from a Skip This Build key (a tag or a commit, both
/// plain already; anything else is dropped).
fn folder_name(key: &str) -> String {
    let name: String = key
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .take(64)
        .collect();
    if name.is_empty() || name.starts_with('.') {
        "update".into()
    } else {
        name
    }
}

/// The thread's work: download, check, unpack.
fn prepare(
    url: &str,
    asset: &Asset,
    place: Place,
    work: &Path,
    file: &Path,
    watch: &ImportWatch,
) -> Result<Staged, String> {
    let mut curl = Command::new("curl");
    curl.args(["-fsSL", "--max-time", DOWNLOAD_TIMEOUT])
        .args(["-H", "User-Agent: Operandi"])
        .arg("-o")
        .arg(file)
        .arg(url);
    run_until_canceled(curl, "curl", watch).map_err(|e| format!("the download failed: {e}"))?;
    step(watch, "Checking the download…")?;
    check_file(file, asset)?;
    let new = if place.admin {
        file.to_path_buf()
    } else {
        step(watch, "Unpacking the update…")?;
        unpack(place.platform, file, &work.join("new"))?
    };
    let final_path = final_path(&place, &new);
    Ok(Staged {
        place,
        new,
        final_path,
        sha256: asset.sha256.clone().unwrap_or_default(),
        work: work.to_path_buf(),
    })
}

/// The next step begins, unless Cancel was pressed.
fn step(watch: &ImportWatch, text: &str) -> Result<(), String> {
    use operandi_core::interchange::Progress;
    if watch.is_canceled() {
        return Err(CANCELED.into());
    }
    watch.report(1., text);
    Ok(())
}

/// The download is the file GitHub published: its size and SHA-256.
fn check_file(file: &Path, asset: &Asset) -> Result<(), String> {
    let size = std::fs::metadata(file)
        .map_err(|e| format!("the download is missing ({e})"))?
        .len();
    if asset.size > 0 && size != asset.size {
        return Err(format!(
            "the download is {size} bytes, not the {} GitHub lists",
            asset.size
        ));
    }
    let want = asset.sha256.as_deref().ok_or("no checksum")?;
    let got = sha256_hex(file).map_err(|e| format!("couldn't read the download ({e})"))?;
    if got != want {
        return Err("the download doesn't match GitHub's checksum".into());
    }
    Ok(())
}

/// `file`'s SHA-256, lowercase hex.
pub fn sha256_hex(file: &Path) -> std::io::Result<String> {
    let mut reader = std::fs::File::open(file)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Unpacks `file` into `into` and returns the new copy.
fn unpack(platform: Platform, file: &Path, into: &Path) -> Result<PathBuf, String> {
    match platform {
        Platform::Mac => unpack_mac(file, into),
        Platform::Windows => unpack_windows(file, into),
        Platform::Linux => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))
                    .map_err(|e| format!("couldn't make the AppImage runnable ({e})"))?;
            }
            Ok(file.to_path_buf())
        }
    }
}

/// The Mac's zip (test builds) or `.dmg` (releases), then the signature
/// check.
fn unpack_mac(file: &Path, into: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(into).map_err(|e| e.to_string())?;
    if file.extension().is_some_and(|e| e == "dmg") {
        let mount = into.with_file_name("mount");
        let _ = std::fs::create_dir_all(&mount);
        let mut attach = Command::new("hdiutil");
        attach
            .args([
                "attach",
                "-nobrowse",
                "-readonly",
                "-noautoopen",
                "-mountpoint",
            ])
            .arg(&mount)
            .arg(file);
        run(attach, "hdiutil").map_err(|e| format!("couldn't open the disk image: {e}"))?;
        let copied = only_child(&mount, |p| has_extension(p, "app")).and_then(|app| {
            let to = into.join(app.file_name().unwrap_or_default());
            let mut ditto = Command::new("ditto");
            ditto.arg(&app).arg(&to);
            run(ditto, "ditto").map(|_| to)
        });
        let mut detach = Command::new("hdiutil");
        detach.args(["detach", "-quiet"]).arg(&mount);
        let _ = run(detach, "hdiutil");
        copied.map_err(|e| format!("couldn't copy the app from the disk image: {e}"))?;
    } else {
        let mut ditto = Command::new("ditto");
        ditto.args(["-x", "-k"]).arg(file).arg(into);
        run(ditto, "ditto").map_err(|e| format!("couldn't unzip the update: {e}"))?;
    }
    let app = only_child(into, |p| has_extension(p, "app"))
        .map_err(|e| format!("the update holds no app ({e})"))?;
    let mut verify = Command::new("codesign");
    verify.args(["--verify", "--deep", "--strict"]).arg(&app);
    run(verify, "codesign").map_err(|e| format!("the new app's signature doesn't hold: {e}"))?;
    // Not set by curl; cleared in case a future download path adds it.
    let mut xattr = Command::new("xattr");
    xattr.args(["-dr", "com.apple.quarantine"]).arg(&app);
    let _ = run(xattr, "xattr");
    Ok(app)
}

/// Windows' zip: one folder holding `Operandi.exe` (build-release.sh).
fn unpack_windows(file: &Path, into: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(into).map_err(|e| e.to_string())?;
    // Windows' own tar.exe (Windows 10 and later) reads zips.
    let tar = std::env::var_os("SystemRoot")
        .map(|root| PathBuf::from(root).join("System32").join("tar.exe"))
        .filter(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from("tar"));
    let mut command = Command::new(tar);
    command.arg("-xf").arg(file).arg("-C").arg(into);
    run(command, "tar").map_err(|e| format!("couldn't unzip the update: {e}"))?;
    let has_exe = |p: &Path| p.join("Operandi.exe").is_file();
    if has_exe(into) {
        return Ok(into.to_path_buf());
    }
    only_child(into, |p| p.is_dir() && has_exe(p))
        .map_err(|_| "the update holds no Operandi.exe".into())
}

fn has_extension(path: &Path, ext: &str) -> bool {
    path.extension().is_some_and(|e| e == ext)
}

/// The one entry of `dir` that `pick` accepts.
fn only_child(dir: &Path, pick: impl Fn(&Path) -> bool) -> Result<PathBuf, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
    let mut found: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| pick(p))
        .collect();
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err("nothing found".into()),
        n => Err(format!("{n} candidates")),
    }
}

/// Runs `command` quietly; its error text on failure.
fn run(mut command: Command, name: &str) -> Result<(), String> {
    command.stdin(std::process::Stdio::null());
    no_console(&mut command);
    let out = command.output().map_err(|e| not_run(name, &e))?;
    outcome(name, out.status, &out.stderr)
}

/// `run`, ended early when `watch` is canceled.
fn run_until_canceled(mut command: Command, name: &str, watch: &ImportWatch) -> Result<(), String> {
    use std::process::Stdio;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_console(&mut command);
    let mut child = command.spawn().map_err(|e| not_run(name, &e))?;
    let status = loop {
        if watch.is_canceled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(CANCELED.into());
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(CANCEL_POLL),
            Err(e) => return Err(not_run(name, &e)),
        }
    };
    // Read once it ended: curl's `-sS` error is one short line, far below
    // what a pipe holds.
    let mut stderr = Vec::new();
    if let Some(mut pipe) = child.stderr.take() {
        let _ = pipe.read_to_end(&mut stderr);
    }
    outcome(name, status, &stderr)
}

fn not_run(name: &str, e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => format!("{name} isn't installed"),
        _ => format!("{name} couldn't run ({e})"),
    }
}

/// How an ended program did: its error text on failure.
fn outcome(name: &str, status: std::process::ExitStatus, stderr: &[u8]) -> Result<(), String> {
    if status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(stderr);
    let why = why.trim();
    Err(if why.is_empty() {
        format!("{name} failed ({status})")
    } else {
        format!("{name}: {why}")
    })
}

/// No console window flashing up on Windows.
fn no_console(_command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        _command.creation_flags(CREATE_NO_WINDOW);
    }
}

/// Where the new copy goes. On the Mac a test build's bundle carries its
/// commit ("Operandi Test Build 1a2b3c4d.app"); the new one takes its own
/// name when the old one follows that pattern, so the name never shows an
/// old commit. Otherwise (a release's "Operandi.app", a renamed copy) the
/// user's own path is kept.
fn final_path(place: &Place, new: &Path) -> PathBuf {
    if place.platform != Platform::Mac {
        return place.path.clone();
    }
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
    let (Some(old), Some(new_name), Some(dir)) =
        (name(&place.path), name(new), place.path.parent())
    else {
        return place.path.clone();
    };
    let renamed = dir.join(&new_name);
    if takes_new_name(&old, &new_name) && (!renamed.exists() || renamed == place.path) {
        renamed
    } else {
        place.path.clone()
    }
}

/// "<prefix> <commit>.app" on both sides, with the same prefix.
pub fn takes_new_name(old: &str, new: &str) -> bool {
    let split = |name: &str| {
        let stem = name.strip_suffix(".app")?;
        let (prefix, commit) = stem.rsplit_once(' ')?;
        let hex = commit.len() >= 7 && commit.chars().all(|c| c.is_ascii_hexdigit());
        hex.then(|| prefix.to_owned())
    };
    matches!((split(old), split(new)), (Some(a), Some(b)) if a == b)
}

// ------------------------------------------------------------ the swap

/// The old copy's name while the new one moves in: beside it, so the move
/// is a rename on the same disk.
pub(super) fn backup_path(place: &Place) -> PathBuf {
    let mut name = place.path.file_name().unwrap_or_default().to_os_string();
    name.push(".previous");
    place.path.with_file_name(name)
}

/// `text` as one single-quoted shell word.
fn sh_quote(text: &Path) -> String {
    format!("'{}'", text.to_string_lossy().replace('\'', r"'\''"))
}

/// `text` as one single-quoted PowerShell string.
pub(super) fn ps_quote(text: &Path) -> String {
    format!("'{}'", text.to_string_lossy().replace('\'', "''"))
}

/// The macOS / Linux helper (`/bin/sh`).
pub fn sh_script(staged: &Staged, pid: u32, relaunch: bool, result: &Path) -> String {
    let open = match staged.place.platform {
        Platform::Mac => "open \"$1\"",
        _ => "nohup \"$1\" >/dev/null 2>&1 &",
    };
    format!(
        r#"#!/bin/sh
# Written by Operandi to install an update once it has quit
# (crates/operandi-app/src/files/update_install.rs).
pid={pid}
target={target}
staged={staged}
final={final_path}
backup={backup}
result={result}
work={work}
relaunch={relaunch}
launch() {{
    if [ "$relaunch" = 1 ]; then
        {open}
    fi
}}
fail() {{ printf 'failed %s\n' "$1" > "$result"; rm -rf "$work"; launch "$target"; exit 1; }}
n=0
while kill -0 "$pid" 2>/dev/null; do
    n=$((n + 1))
    [ "$n" -gt 600 ] && fail "Operandi didn't quit within two minutes"
    sleep 0.2
done
rm -rf "$backup"
why="$(mv "$target" "$backup" 2>&1)" || fail "couldn't move the old copy aside: $why"
if ! why="$(mv "$staged" "$final" 2>&1)"; then
    rm -rf "$final"
    mv "$backup" "$target"
    fail "couldn't move the new copy in: $why"
fi
rm -rf "$backup"
printf 'ok %s\n' "$final" > "$result"
rm -rf "$work"
launch "$final"
exit 0
"#,
        target = sh_quote(&staged.place.path),
        staged = sh_quote(&staged.new),
        final_path = sh_quote(&staged.final_path),
        backup = sh_quote(&backup_path(&staged.place)),
        result = sh_quote(result),
        work = sh_quote(&staged.work),
        relaunch = u8::from(relaunch),
    )
}

/// The Windows helper (PowerShell, part of every Windows 10 and 11).
pub fn ps_script(staged: &Staged, pid: u32, relaunch: bool, result: &Path) -> String {
    let backup = backup_path(&staged.place);
    let backup_name = backup.file_name().unwrap_or_default();
    let target_name = staged.place.path.file_name().unwrap_or_default();
    format!(
        r#"# Written by Operandi to install an update once it has quit
# (crates/operandi-app/src/files/update_install.rs).
$ErrorActionPreference = 'Stop'
$target = {target}
$staged = {staged}
$backup = {backup}
$result = {result}
$work = {work}
try {{ Wait-Process -Id {pid} -Timeout 120 -ErrorAction SilentlyContinue }} catch {{}}
$ok = $false; $why = ''
# Windows (and virus scanners) may hold the old files a while after
# Operandi ends: up to {tries} tries, half a second apart.
for ($i = 0; $i -lt {tries} -and -not $ok; $i++) {{
    try {{
        if (Test-Path -LiteralPath $backup) {{ Remove-Item -LiteralPath $backup -Recurse -Force }}
        Rename-Item -LiteralPath $target -NewName {backup_name}
        $ok = $true
    }} catch {{ $why = $_.Exception.Message; Start-Sleep -Milliseconds 500 }}
}}
if ($ok) {{
    try {{ Move-Item -LiteralPath $staged -Destination $target }}
    catch {{
        try {{ Copy-Item -LiteralPath $staged -Destination $target -Recurse }}
        catch {{
            $why = $_.Exception.Message; $ok = $false
            if (Test-Path -LiteralPath $target) {{ Remove-Item -LiteralPath $target -Recurse -Force }}
            Rename-Item -LiteralPath $backup -NewName {target_name}
        }}
    }}
}}
if ($ok) {{
    Remove-Item -LiteralPath $backup -Recurse -Force -ErrorAction SilentlyContinue
    Set-Content -Encoding UTF8 -LiteralPath $result -Value ('ok ' + $target)
}} else {{
    Set-Content -Encoding UTF8 -LiteralPath $result -Value ('failed ' + $why + ' Close every Operandi window and anything open in its folder, then check for updates again.')
}}
Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
if ({relaunch}) {{ Start-Process -FilePath (Join-Path $target 'Operandi.exe') }}
"#,
        target = ps_quote(&staged.place.path),
        staged = ps_quote(&staged.new),
        backup = ps_quote(&backup),
        result = ps_quote(result),
        work = ps_quote(&staged.work),
        backup_name = ps_quote(Path::new(backup_name)),
        target_name = ps_quote(Path::new(target_name)),
        relaunch = if relaunch { "$true" } else { "$false" },
        tries = WINDOWS_MOVE_TRIES,
    )
}

/// How many times the Windows helper tries to move the old folder aside.
pub(super) const WINDOWS_MOVE_TRIES: u32 = 60;

/// Writes the helper into the update's folder and starts it on its own,
/// so it outlives Operandi. Called as Operandi quits.
pub fn spawn_helper(staged: &Staged, relaunch: bool, updates: &Path) -> std::io::Result<()> {
    helper_command(staged, relaunch, updates)?
        .spawn()
        .map(|_| ())
}

/// Windows PowerShell reads a script without this mark in the PC's old
/// code page, which garbles a folder such as `C:\Users\José`.
fn with_bom(script: &str) -> String {
    format!("\u{feff}{script}")
}

/// The helper, ready to start: its script written, its folder set.
fn helper_command(staged: &Staged, relaunch: bool, updates: &Path) -> std::io::Result<Command> {
    let result = updates.join(RESULT_FILE);
    let _ = std::fs::remove_file(&result);
    let pid = std::process::id();
    let mut command = if staged.place.platform == Platform::Windows {
        let script = staged.work.join("install.ps1");
        let text = if staged.place.admin {
            super::update_admin::outer_script(staged, pid, relaunch, &result)
        } else {
            ps_script(staged, pid, relaunch, &result)
        };
        std::fs::write(&script, with_bom(&text))?;
        let mut c = Command::new("powershell.exe");
        c.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
        ])
        .args(["-WindowStyle", "Hidden", "-File"])
        .arg(script);
        no_console(&mut c);
        c
    } else {
        let script = staged.work.join("install.sh");
        std::fs::write(&script, sh_script(staged, pid, relaunch, &result))?;
        let mut c = Command::new("/bin/sh");
        c.arg(script);
        // The AppImage runtime's own settings must not reach the new copy.
        for key in ["APPIMAGE", "APPDIR", "ARGV0", "OWD"] {
            c.env_remove(key);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            // Its own process group: Operandi's quit doesn't take it along.
            c.process_group(0);
        }
        c
    };
    // Not Operandi's own working folder (often the install folder, as
    // Explorer starts programs there): Windows won't rename a folder that
    // is any process's working folder, so the helper sitting in it made
    // every Windows install fail and reopen the old copy (#1908). Not the
    // update's own folder either: the helper deletes that at the end.
    command
        .current_dir(updates)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    Ok(command)
}

/// How long a download nobody installed is kept (another Operandi still
/// running may be about to install its own, multi-instance).
const LEFTOVER_AGE: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// The last install's outcome (`Ok(new copy)` or `Err(why)`), once: the
/// report is deleted. The helper deletes its own folder; downloads left
/// over from a quit that never came (a crash) go after a day.
pub fn take_result(updates: &Path) -> Option<Result<String, String>> {
    let report = updates.join(RESULT_FILE);
    let text = std::fs::read_to_string(&report).ok();
    let _ = std::fs::remove_file(&report);
    clear_leftovers(updates, LEFTOVER_AGE);
    let text = text?;
    // PowerShell's UTF-8 files start with a mark (see `with_bom`).
    let text = text.trim_start_matches('\u{feff}');
    let line = text.lines().next().unwrap_or("").trim();
    Some(match line.split_once(' ') {
        Some(("ok", path)) => Ok(path.to_owned()),
        Some(("failed", why)) => Err(why.to_owned()),
        _ if line == "ok" => Ok(String::new()),
        _ => Err("the installer left no reason".into()),
    })
}

/// Deletes `updates`' folders not changed for `age`.
fn clear_leftovers(updates: &Path, age: std::time::Duration) {
    let Ok(entries) = std::fs::read_dir(updates) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| now.duration_since(t).is_ok_and(|d| d >= age));
        if old && entry.path().is_dir() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

// ------------------------------------------------------------ app state

/// Where an install stands.
#[derive(Default)]
pub enum Installer {
    #[default]
    Idle,
    Downloading(Download),
    /// Installs when Operandi quits.
    Ready(Staged),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn staged(platform: Platform, path: &str, new: &str) -> Staged {
        let place = Place {
            platform,
            path: path.into(),
            admin: false,
        };
        Staged {
            sha256: "0".repeat(64),
            final_path: final_path(&place, Path::new(new)),
            place,
            new: new.into(),
            work: "/data/Updates/1a2b3c4d".into(),
        }
    }

    #[test]
    fn this_copy_is_the_bundle_the_folder_or_the_appimage() {
        let mac = place_for(
            Platform::Mac,
            Path::new("/Applications/Operandi.app/Contents/MacOS/Operandi"),
            None,
        );
        assert_eq!(
            mac.unwrap().path,
            PathBuf::from("/Applications/Operandi.app")
        );
        // cargo run, and a translocated copy, can't update themselves.
        let dev = place_for(
            Platform::Mac,
            Path::new("/src/target/release/operandi-app"),
            None,
        );
        assert_eq!(dev, Err(DEV_BUILD.into()));
        let moved = place_for(
            Platform::Mac,
            Path::new("/private/var/folders/x/AppTranslocation/1/d/Operandi.app/Contents/MacOS/O"),
            None,
        );
        assert_eq!(moved, Err(TRANSLOCATED.into()));
        let win = place_for(
            Platform::Windows,
            Path::new("/Tools/Operandi/Operandi.exe"),
            None,
        );
        assert_eq!(win.unwrap().path, PathBuf::from("/Tools/Operandi"));
        let cargo = place_for(
            Platform::Windows,
            Path::new("/t/release/operandi-app.exe"),
            None,
        );
        assert_eq!(cargo, Err(DEV_BUILD.into()));
        // A full path on the machine the test runs on: Windows' has a drive.
        let appimage = std::env::temp_dir().join("Operandi.AppImage");
        let linux = place_for(
            Platform::Linux,
            Path::new("/tmp/.mount_Opx/usr/bin/operandi"),
            Some(appimage.clone()),
        );
        assert_eq!(linux.unwrap().path, appimage);
        let plain = place_for(Platform::Linux, Path::new("/usr/bin/operandi"), None);
        assert_eq!(plain, Err(NOT_APPIMAGE.into()));
    }

    #[test]
    fn a_folder_only_an_administrator_may_change_asks_on_windows() {
        use std::io::ErrorKind::{PermissionDenied, StorageFull};
        assert!(asks_admin(Platform::Windows, PermissionDenied));
        assert!(!asks_admin(Platform::Windows, StorageFull));
        assert!(!asks_admin(Platform::Mac, PermissionDenied));
        assert!(!asks_admin(Platform::Linux, PermissionDenied));
    }

    #[test]
    fn a_test_build_bundle_takes_its_new_name() {
        assert!(takes_new_name(
            "Operandi Test Build 1a2b3c4d.app",
            "Operandi Test Build 9f8e7d6c.app"
        ));
        assert!(!takes_new_name("Operandi.app", "Operandi.app"));
        assert!(!takes_new_name(
            "My Operandi.app",
            "Operandi Test Build 9f8e7d6c.app"
        ));
        assert!(!takes_new_name(
            "Operandi Test Build old.app",
            "Operandi Test Build 9f8e7d6c.app"
        ));
        let s = staged(
            Platform::Mac,
            "/nowhere/Applications/Operandi Test Build 1a2b3c4d.app",
            "/data/Updates/x/new/Operandi Test Build 9f8e7d6c.app",
        );
        assert_eq!(
            s.final_path,
            PathBuf::from("/nowhere/Applications/Operandi Test Build 9f8e7d6c.app")
        );
        let release = staged(
            Platform::Mac,
            "/nowhere/Applications/Operandi.app",
            "/data/Updates/v0.3.0/new/Operandi.app",
        );
        assert_eq!(release.final_path, release.place.path);
        let win = staged(
            Platform::Windows,
            "C:/Tools/Op",
            "C:/data/Updates/x/new/Op 9f8e",
        );
        assert_eq!(win.final_path, PathBuf::from("C:/Tools/Op"));
    }

    #[test]
    fn helper_scripts_quote_every_path() {
        let s = staged(
            Platform::Mac,
            "/Users/o'neil/Apps/Operandi.app",
            "/data/Updates/x/new/Operandi.app",
        );
        let sh = sh_script(&s, 4242, true, Path::new("/data/Updates/last-install.txt"));
        assert!(
            sh.contains(r"target='/Users/o'\''neil/Apps/Operandi.app'"),
            "{sh}"
        );
        // The slash before the name is the test machine's own.
        let slash = std::path::MAIN_SEPARATOR;
        let backup = format!(r"backup='/Users/o'\''neil/Apps{slash}Operandi.app.previous'");
        assert!(sh.contains(&backup), "{sh}");
        assert!(sh.contains("pid=4242\n"));
        assert!(sh.contains("relaunch=1\n"));
        assert!(sh.contains("open \"$1\""));
        // Both platforms' scripts, relaunch on and off, are valid sh.
        for platform in [Platform::Mac, Platform::Linux] {
            for relaunch in [true, false] {
                let mut p = s.clone();
                p.place.platform = platform;
                let text = sh_script(&p, 1, relaunch, Path::new("/r"));
                #[cfg(unix)]
                {
                    let out = Command::new("/bin/sh").args(["-n", "-c", &text]).output();
                    let out = out.unwrap();
                    assert!(out.status.success(), "{text}\n{out:?}");
                }
                let _ = text;
            }
        }
        // Forward slashes: the test runs on every platform.
        let w = staged(
            Platform::Windows,
            "C:/Op's/Operandi",
            "C:/d/Updates/x/new/Operandi",
        );
        let ps = ps_script(&w, 7, false, Path::new("C:/d/Updates/last-install.txt"));
        assert!(ps.contains("$target = 'C:/Op''s/Operandi'"), "{ps}");
        assert!(ps.contains("-NewName 'Operandi.previous'"));
        assert!(ps.contains("Wait-Process -Id 7 "));
        assert!(ps.contains("if ($false)"));
    }

    #[cfg(unix)]
    #[test]
    fn the_sh_helper_swaps_and_reports() {
        // A real run on a fake "app": the old folder goes, the new one
        // takes its place, and the report says so.
        let root = std::env::temp_dir().join(format!("operandi-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app = root.join("Apps").join("Operandi.AppImage");
        let new = root.join("Updates").join("x").join("new.AppImage");
        std::fs::create_dir_all(app.parent().unwrap()).unwrap();
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::write(&app, "old").unwrap();
        std::fs::write(&new, "new").unwrap();
        let mut s = staged(
            Platform::Linux,
            app.to_str().unwrap(),
            new.to_str().unwrap(),
        );
        let updates = root.join("Updates");
        let result = updates.join(RESULT_FILE);
        s.work = updates.join("x");
        // A pid that has already ended: the helper doesn't wait.
        let mut gone = Command::new("true").spawn().unwrap();
        let pid = gone.id();
        gone.wait().unwrap();
        let script = root.join("install.sh");
        std::fs::write(&script, sh_script(&s, pid, false, &result)).unwrap();
        let status = Command::new("/bin/sh").arg(&script).status().unwrap();
        assert!(status.success());
        assert_eq!(std::fs::read_to_string(&app).unwrap(), "new");
        assert!(!backup_path(&s.place).exists());
        assert_eq!(
            take_result(&updates),
            Some(Ok(app.to_string_lossy().into_owned()))
        );
        // Windows PowerShell's report starts with a byte order mark.
        std::fs::write(&result, "\u{feff}failed no room\r\n").unwrap();
        assert_eq!(take_result(&updates), Some(Err("no room".into())));
        assert!(!s.work.exists(), "the helper clears its own folder");
        assert!(!result.exists(), "the report is read once");
        assert_eq!(take_result(&updates), None);
        // A leftover download goes only once it's old.
        let left = updates.join("old");
        std::fs::create_dir_all(&left).unwrap();
        clear_leftovers(&updates, LEFTOVER_AGE);
        assert!(left.exists());
        clear_leftovers(&updates, std::time::Duration::ZERO);
        assert!(!left.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_helper_never_runs_inside_the_folder_it_replaces() {
        // #1908: on Windows the helper inherited Operandi's working folder
        // (the install folder), which Windows then refused to rename.
        let root = std::env::temp_dir().join(format!("operandi-helper-{}", std::process::id()));
        let updates = root.join("Updates");
        let work = updates.join("x");
        std::fs::create_dir_all(&work).unwrap();
        for platform in [Platform::Windows, Platform::Mac, Platform::Linux] {
            let mut s = staged(platform, "/Apps/Operandi", "/Updates/x/new");
            s.work = work.clone();
            let command = helper_command(&s, true, &updates).unwrap();
            assert_eq!(command.get_current_dir(), Some(updates.as_path()));
        }
        let ps = std::fs::read_to_string(work.join("install.ps1")).unwrap();
        assert!(
            ps.contains(&format!("$i -lt {WINDOWS_MOVE_TRIES} ")),
            "{ps}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn checksums_and_sizes_are_checked() {
        let dir = std::env::temp_dir().join(format!("operandi-sha-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("f.zip");
        std::fs::write(&file, "abc").unwrap();
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256_hex(&file).unwrap(), abc);
        let asset = |size, sha: &str| Asset {
            name: "f.zip".into(),
            size,
            sha256: Some(sha.into()),
        };
        assert_eq!(check_file(&file, &asset(3, abc)), Ok(()));
        assert!(check_file(&file, &asset(4, abc)).is_err());
        assert!(check_file(&file, &asset(3, &"0".repeat(64))).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancel_wins_over_an_update_that_just_finished() {
        let work = std::env::temp_dir().join(format!("operandi-cancel-{}", std::process::id()));
        std::fs::create_dir_all(&work).unwrap();
        let (download, send) = Download::for_test(work.join("f.zip"), 3);
        let mut s = staged(Platform::Linux, "/Apps/Operandi", "/Updates/x/new");
        s.work = work.clone();
        send.send(Ok(s)).unwrap();
        download.cancel();
        assert_eq!(download.take(), Some(Err(CANCELED.into())));
        assert!(!work.exists(), "the download is deleted");
    }

    #[cfg(unix)]
    #[test]
    fn cancel_stops_the_program_and_errors_come_through() {
        let watch = Arc::new(ImportWatch::new());
        let mut fails = Command::new("/bin/sh");
        fails.args(["-c", "echo no network >&2; exit 6"]);
        assert_eq!(
            run_until_canceled(fails, "curl", &watch),
            Err("curl: no network".into())
        );
        let canceler = watch.clone();
        let presses = std::thread::spawn(move || {
            std::thread::sleep(CANCEL_POLL);
            canceler.cancel();
        });
        let started = std::time::Instant::now();
        let mut long = Command::new("sleep");
        long.arg("60");
        assert_eq!(
            run_until_canceled(long, "curl", &watch),
            Err(CANCELED.into())
        );
        assert!(started.elapsed() < Duration::from_secs(30));
        presses.join().unwrap();
        assert_eq!(step(&watch, "Checking"), Err(CANCELED.into()));
    }

    #[test]
    fn folder_names_stay_plain() {
        assert_eq!(folder_name("1a2b3c4d"), "1a2b3c4d");
        assert_eq!(folder_name("v0.3.0"), "v0.3.0");
        assert_eq!(folder_name("../.."), "update");
        assert_eq!(folder_name(""), "update");
    }
}
