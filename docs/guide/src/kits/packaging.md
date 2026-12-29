<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Packaging, licences and shipping

## The kit folder

```
step_import/                 the folder is named after the kit's id
  kit.toml                   the manifest (required)
  bin/macos-aarch64/step-helper
  bin/windows-x86_64/step-helper.exe
  LICENSE                    your licence, and those of what you ship
  ...                        anything else the helper needs (libraries, data)
```

Installed kits live in the **Kits** folder inside Operandi's data folder
(`operandi.kit.openFolder` shows it). Nothing in a kit runs until the
user turns it on.

## Making the package

```bash
scripts/package-kit.sh <kit folder> [output folder]
```

It runs the kit's `build-kit.sh` if there is one (to build the helper),
checks that `kit.toml` names an id and a version, and zips the folder as
`<id>-<version>-<os>-<arch>.opkit` (default output folder:
`development/kits/`). Dot files, `target/` folders and `helper/Cargo.lock`
are left out. The zip holds only this machine's helper, so build one zip
per platform, on that platform or with a cross-compiler.

The kit can sit at the top of the zip or inside one folder; both install.
You can also zip it by hand, as long as `kit.toml` ends up at the top or
one folder down.

An `.opkit` is a plain zip with another name. On macOS Operandi owns the
type (`org.operandi3d.opkit`), so people install a package by
double-clicking it, dropping it on Operandi's window, or with **System >
Install Kit…**. Each opens the install dialog: the kit's name, version,
authors, licence, description and what it adds, and whether it replaces
an installed version. **Install and Turn On** is the trust step;
**Install Only** leaves it off. A package Operandi can't use (a broken
`kit.toml`, a newer `api_version`) says why and nothing is installed.
`.zip` files and kit folders install the same way.

Scripts install with `operandi.kit.install path:{<package>}`; `replace:true`
installs over an older version. Operandi marks the declared helpers
runnable when it installs, and every other file keeps the executable bits
it has in the zip or the folder (so a helper can start a bundled
interpreter). A kit installed from a folder keeps its dot folders, such as
a Python wheel's `.dylibs/`; only version-control folders (`.git`) and
Finder files (`.DS_Store`, `._*`) are left out.

## Shipping

- **macOS** blocks programs from the internet that aren't signed and
  notarized. Sign and notarize your helper (and any libraries next to it)
  before zipping, or users get a "can't be opened" message the first time
  they import. Signing is the kit author's job.
- **Windows**: an unsigned helper may get a SmartScreen warning.
- **Linux**: build on an old enough distribution (or statically) that the
  helper runs on the distributions your users have.
- **Where to publish**: a release on your own GitHub repository or
  website, one zip per platform. There is no in-app kit list yet.
- **Versions**: bump `version` with every release; users see it in
  `operandi.kit.list`. Keep `api_version` at the lowest that works, and set
  `min_operandi` when the kit needs something from a later Operandi
  release ([kit.toml reference](manifest.md#which-operandi-min_operandi)).

## Licences

Operandi is GPL-3.0-or-later. A helper program is a separate program that
Operandi only runs and exchanges files with, so it may use any licence.
Say which in `licence`, and ship the licence texts of what's inside
(OpenCascade, for instance, is LGPL-2.1 with an exception; check the exact
text of the version you use).

A kit made only of commands (`[[command]]`) is a configuration file for
Operandi; `GPL-3.0-or-later` is the simplest choice, but any licence you
can state is accepted. For a kit's Python, which runs inside Operandi,
see [the licence for your kit](README.md#licence-for-your-kit).

## Kits from the reference app

Kits for Operandi follow the same clean-room rules as the rest of the
project ([CLEAN_ROOM.md](https://github.com/operandi3d/operandi/blob/main/docs/CLEAN_ROOM.md)): nothing from reverse
engineering the reference app, and nothing copied from it or its SDK.
Porting your own kit, or one whose licence is GPL-compatible, is fine;
kits from the reference app's maker stay off-limits. See
[porting a kit from the reference app](porting.md).

## Before you publish

- [ ] `kit.toml` loads: install the folder in a QA build and check
      `operandi.kit.list` shows no problem.
- [ ] Import a normal file, a broken one and a big one; the broken one's
      error names what's wrong.
- [ ] Every command runs, undoes in one step, and `help <name>` reads
      well.
- [ ] The zip installs on a clean data folder, on each platform you ship.
- [ ] The helper is signed and notarized on macOS.
- [ ] Licence texts are in the zip.
