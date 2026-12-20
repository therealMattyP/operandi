# Operandi's patched libmimalloc-sys

This is libmimalloc-sys 0.1.49 from crates.io (Octavian Oncescu and the
mimalloc_rust contributors, MIT), which builds Microsoft's mimalloc (MIT,
`c_src/mimalloc/v3/LICENSE`). Operandi uses it only on Windows, as the
app's allocator (`crates/operandi-app/src/main.rs` `GLOBAL`).

**Why:** the crate carries mimalloc 3.3.2. A tester's Windows crash
(access violation at `Operandi.exe+0x6c2fab7`, test build f56fd0394,
2026-12-19) is in 3.3.2's `mi_heap_main()`: `_mi_subproc()` reads
`theap->tld->subproc` from the thread's default theap, and that theap had
no `tld` (a theap whose heap was deleted keeps its slot, see
microsoft/mimalloc#1356, #1289, #1391). mimalloc 3.7.2 checks for that
case in `heap/subproc.c` and falls back to the theap's own subproc.

**What changed from the crates.io copy:**

- `c_src/mimalloc/v3/` is mimalloc v3.7.2 (tag `v3.7.2`, commit
  d152301e379fd5040408a9a1f60b4b0db9811ab4): `include/`, `src/` and
  `LICENSE` only. The crate's build compiles `src/static.c`, which still
  exists there.
- `c_src/mimalloc/v2/` is dropped, and `build.rs` stops with a message if
  the `v2` feature is asked for.
- Dropped `.cargo_vcs_info.json`.

**Upgrading:** when libmimalloc-sys ships mimalloc 3.4 or newer, delete
this folder and its line under `[patch.crates-io]` in the root
`Cargo.toml`. To take a newer mimalloc before that, replace `include/`,
`src/` and `LICENSE` under `c_src/mimalloc/v3/` from its tag.
