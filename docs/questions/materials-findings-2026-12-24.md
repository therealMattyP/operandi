# Materials and lighting: questions from the AI skills testing (fourth list)

Measured 2026-12-24, in renders. "To build" means today's behaviour differs
and stays until its own pull request.

- **MLF-Q01 (answered).** A working Mesh light's Prototype mesh is never seen
  as a normal surface: it glows, or with Visible to Camera off it is missing,
  and the floor still gets the light. Ours matches (LPROP-Q18).
- **MLF-Q02 (answered, to build).** Each material smooths its own polygons by
  its own Smoothing and Smoothing Angle; on an edge between two materials each
  side follows its own. An edge smooths only when its bend is smaller than the
  angle. Ours uses the scene's one rule for every mesh. Not measured in the 3D
  view.
- **MLF-Q03 (answered).** A camera's Clipping Distance is the near limit, a
  flat plane; nothing far is cut. Ours matches in the render (CL-Q02). Not
  measured in the camera view.
- **MLF-Q04 (answered).** Refractive Index starts at 1.0 and a fully
  transparent material doesn't show in a render until the index or the
  Specular Amount goes up. Ours matches; the bridge now says why.
- **MLF-Q05 (answered).** A new procedural texture's locator is one
  tenth of the longest side of the box round everything its material covers,
  the same on all axes, centred on that box (item move and scale ignored; set
  once). Gradient and Constant take the box's full size on each axis (1 m
  on an axis with no thickness) and its centre. Image Map: 1 m, UV
  projection. No mesh: 1 m. Built.
