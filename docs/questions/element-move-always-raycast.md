# Element Move: Always Raycast off

The measured rules are built (EMV-01..09, EMV-20..26, `viewport/tweak_view.rs`,
`viewport/tweak_through.rs`). Open:

- **EMV-Q01 (open).** Polygon Selection on Frontface & Backface or Frontface
  only wasn't measured with this tool: it follows the click rule (WFP-10).
  With the box on, No Raycast doesn't open the far side.
- **EMV-Q02 (open).** With No Raycast in a solid view, only a far vertex in
  Mode Auto was measured. The middle of a face still grabs the front polygon
  there, and Mode Polygon works as before.
- **EMV-Q03 (open).** Range above 0 with several elements grabbed: weights
  are measured from all of their points.
- **EMV-Q04 (open).** The Element falloff's own Always Raycast is still only
  stored, and Element Push has none: neither was looked at.
- **EMV-Q05 (open).** Elements of two active meshes lined up under the
  pointer: one drag moves only those of the closest element's mesh.
