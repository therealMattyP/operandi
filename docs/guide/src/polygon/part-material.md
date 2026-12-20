<!-- help-ids: Set Part, Set Material, poly.setMaterial ; template: tool ; since: 0.1.0 -->
# Set Part and Set Material

Give the selected polygons a part name, or a material.

![The Set Material dialog with the top of a cube selected](../images/set-material.png)

## How to use

1. Select polygons, or none to set the whole mesh.
2. Press **M** (**Set Material...**) or click **Set Part...**.
3. Type a name, or pick an existing one, and click **OK**. In **Set
   Material** the current name opens selected, so typing replaces it.

**Set Material** makes a new material when the name is new, with its
**Type**, **Color**, **Diffuse** and **Specular**; **Smoothing** sets its
smoothing; **Make Default** uses it for new polygons; **Add to Library**
saves it for other scenes.

Picking a material that already exists shows its current settings, as
the **Shader Tree** has them. Click **OK** without changing them and the
polygons just get that material; the material itself stays exactly as it
was. Change a value and that value is written to the material.

## Related

- [Polygon tab](index.md)
- [Selection modes](../selection/selection-modes.md)
- [Selection modes](../selection/selection-modes.md): Materials mode selects by tag
