## What's new

- Keying a channel an item doesn't have, such as `shear.X`, now says so and
  names the real ones (`shearXY`, `shearXZ`, `shearYZ`) instead of claiming
  that shear can't hold keys.

## Build log

- `animation::cannot_key` words the refusal for `operandi.key.set`, Add Key
  and Add Keys. Keying the real shear channels already worked. Test:
  `keying_a_shear_name_that_isnt_there_names_the_real_ones`.
