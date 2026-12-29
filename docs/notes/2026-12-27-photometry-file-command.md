## What's new

- Scripts, kits and connected AI apps can load an **IES file** into a
  Photometric light with `light.photometryFile`. It used to need the file
  panel.

## Build log

- #2683. `light.photometryFile filename: [item:]` builds the
  `Command::LoadPhotometry` that Browse... already ran, and Browse... now
  goes through it. `photometry::loads` counts loads per file, so the viewport
  reads a changed file again whichever way it was loaded. The command doesn't copy
  the file into the project. Tests: `a_command_loads_a_photometry_file`,
  `a_relative_photometry_path_is_made_absolute`,
  `loading_a_file_again_by_command_reads_it_again`,
  `a_chosen_file_loads_like_the_command`.
