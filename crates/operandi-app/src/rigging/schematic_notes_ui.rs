//! Notes on the rig Schematic (node graph 1.8, NG-135b, NG-184c): the
//! page's notes drawn as `Display::Note` boxes under the wires, **Add
//! Note** in the background's right-click menu, the text typed in place,
//! and moves and resizes saved by `operandi.graph.noteSet`. Every change
//! is one undo step, layout only.

use eframe::egui::{self, Color32, Id, Pos2, Rect, Ui, pos2, vec2};

use crate::Operandi;
use crate::node_canvas::model::{BoxId, BoxLook, CanvasBox, CanvasModel, Display};
use crate::node_canvas::view::Transform;
use operandi_core::rigging::schematic_notes::{self, NOTE_MIN, NOTE_SIZE, Note};
use operandi_core::schematic_pages::PageId;

/// How much of the text colour a note's fill takes over the panel's
/// background: enough to read as a sticky note, muted under the nodes
/// (NG-135b; provisional).
const NOTE_TINT: f32 = 0.08;
/// A note's outline: this much of the text colour.
const NOTE_OUTLINE: f32 = 0.25;

/// A note's text being typed in place.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NoteEdit {
    pub id: u64,
    pub text: String,
    /// Its text as it was, to skip a step that changes nothing.
    pub before: String,
    /// Asks for the keyboard on the first frame.
    pub focus: bool,
}

/// The notes on saved page `page`.
fn page_notes(scene: &operandi_core::Scene, page: PageId) -> &[Note] {
    let PageId::Saved(ws) = page else {
        return &[];
    };
    scene
        .animation
        .rig
        .workspaces
        .iter()
        .find(|w| w.id == ws)
        .map_or(&[], |w| &w.notes)
}

/// A note's box: movable, resizable, under the nodes.
fn note_box(n: &Note, ui: &Ui, selected: bool, editing: bool) -> CanvasBox {
    let v = ui.visuals();
    let text = v.text_color();
    let fill = v.extreme_bg_color.lerp_to_gamma(text, NOTE_TINT);
    CanvasBox {
        id: BoxId::new(schematic_notes::note_key(n.id)),
        rect: [n.x, n.y, n.w, n.h],
        // While it's typed in, the field draws the text.
        title: if editing {
            String::new()
        } else {
            n.text.clone()
        },
        look: BoxLook {
            fill,
            outline: fill.lerp_to_gamma(text, NOTE_OUTLINE),
            text: v.weak_text_color(),
            ..Default::default()
        },
        selected,
        movable: true,
        display: Display::Note,
        resize_min: Some(NOTE_MIN),
        ..Default::default()
    }
}

impl Operandi {
    /// Puts the page's notes first in `model`, so nodes are hit and drawn
    /// over them.
    pub(super) fn schematic_note_boxes(&self, ui: &Ui, page: PageId, model: &mut CanvasModel) {
        let editing = self.schematic.note_edit.as_ref().map(|e| e.id);
        let notes: Vec<CanvasBox> = page_notes(&self.editor.scene, page)
            .iter()
            .map(|n| {
                let key = schematic_notes::note_key(n.id);
                let selected = self.schematic.selected_nodes.contains(&key);
                note_box(n, ui, selected, editing == Some(n.id))
            })
            .collect();
        if !notes.is_empty() {
            model.boxes.splice(0..0, notes);
        }
    }

    /// **Add Note** in the background's menu on a saved page: a note at
    /// `at` (page units), whose text is typed straight away. Returns
    /// whether it was clicked.
    pub(super) fn schematic_note_menu(
        &mut self,
        ui: &mut Ui,
        (ws, at): (u64, Pos2),
        lines: &mut Vec<String>,
    ) -> bool {
        let clicked = ui
            .button("Add Note")
            .on_hover_text(
                "A note: free text on the page, layout only (NG-184c)\noperandi.graph.noteAdd",
            )
            .clicked();
        if clicked {
            // The id the note will get: the scene's next one.
            self.schematic.note_new = Some(self.editor.scene.next_id);
            lines.push(format!(
                "operandi.graph.noteAdd workspace:{ws} at:{}/{} size:{}/{}",
                at.x.round(),
                at.y.round(),
                NOTE_SIZE[0],
                NOTE_SIZE[1]
            ));
        }
        clicked
    }

    /// A double-click on a note types its text in place (NG-184c).
    pub(super) fn schematic_note_edit_start(&mut self, node: Option<&BoxId>) -> bool {
        let Some(id) = node.and_then(|b| schematic_notes::parse_key(&b.0)) else {
            return false;
        };
        let Some((_, n)) = schematic_notes::find(&self.editor.scene, id) else {
            return false;
        };
        self.schematic.note_edit = Some(NoteEdit {
            id,
            text: n.text.clone(),
            before: n.text.clone(),
            focus: true,
        });
        true
    }

    /// Moved notes leave `places` and save by their own command.
    pub(super) fn schematic_note_moves(
        places: &mut Vec<(String, [f32; 2])>,
        lines: &mut Vec<String>,
    ) {
        places.retain(|(key, at)| {
            let Some(id) = schematic_notes::parse_key(key) else {
                return true;
            };
            lines.push(format!(
                "operandi.graph.noteSet note:{id} at:{}/{}",
                at[0].round(),
                at[1].round()
            ));
            false
        });
    }

    /// A note's corner was let go at `size`.
    pub(super) fn schematic_note_resized(
        key: &str,
        size: [f32; 2],
        lines: &mut Vec<String>,
    ) -> bool {
        let Some(id) = schematic_notes::parse_key(key) else {
            return false;
        };
        lines.push(format!(
            "operandi.graph.noteSet note:{id} size:{}/{}",
            size[0].round(),
            size[1].round()
        ));
        true
    }

    /// The note being typed in: a text field over it. A click elsewhere
    /// keeps the text (one undo step), Esc puts it back.
    pub(super) fn schematic_note_editor(&mut self, ui: &Ui, t: Transform, lines: &mut Vec<String>) {
        if let Some(id) = self.schematic.note_new.take()
            && self.schematic.note_edit.is_none()
        {
            // The note Add Note made last frame.
            let node = BoxId::new(schematic_notes::note_key(id));
            self.schematic_note_edit_start(Some(&node));
        }
        let Some(mut edit) = self.schematic.note_edit.take() else {
            return;
        };
        let Some((_, n)) = schematic_notes::find(&self.editor.scene, edit.id) else {
            return;
        };
        let page = Rect::from_min_size(pos2(n.x, n.y), vec2(n.w, n.h));
        let r = t.rect_to_screen(page).shrink(2.);
        let size = (14. * t.zoom).clamp(8., 28.);
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let mut done = false;
        egui::Area::new(Id::new(("schematic-note-edit", edit.id)))
            .fixed_pos(r.min)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                let field = egui::TextEdit::multiline(&mut edit.text)
                    .font(egui::FontId::proportional(size))
                    .frame(false)
                    .background_color(Color32::TRANSPARENT)
                    .desired_width(r.width())
                    .min_size(r.size());
                let out = ui.add_sized(r.size(), field);
                crate::controls::numeric_tab::register(ui, &out, Some(edit.text.as_str()));
                if std::mem::take(&mut edit.focus) {
                    out.request_focus();
                }
                done = out.lost_focus();
            });
        if !done {
            self.schematic.note_edit = Some(edit);
            return;
        }
        if !escape && edit.text != edit.before {
            lines.push(format!(
                "operandi.graph.noteSet note:{} text:\"{}\"",
                edit.id,
                schematic_notes::escape(&edit.text)
            ));
        }
    }
}
