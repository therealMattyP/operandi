//! Get Arnold Kit… (Preferences > Rendering > Renderer Libraries) and
//! `operandi.kit.get`: download the newest release of a renderer kit
//! Operandi knows (core `kit_get::GETTABLE`) for this computer, check its
//! SHA-256, then hand it to the ordinary kit install: the Install Kit
//! dialog (UIC-97: what it is, Install and Turn On / Install Only), or,
//! with `install:true`, `operandi.kit.install` and `operandi.kit.enable`.
//! There is no second install path. Only the kit is downloaded; the
//! renderer it connects comes from its maker.
//!
//! The download runs on its own thread; the status line and the button's
//! note show each step, and errors say plainly what's missing (no
//! network, no release yet, nothing for this computer).
use crate::online_library::Fetch;
use operandi_core::kits::kit_get::{self, GettableKit};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// The command.
pub(crate) const COMMAND: &str = "operandi.kit.get";

/// One running download and how it ends.
struct Running {
    kit: &'static GettableKit,
    install: bool,
    rx: Receiver<Step>,
}

/// What the download thread reports.
enum Step {
    /// A step started (shown as progress).
    Doing(String),
    /// The checked package, ready to install.
    Done(PathBuf),
    Failed(String),
}

/// Kit downloads: at most one at a time.
pub(crate) struct KitGet {
    running: Option<Running>,
    /// The step the running download is on.
    pub(crate) progress: Option<String>,
    /// How the last download ended, for the Preferences note.
    pub(crate) last: Option<String>,
    pub(super) fetch: Fetch,
}

impl Default for KitGet {
    fn default() -> Self {
        Self {
            running: None,
            progress: None,
            last: None,
            fetch: Arc::new(crate::online_library::curl_fetch),
        }
    }
}

impl KitGet {
    /// Whether a download is running.
    pub(crate) fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// Tests fetch from a fake release instead of GitHub.
    #[cfg(test)]
    pub(crate) fn set_fetch(&mut self, fetch: Fetch) {
        self.fetch = fetch;
    }
}

/// The download, on its own thread: release list, pick, checksums,
/// package into `folder`, check.
fn download(fetch: Fetch, kit: &'static GettableKit, folder: PathBuf, tx: Sender<Step>) {
    let result = download_steps(&fetch, kit, &folder, &tx);
    let _ = tx.send(match result {
        Ok(path) => Step::Done(path),
        Err(e) => Step::Failed(e),
    });
}

fn download_steps(
    fetch: &Fetch,
    kit: &'static GettableKit,
    folder: &Path,
    tx: &Sender<Step>,
) -> Result<PathBuf, String> {
    let say = |s: String| {
        let _ = tx.send(Step::Doing(s));
    };
    say(format!("Looking for the newest {} kit…", kit.label));
    let list = fetch(&kit_get::releases_url(kit.repo), None).map_err(|e| reach_error(kit, &e))?;
    let platform = operandi_core::kit_manifest::this_platform();
    let pick = kit_get::pick(&String::from_utf8_lossy(&list), kit, &platform)?;
    download_pick(fetch, &pick, folder, say).map_err(|e| reach_error(kit, &e))
}

