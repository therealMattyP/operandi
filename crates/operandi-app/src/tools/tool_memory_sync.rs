//! Tool memory across restarts and documents (spec tool-memory-2026-12-14,
//! GitHub #1424).
//!
//! The editor keeps what every tool finished with
//! (`operandi_core::tool_memory`). This file keeps it per user, not per
//! scene:
//!
//! - **Launch** reads `tool-memory.json` from the data folder (TLM-02).
//! - **Every document** gets the same memory: opening, importing,
//!   recovering or starting a scene makes a new editor, and
//!   [`Operandi::keep_tool_memory`] hands it the memory (TLM-07, TLM-14).
//! - **Once a frame** a changed memory is taken as the user's, and written
//!   when no tool is open (a drag would otherwise write every frame), and
//!   again at quit (TLM-08: Operandi writes sooner than at quit, so a crash
//!   loses little).
//! - **Reset All Tool Settings** (Preferences > Defaults > Tool Settings,
//!   TLM-15, Jason OK 2026-12-14) forgets all of it.
use crate::*;
use operandi_core::tool_memory::ToolMemory;

/// The file's name in the data folder, for tests; `AppPaths::tool_memory`
/// names it (and `tool_memory_sync_tests` checks the two agree).
#[cfg(test)]
pub(crate) const FILE: &str = "tool-memory.json";

/// A larger file is not read (it was not written by Operandi).
const MAX_FILE_BYTES: u64 = 32 << 20;

/// The user's tool memory as the app last saw it.
#[derive(Default)]
pub(crate) struct ToolMemoryState {
    /// `None` until the first frame (or launch) takes the editor's.
    memory: Option<ToolMemory>,
    /// Changed since it was last written.
    dirty: bool,
}

/// Memory read from `path`; a missing or unreadable file is no memory.
pub(crate) fn load(path: &std::path::Path) -> ToolMemory {
    std::fs::metadata(path)
        .ok()
        .filter(|m| m.len() <= MAX_FILE_BYTES)
        .and_then(|_| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .map_or_else(ToolMemory::fresh, |json| ToolMemory::from_json(&json))
}

/// Writes `memory` to `path` (whole file, through a temporary one).
pub(crate) fn save(memory: &ToolMemory, path: &std::path::Path) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(&memory.to_json()).map_err(std::io::Error::other)?;
    let temp = path.with_extension(format!("json.tmp-{}", std::process::id()));
    crate::resource_write::write_bytes(path, &temp, &bytes)
}

impl Operandi {
    /// Launch: the memory the last session left (TLM-02).
    pub(crate) fn load_tool_memory(&mut self) {
        let memory = load(&self.environment.paths().tool_memory());
        memory.put(&mut self.editor);
        self.tool_memory = ToolMemoryState {
            memory: Some(memory),
            dirty: false,
        };
    }

    /// After the editor was replaced by a new document's: give it the
    /// user's memory (TLM-07, TLM-14).
    pub(crate) fn keep_tool_memory(&mut self) {
        if let Some(memory) = &self.tool_memory.memory {
            memory.put(&mut self.editor);
        }
    }

    /// Once a frame: take a changed memory as the user's, and write it
    /// when no tool is open.
    pub(crate) fn sync_tool_memory(&mut self) {
        // What a lesson sets isn't how the user works.
        if self.in_practice_scene() {
            return;
        }
        match &self.tool_memory.memory {
            Some(memory) if memory.matches(&self.editor) => {}
            // A new document's editor that nobody gave the memory to
            // (a path `keep_tool_memory` misses): give it now.
            Some(memory) if ToolMemory::is_untouched(&self.editor) => {
                memory.put(&mut self.editor);
            }
            had => {
                // The first frame only takes what the editor started with.
                let changed = had.is_some();
                self.tool_memory.memory = Some(ToolMemory::of(&self.editor));
                self.tool_memory.dirty |= changed;
            }
        }
        if self.tool_memory.dirty && !self.editor.session.has_active_task() {
            self.save_tool_memory();
        }
    }

    /// Writes the memory now if it changed (each sync, and at quit).
    pub(crate) fn save_tool_memory(&mut self) {
        if !self.tool_memory.dirty {
            return;
        }
        let Some(memory) = &self.tool_memory.memory else {
            return;
        };
        self.tool_memory.dirty = false;
        if let Err(error) = save(memory, &self.environment.paths().tool_memory()) {
            self.status = format!("Could not keep the tools' settings: {error}");
        }
    }

    /// Preferences > Defaults > Tool Settings > Reset All Tool Settings
    /// (TLM-15): every tool starts from its factory values again. An open
    /// tool keeps its values until it is dropped.
    pub(crate) fn reset_all_tool_settings(&mut self) {
        let fresh = ToolMemory::reset(&self.editor);
        fresh.put(&mut self.editor);
        self.tool_memory.memory = Some(fresh);
        self.tool_memory.dirty = true;
        self.save_tool_memory();
        self.status = "Every tool starts from its factory settings again".into();
    }

    /// Whether any tool remembers something (the reset button is greyed
    /// otherwise, UIC-117).
    pub(crate) fn tools_remember_anything(&self) -> bool {
        !ToolMemory::reset(&self.editor).matches(&self.editor)
    }
}
