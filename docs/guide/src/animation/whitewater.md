<!-- Operandi User Guide: Whitewater. Help ids: operandi.physics.whitewater.add, operandi.physics.whitewater.set. Provisional names and defaults: PHYS-Q27. -->
<!-- requires-feature: physics -->
# Whitewater

**Whitewater** adds spray, foam and bubbles to a simulated liquid. It is made where the liquid traps air, where a wave breaks at its crest, and where the liquid runs fast. Use it to make a splash, a breaking wave or a waterfall look wet and lively instead of like smooth glass.

Whitewater is a mesh item of its own that shows one point per particle. It follows its liquid frame by frame.

- **Spray** is in the air. It flies and falls.
- **Foam** is at the surface. It rides on the liquid and goes after a while.
- **Bubbles** are under the surface. They rise and are carried along by the liquid.

A particle changes kind as it moves: spray that lands becomes foam, and a bubble that reaches the surface becomes foam too.

## Add whitewater

1. Make a [liquid](sand-snow-liquids.md).
2. Select it and click **Add Whitewater** on its Material Body tab, or choose **Animate > Dynamics > Materials > Add Whitewater**.
3. Click **Simulate** on the solver's tab.

A new item named after the liquid (for example "Water Whitewater") appears and is selected. At the solver's start frame there is no whitewater yet.

Whitewater never pushes the liquid. So when you change a setting here, the liquid's frames stay as they are. The timeline's cache bar turns amber, and **Simulate** only makes the whitewater again, which is much faster than simulating the liquid. **Cancel** stops that like any simulation; the frames done keep their new whitewater. This holds for rules on the whitewater too. Once something else reads the whitewater (a smoke source or an emitter, see below), or a rule on it reads smoke or a body's distance, a change simulates everything again.

## The Whitewater tab

**Whitewater**
- **Enable**: off makes no whitewater. The liquid is simulated as before.
- **Liquid**: the liquid it is made from.

**Where It Forms**
- **Wave Crest Rate**: how many particles a voxel of liquid makes a second at a wave crest.
- **Crest Sharpness From** and **To**: how sharp a crest has to be. Below **From** it makes nothing, from **To** on it makes its whole rate. 0 is flat water, about 3 is the edge of a thin sheet.
- **Trapped Air Rate**: how many particles a voxel makes a second where the liquid runs into itself.
- **Trapped Air From** and **To**: how hard the liquid has to run into itself, in metres a second.
- **Speed From** and **To**: liquid slower than **From** makes no whitewater at all, liquid at **To** or faster makes all of it.

**Behaviour**
- **Foam Lifetime From** and **To**: how many seconds foam lasts. Foam from slow liquid lasts the shorter time, foam from fast liquid the longer.
- **Buoyancy**: how hard bubbles rise, times gravity.
- **Bubble Drag**: how fast a bubble takes on the liquid's motion. More makes bubbles follow the liquid closely.
- **Spray Drag**: how fast the air slows spray down.

**Amount**
- **Most Particles**: no more whitewater is made while this many particles are there.
- **Seed**: another seed gives another whitewater of the same kind.

