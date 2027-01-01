//! Kits: list, install, turn on and off (one section of `COMMANDS`, in
//! table order). Operandi-only: the map has no commands for kits.
//! docs/KITS.md says what a kit is.
use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    script("operandi.kit.list", Files, "Lists the kits in the Kits folder: id, version, on or off, and what each adds or why it can't load. Not undoable.")
        .operandi()
        .ui(),
    script("operandi.kit.install", Files, "Installs the kit in a .opkit package, .zip or kit folder (path:) into the Kits folder, left off; replace:true installs over the same kit. With no path it asks for a package and shows what the kit adds first (Install Kit…). Not undoable.")
        .operandi()
        .args(&[opt("path", ArgType::Path, N, None), opt("replace", BOOL, N, Some("false"))])
        .example("operandi.kit.install path:/nonexistent/off_import-1.0.0.zip")
        .side_effect(),
    script("operandi.kit.get", Files, "Checks an enabled renderer kit for a newer release with check:true, or downloads the offered update for confirmation with update:true. With neither, gets a catalogue kit (such as arnold). Only catalogue installs allow install:true to turn it on without asking. Checks SHA-256. Not undoable.")
        .operandi()
        .args(&[arg("id", TEXT, N), opt("install", BOOL, N, Some("false")), opt("check", BOOL, N, Some("false")), opt("update", BOOL, N, Some("false"))])
        .example("operandi.kit.get id:arnold")
        .side_effect(),
    script("operandi.kit.libraryFolder", Files, "Sets the folder of a library a renderer kit needs you to install yourself (pref:, such as arnold_folder for Arnold): path:<folder>, or auto:true to find it in the usual install places again. With neither it asks for the folder. Saved in Preferences > Rendering; the kits load again. Not undoable.")
        .operandi()
        .args(&[arg("pref", TEXT, N), opt("path", ArgType::Path, N, None), opt("auto", BOOL, N, Some("false"))])
        .example("operandi.kit.libraryFolder pref:arnold_folder auto:true")
        .side_effect(),
    script("operandi.kit.enable", Files, "Turns a kit on (id:). A kit can run programs on this computer: only turn on kits you trust. Its file types join File > Import. Not undoable.")
        .operandi()
        .args(&[arg("id", TEXT, N)])
        .example("operandi.kit.enable id:off_import")
        .side_effect(),
    script("operandi.kit.tool", Files, "Starts or drops a running kit's viewport tool.")
        .operandi()
        .args(&[arg("id", TEXT, N)])
        .example("operandi.kit.tool id:loom_worker")
        .ui(),
    script("operandi.kit.itemDraw", Files, "Asks a running kit for a kit item's own drawing now (item:<id>) and returns it as JSON, checked as the viewport checks it: valid, its bytes and the draw list, or why it is refused. For tests and agents; the viewport doesn't change.")
        .operandi()
        .args(&[arg("item", INT, N)])
        .example("operandi.kit.itemDraw item:12")
        .query()
        .quiet(),
    script("operandi.kit.itemRedraw", Files, "Asks a running kit for a kit item's own drawing again (item:<id>), for a change Operandi can't see, such as a result the kit finished working out. The scene doesn't change. Not undoable.")
        .operandi()
        .args(&[arg("item", INT, N)])
        .example("operandi.kit.itemRedraw item:12")
        .ui()
        .quiet(),
    script("operandi.kit.surfaces", Files, "Lets a kit (id:) draw its ray marched surfaces again (on:true) after a graphics driver reset kept them off, or keeps them off (on:false). Its items show their boxes while off. Saved; not undoable.")
        .operandi()
        .args(&[arg("id", TEXT, N), opt("on", BOOL, N, Some("true"))])
        .example("operandi.kit.surfaces id:sdf_kit on:true")
        .side_effect(),
    script("operandi.kit.disable", Files, "Turns a kit off (id:): its file types leave File > Import; scenes that used it still open. Not undoable.")
        .operandi()
        .args(&[arg("id", TEXT, N)])
        .example("operandi.kit.disable id:off_import")
        .side_effect(),
    script("operandi.kit.showInInterface", Files, "Shows or hides what a kit that is on (id:) adds to Operandi's own panels and menus: its menu entries, toolbox tabs, pie entries and keys. show:false keeps the kit on, and its commands, panels and Kits menu work as before. Not undoable.")
        .operandi()
        .args(&[arg("id", TEXT, N), opt("show", BOOL, N, Some("true"))])
        .example("operandi.kit.showInInterface id:command_macro show:false")
        .side_effect(),
    script("operandi.kit.keyOn", Files, "Turns the key a kit (id:) brings for a command line (command:) on or off (on:false). The Input Map lists every kit's keys. Not undoable.")
        .operandi()
        .args(&[arg("id", TEXT, N), arg("command", TEXT, N), opt("on", BOOL, N, Some("true"))])
        .example("operandi.kit.keyOn id:command_macro command:command_macro.pair on:false")
        .side_effect(),
    script("operandi.kit.reload", Files, "Reads the Kits folder again, after adding or changing a kit by hand. Not undoable.")
        .operandi()
        .side_effect(),
    script("operandi.kit.check", Files, "Reads a kit written for the reference app (path: folder or .zip) without running anything and reports each part: works, partly, not yet (with the step) or never, where it came from, and the command names it uses that Operandi doesn't have. format:json gives the same report as JSON.")
        .on_editor(
            "Port report of a reference-style kit (folder or .zip with an index.cfg), read without running anything: parts with status works/partly/not yet/never, count, files and step, and the commands it uses, known and unknown. Text by default; format json for {kit, name, version, platform_ok, parts, notes, commands}.",
            &[
                jreq("path", "string", "The kit folder or .zip."),
                jopt("format", "string", "\"text\" (default) or \"json\"."),
            ],
            crate::kit_reference::run,
        )
        .args(&[
            arg("path", ArgType::Path, N),
            opt("format", ArgType::Choice(&["text", "json"]), N, Some("text")),
        ])
        .query()
        .quiet()
        .operandi()
        .example("operandi.kit.check path:/nonexistent/reference_kit"),
    script("operandi.kit.remove", Files, "Removes a kit (id:): turns it off, deletes its folder from the Kits folder and forgets it in kits.toml and what it kept; keepSettings:true keeps its settings for a later install. Not undoable.")
        .operandi()
        .args(&[arg("id", TEXT, N), opt("keepSettings", BOOL, N, Some("false"))])
        .example("operandi.kit.remove id:off_import")
        .side_effect(),
    script("operandi.kit.manager", Files, "Shows or hides the Kit Manager window (System > Kits…): every kit, on or off, what it adds, Install, Remove, Reload.")
        .operandi()
        .ui(),
    script("operandi.kit.panelSet", Files, "Sets a value of a kit's panel (panel:<kit>.<panel> key: value:); key:status sets its status line.")
        .operandi()
        .args(&[arg("panel", TEXT, N), arg("key", TEXT, N), opt("value", TEXT, N, Some(""))])
        .example("operandi.kit.panelSet panel:command_macro.pair key:status value:Done")
        .quiet(),
    script("operandi.kit.panelGet", Files, "Reads a kit panel's values as JSON (panel:<kit>.<panel>, key: for one value; status is its status line).")
        .on_editor(
            "Read a kit panel's values (docs/KITS.md, [[panel]]): with key, that value as JSON; without, every value and the status.",
            &[jreq("panel", "string", "The panel, <kit id>.<panel id>."), jopt("key", "string", "One value's key, or status.")],
            crate::kit_panel::run,
        )
        .args(&[arg("panel", TEXT, N), opt("key", TEXT, N, None)])
        .query()
        .quiet()
        .operandi()
        .example("operandi.kit.panelGet panel:command_macro.pair key:status"),
    script("operandi.kit.openFolder", Files, "Shows the Kits folder in the file browser (making it if needed). Not undoable.")
        .operandi()
        .ui(),
];
