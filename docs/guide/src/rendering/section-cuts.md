<!-- help-ids: item.create section.cut, section.cut ; template: concept ; since: 0.1.2 -->
# Section cuts

A **Section Cut** is a box that cuts a piece out of everything in the render and fills the cut, so you can show a building or a machine from the inside. Your meshes stay whole: move the box and the cut moves with it.

## Cut a building open

1. In the **Items** list, click **Add Item** and choose **Volumes > Section Cut**.
2. Move, rotate and scale the box over the part you want to take away.
3. Render, or turn on the render preview. The 3D view shows only the box.

Several Section Cuts take away everything that is inside any of them. Hide one with its eye to switch it off. To animate a cut, key the item's position, rotation or scale.

## Give the cut faces one color

A cut face takes the material of the object it goes through. For the same flat color on every cut, as in an architectural section:

1. In the Shader Tree, click **Add Layer ▾**, open **Special** and pick **Group**.
2. Set the group's **Item** to the Section Cut.
3. Add a **Material** layer inside the group and set its color.

To make the faces white whatever the light, set **Diffuse Amount** and **Specular Amount** to 0 and **Luminous Intensity** to 1.

## Keep something whole

Select the material and turn off **Clip Enable** on its **Rays** tab. Polygons with that material aren't cut.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Radius** | From the middle of the box to its sides, before the item's scale. | 0.5 m |
| **Own Material** | Uses the material made for the Section Cut, if there is one. Off, the cut faces always take the objects' materials. | On |
| **Show Box** | Draws the box in the 3D view. The cut stays when it's off. | On |

## If a cut isn't filled

- Only closed meshes are filled. A mesh with a hole where the box goes through it is cut and left open.
- Polygons that face inward make a hollow. If a solid has no cut face, flip its polygons.
- Smoke, VDB Volumes, Gaussian Splats and the glowing shapes of lights aren't cut.
- Image textures placed by UVs lie flat on the cut face, one metre a tile, because a mesh has no UVs inside.

## Related

- [Rendering](basics.md)
- [Render passes](render-passes.md)
