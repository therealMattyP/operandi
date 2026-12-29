## Build log

- Split `drive_gather` (`slicing/boolean.rs`) into the parts that pick the
  drivers and copy them in, before the Boolean types of issue #2783 are
  added. No behaviour change; the Boolean and drill tests are the
  old-against-new check.
