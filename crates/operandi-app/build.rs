//! With `--features cycles`, lets the app find liboperandi_cycles at run
//! time: next to the build output during development, and in the app
//! bundle's Frameworks folder once scripts/bundle-dev.sh copies it there.
//! Windows finds the DLLs next to Operandi.exe without any setting.
//!
//! Writes the rendered-icon table (rendered_icons.rs) from
//! assets/rendered-icons/icons.txt, embedding just the PNGs it lists.
//!
//! Also stamps the git commit into OPERANDI_GIT_COMMIT for bug and crash
//! reports (bug_report.rs): short hash, "+dirty" with uncommitted changes to
//! tracked files, "unknown" outside a git checkout. OPERANDI_GIT_COMMIT_TIME
//! is that commit's time (Unix seconds, empty when unknown) for the update
//! check (update_check.rs), which also reads OPERANDI_DEFAULT_UPDATE_CHANNEL
//! (`test` makes a build follow the Test channel until the user picks one).
include!("../operandi-core/build_specs.rs");

fn main() {
    find_private_specs();
    stamp_git_commit();
    embed_shipped_layouts();
    embed_rendered_icons();
    embed_tips();
    embed_lessons();
    embed_guide_words();
    set_windows_main_stack();
    embed_windows_icon();
    find_linux_libpython();
    println!("cargo:rerun-if-env-changed=DEP_OPERANDI_CYCLES_ROOT");
    println!("cargo:rerun-if-env-changed=DEP_OPERANDI_USD_ROOT");
    // The USD bridge (`--features usd`) is found the same way as Cycles.
    let roots =
        ["DEP_OPERANDI_CYCLES_ROOT", "DEP_OPERANDI_USD_ROOT"].map(|key| std::env::var(key).ok());
    if roots.iter().any(Option::is_some) {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
            println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../Frameworks");
        } else if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
            // Next to the program, or in ../lib as in the AppImage
            // (scripts/build-release.sh).
            println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN");
            println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/../lib");
        }
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
            for dir in roots.iter().flatten() {
                println!("cargo:rustc-link-arg=-Wl,-rpath,{dir}");
            }
        }
    }
}

/// Find libpython in the AppImage or the development Python installation.
fn find_linux_libpython() {
    println!("cargo:rerun-if-env-changed=DEP_OPERANDI_PYTHON_LIB_DIR");
    println!("cargo:rerun-if-env-changed=OPERANDI_MILESTONE1_PACKAGE");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux") {
        return;
    }
    if let Ok(dir) = std::env::var("DEP_OPERANDI_PYTHON_LIB_DIR") {
        if std::env::var("OPERANDI_MILESTONE1_PACKAGE").as_deref() == Ok("1") {
            println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/../lib/operandi/python/lib");
        } else {
            println!("cargo:rustc-link-arg=-Wl,-rpath,{dir}");
        }
    }
}

/// Windows gives a program's main thread only 1 MB of stack (Mac and Linux
/// give 8 MB). The app runs on the main thread (the window event loop must
/// live there on the Mac) and its state is big, so debug builds overflowed
/// on the first click. Ask the linker for the same 8 MB everywhere.
fn set_windows_main_stack() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
        Ok("msvc") => println!("cargo:rustc-link-arg-bins=/STACK:8388608"),
        Ok("gnu") => println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608"),
        _ => {}
    }
}

/// The icon Explorer shows for Operandi.exe. The window and taskbar icon
/// is set at run time (main.rs), but the file itself only has one if it
/// carries an icon resource. Needs a Windows host (rc.exe); a build for
/// Windows from another system goes without it.
fn embed_windows_icon() {
    println!("cargo:rerun-if-changed=windows/operandi.rc");
    println!("cargo:rerun-if-changed=windows/operandi.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("windows/operandi.rc", embed_resource::NONE)
            .manifest_required()
            .expect("embedding the Windows program icon (windows/operandi.rc)");
    }
}

