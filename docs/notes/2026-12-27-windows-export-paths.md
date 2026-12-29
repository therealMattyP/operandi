## What's new

- MaterialX files exported on Windows find their pictures on a Mac or Linux
  too. Pictures in a subfolder were written with a backslash before.

## Build log

- Picture paths in exported MaterialX (branch windows-export-paths).
  `materialx.rs` `written_path` writes a path relative to the file's folder
  with `/`; the simple form, the standard form and a graph exported whole
  all use it. Only the system's own separator changes, so a backslash in a
  Mac or Linux file name stays. The USD, glTF, LightWave and preset writers
  were read and already write `/`. The test covers the Windows form on
  every system.
