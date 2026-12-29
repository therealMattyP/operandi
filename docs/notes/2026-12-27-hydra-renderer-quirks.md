## What's new

- **3Delight** shows gloss, metals and clear coats at their proper strength.
  Glossy surfaces used to come out far too shiny, and every metal white.
- **Fixed** Normal maps lean the right way in 3Delight. The two triangles of a
  face used to lean differently.
- **Fixed** Image maps saved with an alpha that is solid everywhere vanished in
  Arnold, normal maps included.
- **Fixed** In Arnold, Luminous materials were a thousand times too dark, and
  image maps came out slightly off in colour.
- **Fixed** Arnold no longer leaves `.tx` files in your image folders.

## Build log

- 3Delight 2.9.223 measured by hand (issue #2696): `specular_weight` and
  `specular_ior` do nothing in OpenPBR and the gloss reflects all it gets; a
  metal ignores its colour; a coat reflects everything; a normal map leans
  along each triangle's edges.
- `delight.cpp` in the Hydra helper rewires the finished stage for 3Delight
  alone: the share to reflect (by angle and roughness, with
  the fit in MaterialX's `mx_ggx_dir_albedo_analytic`, Apache-2.0) goes into
  `specular_color` and `coat_weight`, a metal becomes gloss of its colour, and
  the UVs' directions go on the mesh as `<uv>_tangent` and `<uv>_bitangent`
  vectors. `OPERANDI_3DELIGHT_WORKAROUNDS=0` turns it off, `1` turns it on for
  every renderer. Left: a coat darkens and blurs what is under it less than it
  should, and a metal's edge tint is lost.
- 3Delight's `ND_viewdirection_vector3` is as long as the camera is far, so
  anything by viewing angle read as straight on. Every one in a material is
  now made one unit long, graph layers' and loaded MaterialX ones included.
- Normal map pictures are read as `ND_image_vector3`
  (`network_pictures::normals_as_vectors`), so Arnold doesn't take them for
  colours. Ones with alpha, or mixed with other layers, stay colours.
- Arnold 7.5.4.2 (`arnold.cpp`, `OPERANDI_ARNOLD_WORKAROUNDS=0` turns it off):
  `emission_luminance` is in nits, 1000 to 1; a picture read with alpha has its
  colours multiplied by it; picture colours are converted to ACEScg and stay
  there, so the material takes them back to linear Rec.709. An `OCIO` config whose working
  space isn't ACEScg would still come out off.
- Arnold's `.tx` copies go to `arnold-pictures` in the kit's cache folder
  (`texture_auto_tx_path`). Arnold doesn't declare that setting, and the
  helper leaves out ones that aren't declared, so it sets its own directly
  (`own_settings`).
- Arnold drops an alpha that is full everywhere when it converts a picture, and
  then reads it as 0. `network_simplify::covers_everything` treats such a file
  as one with no alpha, for every renderer; it reads the file whole once.
- `scripts/merge-check.sh` builds the Hydra helper, whose tests skip
  themselves, and count as passed, without it.
- Tests: `a_metal_keeps_its_colour`, `a_clear_coat_reflects_only_its_share`,
  `a_normal_map_leans_along_the_uvs`,
  `a_dielectric_reflects_more_from_the_side`, and
  `a_dielectric_reflects_only_its_fresnel_share`, which was ignored until now
  (all need 3Delight), `kit_renderer_arnold_match_tests` (needs Arnold);
  `storm_leans_a_normal_map_along_the_uvs` also draws what 3Delight is sent.