/// Runs git without its optional writes: `git status` would otherwise
/// refresh the index, which this script watches, and the next build would
/// compile the whole app again.
fn git(args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn stamp_git_commit() {
    let commit = git(&["rev-parse", "--short", "HEAD"]).filter(|c| !c.is_empty());
    let dirty = commit.is_some()
        && git(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.is_empty());
    let stamp = match commit {
        Some(c) if dirty => format!("{c}+dirty"),
        Some(c) => c,
        None => "unknown".into(),
    };
    println!("cargo:rustc-env=OPERANDI_GIT_COMMIT={stamp}");
    let time = git(&["log", "-1", "--format=%ct", "HEAD"]).unwrap_or_default();
    println!("cargo:rustc-env=OPERANDI_GIT_COMMIT_TIME={time}");
    println!("cargo:rerun-if-env-changed=OPERANDI_DEFAULT_UPDATE_CHANNEL");
    // Re-stamp when HEAD moves, the index changes or this crate's sources
    // change. A worktree's git files are not under ./.git, so ask git where
    // they are. (Edits elsewhere in the workspace can leave "+dirty" stale
    // until the next stamp.)
    let mut watched = vec!["HEAD".to_owned(), "index".to_owned()];
    if let Some(branch) = git(&["symbolic-ref", "-q", "HEAD"]) {
        watched.push(branch);
    }
    for file in watched {
        if let Some(path) = git(&["rev-parse", "--git-path", &file]) {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src");
}

/// Layouts stage 1 (LAY-70/75, UIC-190): every `*.json` file in
/// `assets/layouts` is a shipped layout, built into the app. Adding a
/// built-in layout is adding a file there; no code names them.
fn embed_shipped_layouts() {
    embed_json_folder("assets/layouts", "shipped_layouts.rs");
    // Toolbox forms (layouts stage 3, form/command_form.rs).
    embed_json_folder("assets/forms", "shipped_forms.rs");
    // Palettes (layouts stage 6, palettes.rs).
    embed_json_folder("assets/palettes", "shipped_palettes.rs");
}

/// Lists every `*.json` in `folder` as `(file name, include_str!(...))`
/// pairs in `OUT_DIR/<list>`.
fn embed_json_folder(folder: &str, list: &str) {
    let dir = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join(folder);
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut out = String::from("&[\n");
    for file in &files {
        println!("cargo:rerun-if-changed={}", file.display());
        let name = file.file_name().unwrap().to_string_lossy();
        out.push_str(&format!(
            "    ({name:?}, include_str!({:?})),\n",
            file.display().to_string()
        ));
    }
    out.push(']');
    let target = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join(list);
    std::fs::write(target, out).expect("write the shipped files list");
}

/// The installed sizes per icon and set; `rendered_icons::PIXELS` matches
/// (`installed_files_match_the_table` fails if they drift).
const RENDERED_PIXELS: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 128];

/// Turns assets/rendered-icons/icons.txt ("<slug> <Icon variant>" lines)
/// into `RENDERED` and `FILES` for rendered_icons.rs, embedding each listed
/// icon's PNGs at every size in both outline sets. The icon pictures stay
/// files; only this small index is code.
fn embed_rendered_icons() {
    let dir = std::path::Path::new("assets/rendered-icons");
    let index = dir.join("icons.txt");
    println!("cargo:rerun-if-changed={}", index.display());
    for set in ["dark-outline", "light-outline", "mesh-stack"] {
        println!("cargo:rerun-if-changed={}", dir.join(set).display());
    }
    let text = std::fs::read_to_string(&index).expect("assets/rendered-icons/icons.txt");
    let entries: Vec<(&str, &str)> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let mut words = l.split_whitespace();
            let slug = words.next().unwrap();
            let icon = words
                .next()
                .unwrap_or_else(|| panic!("icons.txt: no Icon for {slug}"));
            (slug, icon)
        })
        .collect();
    let mut out = String::from(
        "/// The icons drawn from studio renders instead of their flat SVGs, with\n/// the slug each was rendered as (`tools/icon-studio/icons/<slug>.opscene`).\n/// The SVG stays as the fallback. Sorted by slug (icons.txt).\npub const RENDERED: &[(Icon, &str)] = &[\n",
    );
    for (slug, icon) in &entries {
        out.push_str(&format!("    (Icon::{icon}, {slug:?}),\n"));
    }
    const LIST_PIXELS: [u32; 2] = [14, 28];
    out.push_str(&format!(
        "];\n#[cfg(test)] const LIST_PIXELS: [u32; 2] = {LIST_PIXELS:?};\n"
    ));
    out.push_str("\nstatic FILES: &[Picture] = &[\n");
    // Keep the index sorted for binary search. Each 32 px entry includes
    // both the 32 pt artwork and the separately composed 16 pt Retina art.
    for set in ["dark-outline", "light-outline", "mesh-stack"] {
        let folder = dir.join(set).canonicalize().expect("rendered icon folder");
        for (slug, _) in &entries {
            let asset = |suffix: &str| folder.join(format!("{slug}-{suffix}.png"));
            if set == "mesh-stack" && !asset("16").exists() {
                continue;
            }
            let mut sizes = RENDERED_PIXELS.to_vec();
            if slug.starts_with("item-list-") || asset("14").exists() {
                sizes.extend(LIST_PIXELS);
                sizes.sort_unstable();
            }
            for px in sizes {
                let retina = if px == 32 {
                    format!("Some(include_bytes!({:?}))", asset("16@2x"))
                } else {
                    "None".into()
                };
                out.push_str(&format!(
                    "    Picture {{ key: ({set:?}, {slug:?}, {px}), png: include_bytes!({:?}), retina: {retina} }},\n",
                    asset(&px.to_string())
                ));
            }
        }
    }
    out.push_str("];\n");
    let path =
        std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("rendered_icons_table.rs");
    std::fs::write(path, out).unwrap();
}

