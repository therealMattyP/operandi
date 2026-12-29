//! Render and application phrases (one section of `COMMANDS`, in table order).
use super::*;

pub(super) const COMMANDS: &[Entry] = &[
    // ---------------------------------------------------------- render
    script("render", Render, "Renders the scene (or brings the Render window forward).").ui().side_effect(),
    action("Render Selected", Render, "Renders only the selected meshes and Instancers' copies, hidden ones too. The lights and the environment stay.")
        .operandi().ui().side_effect(),
    action("Render Visible", Render, "Renders the visible meshes whatever is selected, as Render does.")
        .operandi().ui().side_effect(),
    action("Load Image", Shading, "Opens the file panel and adds the picture you pick to the scene's images, without putting it on a layer.")
        .operandi().ui(),
    action("Open Render Window", Render, "Opens the Render window.")
        .operandi().ui(),
    action("Preview", Render, "Opens Preview.")
        .operandi().ui(),
    // Render outputs group D (RO-Q27): one Light Path Expressions output per light.
    script(crate::per_light_outputs::NAME, Render, "Add Per-Light Render Outputs: one Light Path Expressions output per renderable light (C.*L'<label>'); a light with no LPE Label gets its name as its label. One undo step.")
        .operandi()
        .undo()
        .on_editor(
            "Add one Light Path Expressions Render Output per renderable light, skipping lights that already have one.",
            &[],
            crate::per_light_outputs::run,
        ),
    // Scripts and kits add Render Outputs (add_output.rs).
    script(crate::render::add_output::NAME, Render, "Adds a Render Output of type effect (as the Shader Tree names it: Depth, Shading Normal, Segment ID ...) on top of the Shader Tree, as Add Layer > Render Output does. One undo step.")
        .operandi()
        .undo()
        .on_editor(
            "Add a Render Output of type effect (its Shader Tree name, e.g. Depth or Shading Normal) on top of the Shader Tree.",
            &[jreq("effect", "string", "The output's type, as the Shader Tree names it.")],
            crate::render::add_output::run,
        )
        .args(&[arg("effect", TEXT, N)])
        .example("operandi.render.addOutput effect:Depth"),
    // Renderer kits (render_renderer.rs, docs/guide/src/kits/renderers.md).
    script(crate::render_renderer::RENDERER, Render, "Sets the Render item's Renderer (name:cycles or name:<kit id>.<renderer>, one undo step), or reads it (name:?). A renderer from a kit that isn't on is kept, and Render then says so.")
        .operandi()
        .undo()
        .on_editor(
            "Set the scene's renderer to name (cycles, or a kit renderer's full id <kit>.<name>); name ? reads it.",
            &[jreq("name", "string", "The renderer id, or ? to read it.")],
            crate::render_renderer::run,
        )
        .args(&[arg("name", TEXT, N)])
        .example("operandi.render.renderer name:cycles"),
    script(crate::render_renderer::RENDERERS, Render, "Lists the renderers the Renderer choice offers as JSON: id, label, kit, available on this computer, missing, outputs.")
        .operandi()
        .query()
        .quiet()
        .on_editor(
            "List the renderers as JSON: id, label, kit, available, missing, outputs.",
            &[],
            crate::render_renderer::run,
        )
        .example("operandi.render.renderers"),
    script(crate::render_renderer::SETTING, Render, "Sets one of the scene renderer's own settings (key:<setting key> value:<value>, one undo step), the rows a kit renderer declares under the Renderer choice; without value: lists them as JSON (key, label, type, default, value), or reads key:'s value.")
        .operandi()
        .undo()
        .on_editor(
            "Set one of the scene's kit renderer's own settings: key is the setting's key, value its new value (true/false, a number or text, as the setting takes). Without value, list the settings as JSON or read key's value.",
            &[
                jopt("key", "string", "The setting's key (from the list)."),
                jopt("value", "string", "The new value; leave out to read."),
            ],
            crate::render_renderer::run,
        )
        .args(&[opt("key", TEXT, N, None), opt("value", TEXT, N, None)])
        .example("operandi.render.rendererSetting"),
    script(crate::render_renderer::SNAPSHOT, Render, "Writes the render snapshot (ORS) the scene's renderer would read for the current frame (or frame:) into a folder, without rendering; for kit authors (docs/guide/src/kits/ors.md). Needs a render camera.")
        .operandi()
        .query()
        .quiet()
        .on_editor(
            "Write the render snapshot (scene.json, scene.bin, materials/) for the current frame or frame into the folder path, without rendering. Needs a render camera.",
            &[
                jreq("path", "string", "The folder to write (made if needed)."),
                jopt("frame", "number", "The frame (default the current one)."),
            ],
            crate::render_renderer::run,
        )
        .args(&[arg("path", ArgType::Path, N), opt("frame", INT, N, None)])
        .example("operandi.render.snapshot path:/nonexistent/snapshot"),
    // ---------------------------------------------------------- application
    action("Preferences", Preferences, "Opens Preferences.")
        .operandi().ui(),
    action("Reset Preferences", Preferences, "Asks to reset every preference.")
        .operandi().ui(),
];
