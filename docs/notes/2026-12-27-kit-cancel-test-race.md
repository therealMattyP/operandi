## Build log

- The kit import Cancel test no longer fails by chance. It checked twice
  whether the helper's worker had stopped; a dead worker cleaned up between
  the two halves of the second check read as still running. One look that
  finds it gone now settles it. With a parent that cleans up a few
  milliseconds late, the old test failed 5 of 500 runs and the new one none.
