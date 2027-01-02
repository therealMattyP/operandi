<!-- help-ids: typeop.richtext.item, typeop.modifier.item, Rich Text, Text Modifier ; template: tool ; since: 0.1.2 -->
# Rich Text

**Rich Text** is a [Mesh Stack](../panels/mesh-stack-tool-steps.md) step
that sets formatted text as letter polygons: several fonts, sizes and
materials in one text, wrapped and aligned in a frame, flat, solid, as
outlines or as one point per letter. It stays editable: change the text
or any value later and the letters are set again. A **Text Modifier**
step above it, or Rich Text's own **Effector**, moves letters, words or
lines, by time or by a falloff, for animated text.

## How to use

1. Select a mesh in the **Items list** and open its **Mesh Stack**.
2. Pick **Add Operator > Create > TypeOp > Rich Text**. The sample text
   appears.
3. Click **Edit Text…** under **Text** (or double-click the Text row) to
   open the text in its editor window, and type. Plain words work; for
   formatting, write:
   - `**bold**`, `*italic*`, `***bold italic***`;
   - `#`, `##` or `###` at the start of a paragraph for a heading (2, 1.5
     or 1.25 times **Size**, in the bold font);
   - `{mat:Gold}these words{/mat}` to give words their own material;
   - an empty line to start a new paragraph.
4. Click **Apply** (Ctrl+Enter) to set the letters. Each Apply is one
   undo step.
5. Set **Size** (the height of a capital letter), and **Frame Width** to
   wrap the text at that width.

## The text editor window

The window shows the whole text, every line, in a field you can make as
big as you like. Its buttons write the formatting marks for you:

- **B** (Ctrl+B) and **I** (Ctrl+I) make the selected words bold or
  italic; press again to take it off.
- The style list makes the line under the cursor **Body**, **Heading 1**,
  **Heading 2** or **Heading 3**.
- **Material** gives the selected words the material named beside it.

What you type changes nothing in the scene until you click **Apply** or
press Ctrl+Enter, or close the window. Turn on **Live** to apply on its own
whenever you stop typing for a moment. **Revert** (Esc) goes back to the
text the step has now. The formatting buttons are off for a JSON
document, which carries its own formatting.

The step also shows in the **Items list**, under its mesh, and a small
gear on the mesh's row says the mesh has steps. Click the step's row to
see its values in **Properties**.

