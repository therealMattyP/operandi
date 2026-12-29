<!-- Operandi User Guide: Smoke and fire (physics stage 9). Provisional names and defaults: PHYS-Q21. -->
<!-- requires-feature: physics -->
# Smoke and fire

Operandi simulates smoke and fire in a box of air called a **Smoke Domain**. **Smoke sources** put smoke and heat into it, and **fire sources** add fuel that burns once it is hot enough. Hot air rises, swirls and flows around rigid bodies, and cloth, particles, sand and liquid moving through it push it aside and stir it. Every simulated frame is written as an OpenVDB (`.vdb`) file, the format most other programs use for smoke, and the domain shows it in the viewport.

Smoke belongs to a Dynamics Solver, like [rigid bodies](rigid-body-physics.md), [particles](particles.md), [cloth](cloth.md) and [sand, snow and liquids](sand-snow-liquids.md). The solver simulates and caches it with everything else.

## Make a fire

1. Model the burner, for example a small box or a log, or add a plain Locator.
2. Select it and choose **Animate > Dynamics > Smoke and Fire > Make Fire Source** (or **Make Smoke Source** for smoke without flames). If the scene has no Smoke Domain yet, one is added around it, a little below it. Its box and Voxel Size suit the size of the source: a 1 m box gets a 2 × 3 × 2 m domain with 5 cm voxels, a 10 cm candle one of 40 × 60 × 40 cm with 1 cm voxels.
3. Play, or click **Simulate**. Before the solver's start frame the domain is empty; after it, the smoke and flames show in the domain.

A mesh source emits from a thin shell around its surface (**Thickness**). A locator emits from a ball (**Radius**). A source can move: animate it and the smoke trails behind.

## The Smoke Domain

**Animate > Dynamics > Smoke and Fire > Add Smoke Domain** adds one under the selected item, or at the origin. The domain is a **VDB Volume** item, so its **Volume** tab sets how the smoke looks (Density Scale, Self Shadow, Emission for fire, colours). Its **Smoke Domain** tab sets how the smoke moves:

**Domain**
- **Voxel Size**: smaller is finer and much slower. Half the size is eight times the voxels. The tab shows how many voxels the box has, and **Frame Size** the memory a frame takes once smoke fills it; a domain may have up to 2048 × 2048 × 2048, and the Voxel Size can be as small as 0.1 mm. Only the voxels around the smoke cost time and memory, at most about 256 × 256 × 256 of them at once, so a large, fine domain is fine as long as the smoke in it stays small, like a match flame in a room-sized box. Past that, smoke that reaches the edge of what the solver can hold is gone. A source that needs more than that by itself makes no smoke in such a fine domain; use a larger Voxel Size.
- **Size**: the box is X and Z wide around the item, and Y high upward from it. Move the item to move the box. Scaling the item makes the box bigger too (Size times the scale) without stretching the smoke; turning the item doesn't turn the box.
- **Grow**: on, the box is only where the air starts. It grows with the smoke past its open sides, and a source may stand outside it. The boxes around the smoke can hold about 256 × 256 × 256 voxels together; past that, smoke that reaches their edge is gone. Off, the box stays as it is and smoke that leaves it is gone. Domains from scenes saved before this setting have it off.
- **Substeps**: the fewest steps per frame. The solver takes more on its own when the air moves fast.
- **Max Substeps** (4 by default): the most steps per frame, however fast the air, from 1 to 64. Fewer is faster; more follows fast smoke more finely.
- **CFL Number** (4 by default): fast air takes more steps, up to Max Substeps, so that no step moves it further than this many voxels (0.5 to 16). Higher is faster and coarser. Domains from scenes saved before these two settings keep 2 and 64, and with them their look and their speed; set 4 and 4 to make fast fire and smoke up to twice as fast.

**Air**
- **Buoyancy**: how fast hot air rises.
- **Weight**: how much thick smoke sinks.
- **Fade** and **Cooling**: how much smoke and heat are lost per second.
- **Swirl**: how many small curls are kept.
- **Collide**: rigid bodies, cloth, particles, sand and liquid block the smoke and push it as they move. A sheet swept through the smoke leaves a wake, a burst of particles drags a swirl behind it, and packed sand or water shoves it out of the way. Spray and loose grains that don't fill the air stir it without blocking it. Cloth, particles and Material Bodies with their own **Collide** off pass through without touching the smoke, and what a source of this domain emits from (**Emit From**) doesn't block its own smoke.
- **Closed Floor**: the floor is a wall the smoke spreads along. The other sides are open.

