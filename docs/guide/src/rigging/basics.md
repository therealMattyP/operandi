<!-- help-ids: Rig, operandi.anim.setup, operandi.skel.tool, operandi.pose.tool, operandi.skin.bindDialog, operandi.skin.bind, operandi.skin.unbind, operandi.skin.rebind, operandi.ik.applyTwoBone, operandi.ik.applyChain, operandi.rig.constrain, operandi.rig.unconstrain, operandi.rig.parent, operandi.rig.unparent ; template: tutorial ; since: 0.1.0 -->
# Rigging basics

A rig lets you pose a mesh by moving a few handles. This page bends a mesh with
three joints. For a whole character, use [Auto Rig](auto-rig.md).

Press **5** for **Items**, then click the bone in the
[Mode bar](../interface/window.md). The buttons below are on the **Rig** tab.

To pick several items, **Ctrl**-click them in the
[Items list](../panels/items-list.md). The order matters.

## Make one item follow another

1. Select the item that should follow.
2. Add the item to follow.
3. Press **Control+P**.

**Control+Shift+P** undoes it.

## Draw joints

You need a mesh with enough points to bend, such as a tall
[Cube](../modeling/cube.md) with eight segments along its height.

1. Click **Skeleton**.
2. Click at the bottom of the mesh, then the middle, then the top.
3. Close the Skeleton window.

Joints land halfway through the mesh. To move one later, open **Skeleton** again
and click **Edit**.

## Tie the mesh to the joints

1. Click **Setup**. A yellow frame shows around the view.
2. Select the mesh, then add the bottom joint.
3. Click **Bind**, then **OK**.
4. Click **Setup** again to turn it off.

If the window says **Heat** can't work on your mesh, click **Use Smooth (Distance)
instead**.

| Bind Type | Use it for |
| --- | --- |
| **Heat** | Characters. The mesh must be closed, with the joints inside. |
| **Smooth (Distance)** | Any mesh. |
| **Smooth (Visible)** | Meshes with parts close together, such as fingers. |
| **Rigid** | Robots and machines. |

## Bend it

1. Select the middle joint.
2. Press **E** for **Rotate** and turn it.

If the wrong part of the mesh moves, fix it with **Paint** and **Smooth** on the
**Weighting** tab. See [Skin influences](skin-influences.md).

## Pull a hand and have the arm follow

This is called IK.

1. Click **Setup**.
2. Select shoulder, elbow and wrist, in that order. The elbow must already be bent
   a little.
3. Click **Two-Bone IK**. A goal appears at the wrist.
4. Click **Setup** again, then move the goal.

For a tail, select the first and last joint and click **Chain IK**.

## Copy only part of a movement

A constraint copies one thing, such as rotation, and leaves the rest free.

1. Select the item that should follow.
2. Add the item to follow.
3. Choose a kind from **Animate > Constrain**.

| Kind | What it does |
| --- | --- |
| **Position**, **Rotation**, **Scale** | Copies that one |
| **Transform** | Copies all three |
| **Direction** | Points the item at the other one |
| **Distance** | Keeps them a set distance apart |
| **Path** | Moves the item along a curve |

**Animate > Constrain > Remove** takes it away.

## Animate it

Turn **Setup** off first: it hides your keys. Then key the joints or goals like
any item. See [Animation basics](../animation/basics.md).

## Related

- [Auto Rig](auto-rig.md)
- [Skin influences](skin-influences.md)
- [Muscles](muscles.md)
- [Schematic](schematic.md)