**Look**
- **Size**: a new particle's size. 1 shows the points and [Instancer](../duplicate/index.md) copies as they are, 0.5 half as big. It is the particle's `scale` value, so a [rule](#rules-mist-and-emitters) can read it as `@scale` and change it, for example to make spray smaller than foam.
- **Size Random**: how much smaller or bigger each particle is, by chance, from 0 (all the same) to 1 (from nothing up to twice the size).
- **Show Spray**, **Show Foam**, **Show Bubbles**: off leaves that kind out of the item's points, and so out of an Instancer or a [Particle Surface](particle-surface.md) on them. The kind is still simulated, so switching it back on shows it at once, without simulating again.

**Display**
- **Color By**, **Low Color**, **High Color**, **Color From** and **Color To**: colour the points in the viewport by one of their [values](particles.md#values), as on [particles](particles.md), for example `age` from blue to red over two seconds. Only the drawing.

When you set a **From** above its **To**, the **To** moves up with it, and the other way round.

Under the rows the tab says how many particles there are at the frame shown, or why the whitewater makes nothing (for example when its liquid is switched off).

## Tips

- Too little whitewater: raise the two rates first, then lower **Speed From** and **Speed To**.
- Whitewater everywhere, even on calm water: raise **Speed From**, or raise **Crest Sharpness From**.
- A finer liquid (a smaller **Resolution**) makes more and finer whitewater, because there are more voxels to make it.
- Each point carries which kind it is, the way a [Particles](particles.md) item's points carry which mesh they show. An [Instancer](../duplicate/index.md) with the Whitewater item as its point source and three meshes shows the first on spray, the second on foam and the third on bubbles. Give each mesh its own material to shade the three kinds differently in a render.
- Every point carries `kind` (0 spray, 1 foam, 2 bubble), so **Only Where** on a [Particle Surface](particle-surface.md) or an Instancer can take one kind from the same item: a surface with `kind` from 1 to 1 wraps the foam while an Instancer with `kind` from 0 to 0 puts droplets on the spray.
- A [Particle Surface](particle-surface.md) can wrap whitewater like any other points.
- Bodies of the solver keep whitewater out when the liquid's **Collide** is on: spray that hits a still body is gone, foam and bubbles stay in front of it. A moving body pushes whitewater ahead and takes it along, so a paddle or a ship's bow throws spray instead of swallowing it.

## Forces on whitewater

[Forces](rigid-body-physics.md#push-bodies-with-forces) push spray and bubbles: a Wind or a Turbulence blows spray sideways, a Smoke Flow carries it with the smoke's air. Foam rides the liquid, so forces leave it alone. A force whose **All Dynamic Bodies** is off pushes the whitewater only when the Whitewater item is switched on in its list; switch only the Whitewater item on to blow the spray without pushing the liquid. **Scale by Value** reads the whitewater's values, so a force can push only the spray a rule marked. With **Ignore Mass** off a whitewater particle weighs about half a milligram, so a force in newtons hurls it: keep **Ignore Mass** on.

## Rules, mist and emitters

Whitewater particles work like other simulated elements:

- New whitewater takes the values of the liquid it is made from, the mean of the liquid particles around it. Spray from a liquid whose blue part a rule marks `blue` carries `blue` too, as a mix where the two meet.
- A [rule](simulation-rules.md) can target the Whitewater item. It reads `@x`, `@vy`, `@speed`, `@age`, `@id`, your own values, `@kind`: 0 for spray, 1 for foam and 2 for bubbles, and `@depth`: how far below the liquid's surface the particle is, in metres, 0 at the surface and below 0 in the air. `@depth` reaches only about three and a half liquid voxels either way (14 cm at a resolution of 4 cm) and reads that limit further away, so it tells you what is near the surface wherever the surface is, also when the liquid rises. It can set your own values, the velocity (`vx`, `vy`, `vz`) and `remove`. `@kind` follows where the particle is, so setting it does nothing.
- A [smoke source](smoke-and-fire.md) can **Emit From** the Whitewater item. With **Emit by Value** only the particles whose value is above 0 make smoke.
- A [Particles](particles.md) emitter with the shape **Element Values** can have the Whitewater item as **Elements From**. With **Inherit Values** the new particles get the whitewater's values, `kind` among them.

The values show on the Whitewater item's points as weight maps, so a shader can read them.

**Spray that turns into mist (a waterfall):**

1. Let a liquid fall over an edge and add whitewater to it.
2. Add a Smoke Domain around the fall and a smoke source with **Emit From** set to the Whitewater item and **Emit by Value** set to `mist`. Mist is thin: give the source a high **Density** (20 to 50), a little **Temperature** (20 to 50 K) so it rises, and **Inherit Motion** about 0.5 so it rolls outward.
3. Add two rules on the Whitewater item: set `mist` to `1` when `@kind == 0 && @vy > 0 && @depth > -0.1` (spray thrown up just above the water where it lands, wherever the pool's surface is as it fills), and set `remove` to `1` when `(@mist > 0.5 && @age > 0.4) || @age > 1.5`. The second part takes out all whitewater after 1.5 seconds: foam and bubbles stirred in a filling pool otherwise stay, and the count keeps growing. With it the count settles at about what the rates make in 1.5 seconds; lower **Wave Crest Rate** and **Trapped Air Rate** or the age for fewer.
4. Add a Turbulence force on the smoke so the mist drifts. The first mist can look blocky for a few frames; a **Radius** on the source of at least one and a half of the Smoke Domain's voxels and the Turbulence soften it.

The spray thrown off the landing turns into fine mist that billows up and outward, while the spray riding the falling sheet stays droplets. A rule like `remove` to `1` when `@kind == 1 && rand() < 0.02` makes foam fall apart bit by bit.

## Scripts

`operandi.physics.whitewater.add` (on the selected liquid) and `operandi.physics.whitewater.set attr:<setting> value:<v>` (enable, source, waveCrestRate, trappedAirRate, waveCrestFrom, waveCrestTo, trappedAirFrom, trappedAirTo, speedFrom, speedTo, foamLifetimeFrom, foamLifetimeTo, buoyancy, bubbleDrag, sprayDrag, maxParticles, seed, size, sizeRandom, showSpray, showFoam, showBubbles). `operandi.physics.query` lists the whitewaters under `whitewaters`.

## Good to know

- Whitewater is saved in the scene's simulation cache (`.opsim`) with the liquid.
- **Show Spray**, **Show Foam** and **Show Bubbles** are one choice for the whole item; to show the kinds differently in different places, use **Only Where** instead.
- A smoke source and an emitter read the whitewater of the frame just made. A rule on whitewater that reads smoke reads the smoke of the frame before, like every rule.
- Rules on whitewater run once a frame, not every substep.
- Names, defaults and ranges are Operandi's own and may still change.

## Related

- [Sand, snow, soil and liquids](sand-snow-liquids.md)
- [Particle Surface](particle-surface.md)