**Fire**
- **Ignition**: fuel this much hotter than the air catches fire.
- **Burn Mode**: what Burn Rate means. **Share of Fuel** (new domains): Burn Rate is the share of the fuel that burns each second, so rich fuel burns hard and the rest is carried on and fades. The flame then trails off its source and dims towards its tip, the way Burn Rate works in most fire tools. **Fixed Amount**: Burn Rate units of fuel burn each second until none is left. A source that adds less fuel a second than that burns all of it where it starts, so the fire is a glowing ball. Scenes saved before this setting burn this way and keep their look.
- **Burn Rate**, **Flame Heat** and **Flame Smoke**: how fast fuel burns, how much heat it makes, and how much smoke it leaves. With Share of Fuel, a lower Burn Rate makes a taller flame.
- **Expansion** (0 by default, up to 50): how much gas each unit of burnt fuel makes. Burning gas then swells: the flame balloons out, pushes the air around it away and folds at its edge, the way a real fire puffs up. 0 burns without swelling, as fires did before this setting. Start low: the gas made grows with **Burn Rate** too, so a fire that burns fast needs a much smaller Expansion, and too much turns a flame into a fireball. Swelling fire moves the air faster, so it takes more steps per frame (up to Max Substeps) and simulates more slowly.
- **Rich Limit** (0 by default): fuel this thick has no air left to burn with. A rich fire then burns only where the air mixes into its fuel: the flame is a thin, folded sheet around the fuel, the way a real flame looks, instead of a glowing cloud. Set it below the fuel in the fire's core, which is about the source's **Fuel** divided by **Burn Rate**; a smaller limit gives a thinner sheet. Thick fuel travels further before it burns, so the flame also gets taller. Air mixing in cools the fuel as much as it thins it, so if the fire doesn't catch, raise Rich Limit or the source's **Temperature**, or lower **Ignition**. 0 burns fuel wherever it is hot enough, as fires did before this setting.
- **Flame Life** (0 by default, seconds): how long the flame lasts once fuel burns. The air carries the flame on and it fades over that time, so the thin sheet where fuel burns shows as tongues and folds of flame trailing off the fire, and a burst of fuel becomes a filled fireball instead of a hollow shell. A few hundredths of a second suits a match or a candle; bigger fires take longer. Only the flame lasts: the fire's heat, smoke, swelling and air move exactly as without it. 0 shows the flame only where fuel burns in that step, as fires did before this setting.
- **Flame Speed** (0 by default, metres a second): how fast the flame moves on through fuel beside it. A burning voxel heats the cold fuel next to it until that catches too, so a layer of gas, a puddle of fuel or a trail of it lit at one end burns along from there, the way a flame runs through a gas cloud or down a fuse. About 0.4 m/s suits a gas in air and a few centimetres a second a slow fuse; the flame moves about that fast, a little slower on a coarse grid. It only lights fuel: how the fire burns, rises and swells once lit is as without it. 0 lets fuel catch only where the hot air reaches it, as fires did before this setting, so a still layer of fuel often burns only where it was lit.

## Smoke sources

The **Smoke Source** tab of a source sets:
- **Domain**: the domain it fills (Every Domain by default).
- **Density** and **Fuel**: smoke and fuel added per second.
- **Temperature**: how much hotter than the air it makes it.
- **Velocity**: the speed it blows at, in the item's own axes.
- **Thickness** (meshes) or **Radius** (locators).
- **Start** and **End**: the frames it emits during, or Auto.

## Smoke from a simulation

A source can emit from something the same Dynamics Solver simulates, where it is in each frame. In the **Emit From** section of the Smoke Source tab, pick the item:

- **Particles** or a **Material Body** (sand, snow, soil, slurry or liquid): smoke comes from a ball of **Radius** around every point. A particle's own size scales its ball, so big particles smoke more.
- A **Whitewater**: smoke comes from a ball of **Radius** around every spray, foam and bubble particle. With **Emit by Value** only the ones a rule marks emit, so spray can turn into mist.
- A **cloth**: smoke comes from a shell of **Thickness** around the cloth as it hangs or blows.
- A **rigid body**: the source's own ball or mesh rides the body, from where it sits on the body at the start frame. Put a small source at the tip of a falling or tumbling object to trail smoke from it.

**Itself** (the default) emits from the source's own ball or mesh, as before.

