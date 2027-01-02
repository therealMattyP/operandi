# `typeop/`: Rich Text and Text Modifier (core)

TypeOp Rich Text is a Mesh Stack op for formatted text (a Markdown subset,
TypeOp JSON or a `.docx` file) laid out with real shaping, hyphenation and
effects. Text Modifier moves letters of a text op. Ported from the TypeOp
kit.

## Start here

- `typeop_op.rs`: the Rich Text op (`typeop.richtext.item`).
- `typeop_document.rs`: paragraphs of styled runs, from Markdown or JSON.
  `typeop_docx.rs` reads Word files; `typeop_markup.rs` is the editor's
  format buttons.
- `typeop_layout.rs`: shaping with rustybuzz, wrapping, alignment.
- `typeop_hyphen.rs` (+ `hyphenation/*.dic`): hyphenation patterns.
- `typeop_tessellate.rs`: glyph outlines into polygons with holes, as
  triangles or (Quads) through `geometry/quad_fill.rs`.
- `typeop_effect.rs`: the built-in effector and Text Modifier.
- `typeop_fonts.rs` (+ `fonts/`): the DejaVu Sans faces it ships.

## Testing

`tests/typeop_rich_text.rs`.

## Gotchas

- Glyph holes are filled as ordinary polygons (no keyholes).
- Bundled fonts and dictionaries carry their own licences; record changes
  in [DEPENDENCIES.md](../../../../docs/DEPENDENCIES.md).

## See also

User guide `modeling/rich-text.md`.