/// Shared by first installs and user-confirmed updates.
pub(super) fn download_pick(
    fetch: &Fetch,
    pick: &kit_get::Pick,
    folder: &Path,
    say: impl Fn(String),
) -> Result<PathBuf, String> {
    let sums = fetch(&pick.sums_url, None)?;
    say(format!("Downloading {}…", pick.file));
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let dest = folder.join(&pick.file);
    let part = folder.join(format!("{}.part", pick.file));
    let bytes = fetch(&pick.url, Some(&part))?;
    // A fetch that answers in memory (a test) still lands on disk.
    if !bytes.is_empty() || !part.exists() {
        std::fs::write(&part, &bytes).map_err(|e| e.to_string())?;
    }
    say(format!("Checking {}…", pick.file));
    let data = std::fs::read(&part).map_err(|e| e.to_string())?;
    if let Err(e) = kit_get::check_sum(&data, &String::from_utf8_lossy(&sums), &pick.file) {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    std::fs::rename(&part, &dest).map_err(|e| e.to_string())?;
    Ok(dest)
}

/// A fetch error in plain words: GitHub not knowing the repository means
/// there's no release yet; anything else is the network.
fn reach_error(kit: &GettableKit, error: &str) -> String {
    if error.contains("404") {
        kit_get::no_release(kit)
    } else {
        format!("Couldn't download the {} kit: {error}", kit.label)
    }
}

impl crate::Operandi {
    /// `operandi.kit.get id:<id> [install:true]`.
    pub(crate) fn kit_get_command(&mut self, rest: &str) {
        match self.kit_get_start(rest) {
            Ok(m) => self.status = m,
            Err(m) => {
                self.kit_manager.get.last = Some(m.clone());
                self.status = m.clone();
                self.last_failure = Some(m);
            }
        }
    }

    fn kit_get_start(&mut self, rest: &str) -> Result<String, String> {
        let tokens = crate::command::tokens(rest)?;
        let b = operandi_core::command_args::bind(
            COMMAND,
            &tokens,
            &["id", "install", "check", "update"],
        )?;
        let id = b[0].ok_or(format!("{COMMAND} needs id:<kit> (such as arnold)"))?;
        let yes = |v: Option<&str>| v.is_some_and(|s| s.eq_ignore_ascii_case("true") || s == "1");
        if self.kit_manager.get.busy() || self.kit_manager.updates.busy() {
            return Err("Wait for the current kit download or check to finish".into());
        }
        if yes(b[2]) || yes(b[3]) {
            if yes(b[1]) || (yes(b[2]) && yes(b[3])) {
                return Err("Choose just one of check, update or install".into());
            }
            self.kit_manager.get.last = None;
            return self.start_kit_update(id, yes(b[3]));
        }
        let kit = kit_get::gettable(id).ok_or(format!(
            "Operandi can't get a kit called {id}; it knows {}",
            kit_get::GETTABLE
                .iter()
                .map(|k| k.id)
                .collect::<Vec<_>>()
                .join(", ")
        ))?;
        let install = yes(b[1]);
        let folder =
            crate::kit_commands::kit_cache_root(&self.environment.paths().kits()).join("Downloads");
        let (tx, rx) = channel();
        let fetch = self.kit_manager.get.fetch.clone();
        std::thread::spawn(move || download(fetch, kit, folder, tx));
        let get = &mut self.kit_manager.get;
        get.running = Some(Running { kit, install, rx });
        get.last = None;
        get.progress = Some(format!("Getting the {} kit…", kit.label));
        Ok(format!("Getting the {} kit…", kit.label))
    }

    /// Once per frame: follow a running download, and install what it
    /// brought.
    pub(crate) fn poll_kit_get(&mut self) {
        let Some(running) = &self.kit_manager.get.running else {
            return;
        };
        let mut finished = None;
        while let Ok(step) = running.rx.try_recv() {
            match step {
                Step::Doing(s) => {
                    self.status = s.clone();
                    self.kit_manager.get.progress = Some(s);
                }
                end => {
                    finished = Some(end);
                    break;
                }
            }
        }
        let Some(end) = finished else {
            return;
        };
        let Some(Running { kit, install, .. }) = self.kit_manager.get.running.take() else {
            return;
        };
        self.kit_manager.get.progress = None;
        match end {
            Step::Done(path) => self.kit_downloaded(kit, install, &path),
            Step::Failed(e) | Step::Doing(e) => {
                self.kit_manager.get.last = Some(e.clone());
                self.status = e.clone();
                self.last_failure = Some(e);
            }
        }
    }

    /// Hand the checked package to the ordinary install.
    fn kit_downloaded(&mut self, kit: &GettableKit, install: bool, path: &Path) {
        if !install {
            self.kit_manager.get.last = Some(format!("Downloaded {}", path.display()));
            self.ask_install_kit(path);
            return;
        }
        self.last_failure = None;
        self.execute(&format!(
            "operandi.kit.install path:{{{}}} replace:true",
            path.display()
        ));
        if self.last_failure.is_none() {
            self.execute(&format!("operandi.kit.enable id:{}", kit.id));
        }
        self.kit_manager.get.last = Some(self.status.clone());
    }
}
