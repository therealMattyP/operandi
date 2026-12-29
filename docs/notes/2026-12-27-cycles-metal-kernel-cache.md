## What's new

- On the Mac, running several Cycles renders at once can no longer free a graphics card program that another render is still using.

## Build log

- Cycles' Metal kernel cache (`src/device/metal/kernel.mm`) handed out plain pointers and freed the
  oldest of each specialised kernel when a fourth was compiled, so one render could write to a kernel
  another had freed; two renders starting together could also get no cache, or one each. Fixed by
  `cycles/patches/metal-kernel-cache-threads.patch`. Rerun `scripts/build-cycles.sh`; no ABI change.
  Shown with the cache code compiled on its own under AddressSanitizer (26 of 40 runs crashed, 0 of 40
  with the patch). Found by reading; no crash report is known to come from it.
