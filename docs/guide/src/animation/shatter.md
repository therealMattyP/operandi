<!-- Operandi User Guide: Shatter (physics stages 8, 8b and 8c, fracture). Provisional names: PHYS-Q18, PHYS-Q19. -->
<!-- requires-feature: physics -->
# Shatter

**Shatter** breaks a closed mesh into pieces that hold together until something hits them hard enough: a vase that bursts on the floor, a wall a ball smashes through, a column that cracks where it is struck.

The pieces are made before the simulation (like most fracture tools do): they fill the mesh exactly, and every two pieces that touch are joined by a **bond**. Until something hits it, the bonded object moves as one solid body. When a hit's force at a bond passes the bond's **Break Force**, the bond breaks. The hit spreads from the spot it strikes through the bonds toward whatever holds the object (the ground it is glued to, or just the object's own weight), thinning out as it spreads. The pieces come apart where the hit is hardest and stay together further away, and the pieces that break off take the rest of the hit: a ball can punch a hole through a wall and fly on. Resting on something never breaks a bond: only force beyond what holds up the object's own weight counts. A force field such as a Radial force breaks bonds too, where it pulls the pieces apart: a field that pushes every piece of the object the same way moves it as a whole and breaks nothing.

Shatter is part of [rigid-body physics](rigid-body-physics.md): the pieces are ordinary Dynamic bodies and the bonds are [Dynamics Constraints](rigid-body-physics.md) of the type **Bond**.

## Shatter a mesh

1. Model or pick a **closed** mesh (one that holds a volume, like a box, a sphere or a vase with thickness).
2. Select it and choose **Animate > Dynamics > Shatter > Shatter**. For small pieces where it gets hit choose **Shatter (Impact)** instead, or pick a material from **Shatter Preset**.
3. Make the ground a **Collider**, and play or click **Simulate**.

You get a group named after the mesh with one mesh item per piece (each a Dynamic body), and inside it a **Bonds** group with the bonds. Your mesh is hidden, not deleted: Undo, or delete the group and show the mesh again, to start over.

## Settings

The menu entries use the defaults. For other settings run the command with arguments, for example `operandi.physics.shatter pieces:60 pattern:impact breakForce:2000`:

| Setting | What it does | Default |
|---|---|---|
| **pieces** | How many pieces, 2 to 500. A concave mesh can give a few more: a piece that falls apart into separate bits becomes one piece per bit. | 20 |
| **seed** | Another number gives another set of pieces; the same number always gives the same pieces. | 1 |
| **pattern** | **uniform**: pieces of about one size. **impact**: small pieces close to the impact point, large ones away from it. | uniform |
| **impact** | Where the impact pattern crowds its pieces: a point in world space, or **hit** (below). | the mesh's middle |
| **preset** | A material to start from (below); any other setting you give wins. | none |
| **glue** | Bond neighbouring pieces. Off, the pieces fall apart at once. | on |
| **breakForce** | How hard a hit must be to break a bond, in newtons beyond the object's weight; **none** never breaks. | 500 |
| **minVolume** | Pieces smaller than this share of the mesh's volume are left out. | 0.0001 |
| **levels** | Secondary Shatter (below): 1 to 3. | 1 |
| **subPieces** | How many pieces each piece breaks into on the next level, 2 to 50. | 6 |
| **crumbs** | Grains thrown off wherever a bond breaks (below), 0 to 1000. | 0 |

After shattering, each bond has its own **Break Force** on its tab, so you can make some parts stronger than others: select the bonds there and change them together.

## Shatter where it gets hit

**Shatter (Impact)** (`impact:hit`) puts the small pieces where the mesh is actually struck. Shatter first simulates a copy of your scene with the mesh as one body, finds the hardest hit on it (a corner landing on the floor, a ball striking a wall) and crowds the pieces there. Your scene and its simulation stay as they were. This needs something to hit the mesh: a Collider ground, or another body moving into it. Without one Shatter says so and you can give a point instead.

The hit is found once, when you shatter. If you change what strikes the mesh later, Undo and Shatter again to move the cracks.

## Secondary Shatter

With **levels** 2 or 3 every piece is itself broken again into smaller pieces, which are bonded to each other. Choose **Animate > Dynamics > Shatter > Shatter (Secondary)** for two levels, or run for example `operandi.physics.shatter pieces:10 levels:2 subPieces:6`.

The bonds inside a piece are stronger than the ones between pieces: twice the Break Force for each level deeper. A moderate hit knocks the large pieces apart; a hard hit, or a large piece hitting the ground again, breaks it into its smaller pieces. The bonds of each level keep their own Break Force on their tab, so you can change them afterwards.

The pieces add up quickly: 20 pieces with 2 levels of 6 make about 120, with 3 levels about 720. Shatter refuses more than about 2000 in all. A piece too small or thin to break again stays whole.

## Crumbs

With **crumbs** above 0, for example `operandi.physics.shatter levels:2 crumbs:20`, Shatter also adds a **Crumbs** [Particles](particles.md) item with a **Bond Breaks** emitter. Every bond that breaks throws off that many grains where it cracks, moving with the piece that breaks away, so a hard hit leaves dust and gravel along with the pieces. The grains are sized from the smallest pieces and are as dense as the pieces. Change them like any Particles item: their size, bounce or how long they live.

The pieces themselves stay pieces: the smallest ones don't turn wholly into grains yet.

## Bond strength

To make one part of a shattered mesh break more easily than the rest, set up a falloff (Linear, Radial, Cylinder or Noise) over that part, select the shattered group, and choose **Animate > Dynamics > Shatter > Weaken Bonds (Falloff)** or **Strengthen Bonds (Falloff)**. They halve or double the Break Force (and Break Torque) of every bond as much as the falloff weighs it: a bond at full weight gets the whole change, one outside the falloff keeps its strength. With no falloff every bond changes. Run `operandi.physics.constraint.strength factor:0.2` for another factor. Selecting some pieces changes only the bonds that join them.

In the viewport, bonds whose strength differs within their group are drawn from red (the weakest) to blue (the strongest), so you can see where a mesh will crack first. A bond disappears once it breaks (it is drawn dark grey while selected), and an unbroken bond moves along with its pieces. Bonds that are all equally strong keep the usual colour.

## Presets

**Animate > Dynamics > Shatter > Shatter Preset** offers starting points for common materials. Each sets the number of pieces, the pattern, the bonds' Break Force and the pieces' density:

| Preset | Pieces | Pattern | Break Force | Density |
|---|---|---|---|---|
| **Glass** | 40 | impact | 300 N | 2500 kg/m³ |
| **Ceramic** | 25 | impact | 600 N | 2300 kg/m³ |
| **Ice** | 30 | uniform | 400 N | 917 kg/m³ |
| **Concrete** | 30 | uniform | 2500 N | 2400 kg/m³ |
| **Stone** | 15 | uniform | 4000 N | 2700 kg/m³ |

The values are chosen so the materials look different on objects about a metre across; they aren't measured strengths. From a script: `operandi.physics.shatter preset:glass pieces:60`.

## Materials

The faces a cut makes get the material tag **Shatter Inside**, so you can give the inside its own look in the Shader Tree. The outside keeps its materials. Pieces are made of triangles, and UV maps aren't carried over to the pieces yet.

## Good to know

- A hit's force grows with the object's weight and speed: a 1 m block of the default density weighs a tonne, so bonds that should survive a 1 m drop need tens of thousands of newtons. The default breaks on almost any landing.
- With the **Rapier** solver the bonded pieces are one body until they break, so even hundreds of pieces cost little before the hit. With **AVBD** each bond is a glue joint instead: it also breaks under the object's own weight when that pulls on it harder than its Break Force.
- Other constraints on a piece hold it to the body the piece belongs to when the simulation starts; once the piece breaks away they don't follow it yet.
- Each bond is its own constraint item, so very many pieces make a long item list; keep to a few hundred pieces.
- Pieces only break further along the cuts Shatter made: use **levels** for pieces that break again. Breaking where a hit lands while the simulation runs, without pieces made beforehand, isn't there yet.

## Related

- [Rigid-body physics](rigid-body-physics.md)
- [Cloth](cloth.md)
