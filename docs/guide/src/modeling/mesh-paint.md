<!-- help-ids: Mesh Paint, Mesh Paint Instance, Mesh Paint Instancer ; template: tool ; since: 0.1.0 -->
# Mesh Paint

**Mesh Paint** paints copies of another mesh onto the surface of the selected mesh: pebbles on the ground, rivets on a panel.

![One Slide stroke on a slab put a copy of the small background cube on it](../images/mesh-paint.png)

## How to use

1. Select the mesh to paint onto in the **Items list**.
2. Keep the mesh to copy visible but not selected: it is the *background*
   mesh.
3. Click **Mesh Paint** in the **Clone** section of the **Duplicate** tool tab.
4. Click, or drag, on the selected mesh. Copies of the background mesh land
   on its surface. They show from the moment you press: in **Slide** the
   copy follows the pointer, in **Strokes** they build up as you drag, and
   the line, grid and ring modes show their copies as you size them. Letting
   go places them.
5. Press **Q**, or click **Drop**, to close the tool.

To copy one mesh and leave the others alone, set **Geometry Source** to
**Specific Mesh** and pick it in **Mesh Item**. To scatter a set of variations,
such as five different rocks, put them in a group in the **Groups** panel, set **Geometry Source** to
**Random from Group** and pick the group. You can hide the rocks themselves.

Geometry, instances and Instancer each remember their own **Geometry Source**
and pick. The pick belongs to its scene: a new scene starts without one.

Hold down **Mesh Paint**, or right-click it, to pick another kind:

- **Mesh Paint Instance** places instance items instead of copying geometry.
  **Alt**-click **Mesh Paint** does the same.
- **Mesh Paint Instancer** collects the copies in one **Instancer** instead of
  separate meshes. In the **Duplicate** tab, **Ctrl**-click **Mesh Paint** does
  the same.

The button stays lit while the tool is on. Mesh Paint keeps the settings
you last used, so turning it off and on again carries on where you left
off.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Paint Mode** | How copies are placed: **Slide**, **Strokes**, **Drop**, **Drop (no Scale)**, **Linear**, **Array** or **Radial**. | Slide |
| **Brush Size** | The brush's radius on screen. | 20 px |
| **Brush Density** | How close together the copies are. | 50% |
| **Size Mode** | How each copy is sized: **Uniform**, **Adaptive**, **Random** or **Locked**. | Locked |
| **Size** | The copies' size along X, Y and Z. | 100% |
| **Scale Increment** | Steps the copies' size snaps to; 0 is free. | 0% |
| **Rotation Mode** | **Uniform**, **Surface Align** (stand on the surface) or **Random**. | Surface Align |
| **Rotation** | Extra turn round X, Y and Z. | 0° |
| **Rotation Snapping**, **Angle** | Snaps the turn to steps of **Angle**. | Off, 15° |
| **Offset** | Lifts the copies off the surface. | 0 m |
| Parameter rows | Let **Falloff**, **Pressure**, **Slope** or **Altitude** change the copies' **Density**, **Size** or **Rotation**. | Falloff and Pressure → Density |
| **Linear Count**, **Array Count X/Y**, **Radial Count** | How many copies the **Linear**, **Array** and **Radial** modes place. | 2; 2 × 2; 6 |
| **Geometry Source** | What is copied. **Active Meshes**: the selected mesh itself. **Specific Mesh**: the one mesh picked in **Mesh Item**. **Random from Group**: each copy is one mesh of **Group**, picked at random. **All BG**: a copy of every background mesh on each spot. **Random BG**: each copy is one background mesh, picked at random. Instances call these **Active Items** and **Specific Item**; the Instancer **Active Item**, **Specific Item** and **All BG Meshes**, which gives each copy one of them at random. | Random BG; All BG Meshes for the Instancer |
| **Mesh Item** (**Item** for instances and the Instancer) | What to copy with **Specific Mesh** or **Specific Item**. It can be hidden, or the painted mesh itself. An instance of a hidden mesh is hidden too. For instances it can also be a locator, a camera or a light, which gives another one of its kind. | (none) |
| **Group** | The item group to copy from with **Random from Group**. Its hidden meshes count too. | (none) |
| **Create Instances** | Each copy is a new instance item of its background mesh instead of geometry added to the selected mesh. | Off |
| **Create Instancer** | The copies become points of an **Instancer** instead of separate copies. Later strokes with the same background mesh add to the same Instancer, also after you reopen the scene. | Off |
| **Parent** | Where new instance items go: **Off**, **Hierarchy**, **Root** or **Primary**. | Off |

## Tips

- Each copy is placed by the background mesh's item origin. Put that
  origin where the copy should touch the surface (at the bottom of a
  pebble, say); geometry far from its origin lands just as far from the
  stroke.

## Related

- [Selection modes](../selection/selection-modes.md)
