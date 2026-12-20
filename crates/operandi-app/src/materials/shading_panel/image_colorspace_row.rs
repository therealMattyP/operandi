//! An Image Map's Colorspace row (RP-02, spec render-prefs-2026-12-16),
//! under its Image: how renders read the image, for every layer showing
//! it (operandi-core `image_colorspace.rs`).
use eframe::egui::Ui;
use operandi_core::backdrop::ImageColorspace;
use operandi_core::shader_tree::NodeId;

/// Each choice's tooltip.
fn hint(c: ImageColorspace) -> &'static str {
    match c {
        ImageColorspace::Default => {
            "By what the image is plugged into: colour effects read it as sRGB (EXR, HDR \
             and PFM as linear), number effects (roughness, bump, normal...) as plain numbers"
        }
        ImageColorspace::Srgb => "sRGB-encoded colour, decoded to linear, wherever it is used",
        ImageColorspace::Linear => "Linear colour, read as it is, wherever it is used",
        ImageColorspace::Raw => {
            "Plain numbers with no colour conversion, wherever it is used (data maps)"
        }
    }
}

impl crate::Operandi {
    /// The Colorspace row of Image Map layer `layer` showing `image`;
    /// nothing while it shows no image.
    pub(super) fn image_colorspace_row(&mut self, ui: &mut Ui, layer: NodeId, image: Option<u64>) {
        let Some(now) = image
            .and_then(|id| self.editor.scene.images.iter().find(|i| i.id == id))
            .map(|i| i.colorspace)
        else {
            return;
        };
        let mut picked = None;
        crate::option_row::field_row(ui, "Colorspace", |ui| {
            // UIC-88 / UIC-113: in panels every multiple choice is a dropdown.
            crate::controls::dropdown::ComboBox::from_id_salt("shader-image-colorspace")
                .selected_text(now.label())
                .show_ui(ui, |ui| {
                    for c in ImageColorspace::ALL {
                        if ui
                            .selectable_label(c == now, c.label())
                            .on_hover_text(hint(c))
                            .clicked()
                        {
                            picked = Some(c);
                        }
                    }
                })
                .response
                .on_hover_text(
                    "How renders read this image, for every layer that shows it. \
                     The viewport draws it as before.",
                );
        });
        if let Some(c) = picked
            && c != now
        {
            // UIC-165: a shader layer value, through the general setter.
            self.execute(&format!(
                "item.channel layer:{layer} name:{} value:{}",
                ImageColorspace::CHANNEL,
                c.word()
            ));
        }
    }
}