/// The Tips window's tips (tips_window/tip.rs): every `*.json` in
/// `assets/tips` with the picture of the same name, in file name order.
fn embed_tips() {
    let dir =
        std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets/tips");
    println!("cargo:rerun-if-changed={}", dir.display());
    let entries = std::fs::read_dir(&dir).expect("assets/tips");
    let mut texts: Vec<std::path::PathBuf> = entries
        .map(|e| e.expect("assets/tips").path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    texts.sort();
    let mut out = String::from("&[\n");
    for text in &texts {
        let picture = text.with_extension("png");
        assert!(
            picture.exists(),
            "assets/tips: no picture {}",
            picture.display()
        );
        for file in [text, &picture] {
            println!("cargo:rerun-if-changed={}", file.display());
        }
        let id = text.file_stem().unwrap().to_string_lossy();
        out.push_str(&format!(
            "    ({id:?}, include_str!({:?}), include_bytes!({:?})),\n",
            text.display().to_string(),
            picture.display().to_string()
        ));
    }
    out.push(']');
    let target = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("tips.rs");
    std::fs::write(target, out).expect("write the list of tips");
}

/// The lessons in the Tips window (tips_window/lesson.rs): every `*.json` in
/// `assets/lessons`, with the picture of the same name if it has one, in file
/// name order.
fn embed_lessons() {
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let dir = std::path::Path::new(&root).join("assets/lessons");
    println!("cargo:rerun-if-changed={}", dir.display());
    let entries = std::fs::read_dir(&dir).expect("assets/lessons");
    let mut files: Vec<std::path::PathBuf> = entries
        .map(|e| e.expect("assets/lessons").path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    let mut out = String::from("&[\n");
    for file in &files {
        println!("cargo:rerun-if-changed={}", file.display());
        let id = file.file_stem().unwrap().to_string_lossy();
        let path = file.display().to_string();
        let picture = file.with_extension("png");
        let picture = if picture.exists() {
            println!("cargo:rerun-if-changed={}", picture.display());
            format!("Some(include_bytes!({:?}))", picture.display().to_string())
        } else {
            "None".into()
        };
        out.push_str(&format!(
            "    ({id:?}, include_str!({path:?}), {picture}),\n"
        ));
    }
    out.push(']');
    let target = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("lessons.rs");
    std::fs::write(target, out).expect("write the list of lessons");
}

/// What the F1 card says (tools/help_card.rs): of every User Guide page with
/// help ids, its title, its first paragraph as plain words, and the ids.
fn embed_guide_words() {
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let guide = std::path::Path::new(&root).join("../../docs/guide/src");
    println!("cargo:rerun-if-changed={}", guide.display());
    let mut out = String::from("&[\n");
    for page in guide_pages(&guide) {
        let text = std::fs::read_to_string(&page).expect("a guide page");
        if let Some((title, words, ids)) = guide_words(&text) {
            out.push_str(&format!("    ({title:?}, {words:?}, &{ids:?}),\n"));
        }
    }
    out.push(']');
    let target = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("guide_words.rs");
    // A page's later parts don't change this, and then nothing recompiles.
    if std::fs::read_to_string(&target).ok().as_ref() != Some(&out) {
        std::fs::write(target, out).expect("write the guide's words");
    }
}

fn guide_pages(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    let pages = paths.into_iter().flat_map(|path| {
        if path.is_dir() {
            guide_pages(&path)
        } else if path.extension().is_some_and(|x| x == "md") {
            vec![path]
        } else {
            Vec::new()
        }
    });
    pages.collect()
}

fn guide_words(page: &str) -> Option<(String, String, Vec<String>)> {
    let (_, ids) = page.lines().next()?.split_once("help-ids:")?;
    let ids = ids
        .split([';', '>'])
        .next()?
        .trim_end_matches('-')
        .split(',');
    let ids: Vec<String> = ids
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
        .collect();
    let (title, body) = page.split_once("\n# ")?.1.split_once('\n')?;
    // The first paragraph: not a list, table, picture, note or heading.
    let starts = |c: char| c.is_alphanumeric() || "*[\"`".contains(c);
    let words = body.split("\n\n").map(str::trim).find(|part| {
        let list =
            part.starts_with("* ") || part.split_once(". ").is_some_and(|(n, _)| is_number(n));
        part.starts_with(starts) && !list && !part.starts_with("```")
    })?;
    if ids.is_empty() {
        return None;
    }
    Some((plain(title), plain(words), ids))
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

/// Markdown without its marks, on one line.
fn plain(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '*' | '`' | '[' => {}
            ']' => {
                if let Some(link) = rest.strip_prefix('(') {
                    rest = link.split_once(')').map_or("", |(_, after)| after);
                }
            }
            _ => out.push(c),
        }
    }
    out.trim().to_owned()
}