A text that starts with `{` is read as a TypeOp JSON document: paragraphs
of runs, each with its own `text`, `font`, `size` or `sizeFactor`,
`tracking`, `baselineShift` and `material`, and per paragraph `align`,
`lineSpacing`, `spaceAfter` and an optional `transform` (16 numbers, a
4×4 matrix row by row) that places that paragraph on its own, for labels.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Source** | **Text** uses the **Text** value; **File** reads a `.md`, `.txt` or `.json` file, or a Word `.docx` (paragraphs, alignment, bold, italic, sizes and fonts). | Text |
| **Text File** | The file **File** reads. Change **Reload File** after you edit the file. | empty |
| **Font**, **Bold Font**, **Italic Font**, **Bold Italic Font** | The four fonts the formatting picks from, chosen from a list of the fonts on your computer; type in the list to filter it. **(default)** uses DejaVu Sans. Scripts can also set a font file path, or `path::N` for face N of a collection. An unknown name falls back with a note that suggests close names. | (default) |
| **Size** | Capital height. | 0.1 m |
| **Frame Width** | Wraps lines at this width; 0 doesn't wrap. | 0 m |
| **Alignment** | **Left**, **Center**, **Right** or **Justify** (spreads each line but the last to the frame). | Left |
| **Line Spacing** | Baseline to baseline, in multiples of the line's size. | 1.6 |
| **Tracking** | Extra space after each letter, in fractions of the size. | 0 |
| **Ligatures** | Uses the font's ligatures (fi, fl ...). A ligature counts as one letter. | On |
| **Hyphenate** | A word that doesn't fit at the end of a line breaks at a hyphenation point, with a hyphen, instead of moving whole to the next line. Needs a **Frame Width**. | Off |
| **Hyphenation Language** | `de_DE`, `en_US`, `fr`, `es` or `it_IT` (a code naming only the language, such as `de` or `de_CH`, takes that language), or the path of a `hyph_*.dic` file from LibreOffice for other languages. | de_DE |
| **Frame Height**, **Next Frame X/Y** | Lines below Frame Height flow into a next frame, offset by Next Frame X and Y. | 0 m |
| **Resolution** | How finely curves in the letters are followed. | 1 |
| **Variable Font**, **Weight**, **Width** | For a variable font (Lora ships with Operandi; type `Lora` as the font), draws the letters at this weight (400 regular, 700 bold) and width (100 % normal). The letters stay where they are. A font without a weight axis says so in a note. | Off, 400, 100 |
| **Effector Weight** | Added to Weight times each letter's effector activation, so a falloff or a type-on makes letters bolder one by one. | 0 |
| **Weight Step** | Weights are rounded to this step; each step is drawn once and reused. | 25 |
| **Output** | **Faces** (flat letters facing +Z), **Solid** (front, back and walls, **Depth** thick), **Curves** (the letters' outlines) or **Points** (one point per letter). | Faces |
| **Quads** | For **Faces** and **Solid**: fills the letters with four-sided polygons only, as few as it can. The walls of a solid use the same points as its front and back. Off, letters are filled with triangles. | Off |
| **Write Weight Maps** | Adds the maps below, one value per letter, so deformers move letters whole. | On |
| **Write Selection Sets** | Adds a polygon set per letter, word and line (`TypeChar_0007`, `TypeWord_002`, `TypeLine_000`). | On |
| **Rim Selection Set** | With Solid, puts the walls in `TypeOp_Rim`. | On |
| **Use Block Transforms**, **Block Rotation** | Whether a JSON paragraph's `transform` is used, and whether its rotation is kept (**Off**), replaced (**Fixed**), added to (**Offset**) or levelled (**Upright**). The position always stays. | On, Off |
| **Placeholder When Empty** | An empty text shows the sample text. Off: it adds nothing. | On |
| **Curve**, **Curve Offset**, **Curve Index**, **Curve per Line** | Sets the text along a curve of another mesh item, starting Curve Offset along it; each letter keeps its shape and turns with the curve. Curve per Line puts line *n* on curve Index + *n*. | none |

The weight maps: `TypeOp_CharOrder`, `TypeOp_WordIndex` and
`TypeOp_LineIndex` run from 0 to 1 in reading order, `TypeOp_Random` is a
steady random value per letter, and `TypeOp_Activation` is the
effector's value per letter, for shading in step with the motion.
`TypeOp_Char`, `TypeOp_Word`, `TypeOp_Line` and `TypeOp_Block` number
the letters for the Text Modifier.

## Effector

The **Effector** moves letters by an activation from 0 to 1:

- **Time** types the text on: each letter starts **Stagger** seconds
  after the one before, from **Start Time**, and takes **Duration**.
- **Falloff** takes the activation from the falloff in Rich Text's
  **Falloffs** slot, measured at each letter's middle.

**Offset**, **Rotation** and **Scale** are the full move, times the
activation. **Effector Tracking** adds space after each letter, times its
activation, so the letters after it on its line move aside (the lines
don't wrap again). **Invert** swaps 0 and 1 (Scale 0% with Invert grows
letters out of nothing). **Transform Pivot** moves each **Character**,
or each **Word**, **Line**, **Block** or **All** as one body, about the
middle of its bounding box. **Effector Space** says whether it moves the
letters before they go onto a curve (**Curve**) or after (**World**).

## Text Modifier

Add **Text Modifier** above Rich Text for more effects on the same text;
several stack and add up.

| Name | What it does |
|---|---|
| **Select**, **From**, **To** | Which letters, words or lines it works on (counted from 0; To −1 is the end). |
| **Random Share**, **Seed** | Takes only this share of them, the same ones every frame. |
| **Activation** | **Constant**, **Time** (Start Time, Duration, Stagger, as the Effector) or **Falloff** (the falloff in this modifier's **Falloffs** slot: each modifier can have its own). |
| **Ease**, **Invert**, **Strength** | Smooths, flips and scales the activation. |
| **Offset**, **Rotation**, **Scale** | The move. |
| **Randomize** | Gives each group a random share of the move, sign included. |
| **Transform Pivot** | As the Effector. |

## Tips

- Thicken or bevel flat letters with a step above Rich Text: turn
  on **Quads** first, so the letters have clean four-sided polygons instead
  of triangles.
- A Text Modifier on a label with a block transform turns it about the
  mesh's axes; use the Effector to turn labels in their own plane.
- Not built yet: variable font weights, morphing between texts, grid caps, hyphenation and Word files.