**Inherit Motion** (0 to 1) lets the air take that share of the motion of what it emits from, on top of **Velocity**. At 0 the smoke is left where it was made; at 1 it starts off moving with the particles, cloth or body.

**Emit by Value** names a [simulation value](particles.md#values) of the particles, Material Body points or cloth points: each one emits as much as that value says, from 0 (none) to 1 (fully). Set it with a [rule](simulation-rules.md), for example `fire` on the points of a cloth that burn right now, and the flames move with the burning edge. A cloth triangle emits as much as its three corners on average, and burnt cloth (**remove**) emits nothing. Leave the field empty to emit from all alike. A liquid emits by the values a rule sets on its particles, and so does [whitewater](whitewater.md#rules-mist-and-emitters): a rule can mark its spray as `mist`.

When the picked item isn't simulated by the source's solver, the Dynamics Solver tab says so and the source emits nothing. Between two frames the smoke follows points along their own speed, so fast particles leave an unbroken trail.

## VDB files

While you play or scrub, each simulated frame is written into a temporary folder the first time it is shown. Operandi removes the folder when it quits; what a crash leaves there is removed two days later, the next time smoke is shown. The viewport keeps the last loaded frame visible while it reads a new one from the same simulation. Nothing is saved in the scene.

With **Temperature Grid** set to **(automatic)**, the simulation uses its `flame` grid, so only burning fuel emits light. To make hot smoke glow too, select the domain and run `item.channel name:vdbTemperatureGrid value:temperature`.

**Export VDB Sequence…** on the Smoke Domain tab writes every simulated frame into a folder you pick, as `<domain>/<domain>.0001.vdb` and so on. Each file has `density`, `temperature`, `flame` and `fuel` grids. You can open the files in other programs that support OpenVDB or in a VDB Volume item with **Sequence** on.

## Animate and wire the settings

A Smoke Domain's settings (`smokeBuoyancy`, `smokeSwirl`, `smokeBurnRate`…) and a source's (`smokeSourceDensity`, `smokeSourceFuel`, `smokeSourceTemperature`…) are channels: key them, set them with `item.channel`, or map them on the item's node in the **Schematic**. Keyed values are read at the solver's **Start Frame**. A source's frame range and **Emit From** aren't channels.

## Let the smoke push things

Choose **Animate > Dynamics > Forces > Add Flow Force**. It reads the selected Smoke Domain, or the scene's first; pick another in its **Flow Source** row. Particles, cloth, sand, snow, liquid and dynamic bodies inside the domain then move with its air: sparks rise with a flame, ash drifts off in the smoke, a jet blows a cloth aside. See [forces](rigid-body-physics.md#push-bodies-with-forces) for its settings. The smoke itself doesn't feel what it pushes.

## Scripts

- `operandi.physics.smoke.add`
- `operandi.physics.smoke.source type:smoke` (or `type:fire`)
- `operandi.physics.smoke.set attr:<setting> value:<v>` for domains
- `operandi.physics.smoke.sourceSet attr:<setting> value:<v>` for sources
- `operandi.physics.smoke.remove`
- `operandi.physics.smoke.export folder:<folder>`

`operandi.physics.query` lists them under `smokeDomains` and `smokeSources`.

## Good to know

- Smoke runs on every core of the CPU and gives the same result every time. With **Compute** set to **Graphics Card** on the Dynamics Solver, the smoke's motion and the air's pressure are worked out on the graphics card; the result then lands very close to the CPU's, and is the same every time on the same machine.
- The solver works only in a box around the smoke and the sources that are on, and the box grows as the smoke spreads. A big domain with a small fire costs about the time and memory the fire needs, and with **Grow** on you don't have to size it for the plume. Outside that box the air stands still. Fires that stand well apart (about 16 voxels of clear air or more between them) each get a box of their own, so the empty space between them costs nothing; they join one box when their smoke comes close, and only then feel each other's air.
- Rigid bodies, cloth, particles, sand and liquid move the air, but the air moves them only through a **Flow** force (see [Let the smoke push things](#let-the-smoke-push-things)). With **Collide** on, cloth, particles, sand and liquid fill the voxels they are in, so a Flow force reads the air just past them, where the wind still blows; a point deep inside a liquid feels no wind.
- Final renders in Cycles (**F9**, **Render Range**) include the smoke and fire as the domain's VDB Volume shows them (see [VDB Volumes](../reference/vdb-volumes.md)). The Preview and the Cycles viewport don't show them yet; for those, or for another program, export the VDB sequence.
- Names, defaults and ranges are Operandi's own and may still change.
