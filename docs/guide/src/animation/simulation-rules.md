<!-- Operandi User Guide: Simulation rules. Provisional names: PHYS-Q30, PHYS-Q40, PHYS-Q41, PHYS-Q42, PHYS-Q43, PHYS-Q44, PHYS-Q48, PHYS-Q49, PHYS-Q58. -->
<!-- requires-feature: physics -->
# Simulation rules

A **rule** changes particles, the points of a Material Body, the points of a cloth, dynamic bodies or constraints while the simulation runs. Once a frame, on every particle or point where its condition holds, it sets one value. With rules and [values](particles.md#values), one setup can wake grains where a glowing tip passes, push hot particles up, count how long something has burned, or take particles out when they fall too far.

Rules belong to a Dynamics Solver. Select the solver; its **Rules** section lists them. Click **Add Rule** to add one.

| Row | What it does |
|---|---|
| **Rule 1**, **Rule 2**… | Turns the rule on or off. The ✕ deletes it. |
| **Target** | The Particles item, the Material Body (liquids too), the cloth, the [Whitewater](whitewater.md#rules-mist-and-emitters), the dynamic body or the constraint it changes. Pick the Dynamics Solver itself for all its dynamic bodies. |
| **When** | The condition. Empty means everywhere. |
| **Set** | The value it sets: a name such as `sleep`, `stick`, `remove`, a particle's `radius`, `cohesion` (sand and soil, and particles that stick to each other), sand's `swell`, a liquid particle's `density` and `viscosity`, a cloth's `inflate`, `stiffness`, `pin`, `goal`, a body's `active` and `goal`, a constraint's `enabled` or `motorSpeed` (see [Rules on constraints](#rules-on-constraints)), or one of your own, or `vx`, `vy`, `vz` for the speed along an axis. |
| **To** | The new value. |
| **Every Substep** | Runs the rule after every small step of the solver instead of once a frame. Only for rules on particles. |

Type in **When** or **To** and press Enter. Rules run in their order, so a later rule sees what an earlier one set. A rule the solver can't run (no target, a name `near()` or `dist()` can't find) is listed on the solver's tab and left out.

## Writing conditions and values

**When** and **To** are small formulas worked out for every particle or point:

- `@name` reads one of its values: `@heat`, `@sleep`, `@stick`. A value it doesn't have yet is 0 (`stiffness` is 1). `@torn` is 1 on a cloth point whose cloth has torn there. `@pushedX`, `@pushedY` and `@pushedZ` are the push another cloth gave a cloth point in the frame before (N·s), which it takes in the next.
- `@hit` is 1 while the particle or point touches a body at the end of the frame, else 0. `@hitX`, `@hitY`, `@hitZ` are where on the body it touches, `@hitNX`, `@hitNY`, `@hitNZ` the way out of the body there, and `@hitSpeed` how fast it moves against the body. Only a target whose rules read one of them gets them. A touch that starts and ends between two frames is missed.
- `@cohesionLoad` is how hard a sticky particle was pulled against its **cohesion** in the frame, as a share of what it holds: 0.5 hangs at half its strength, above 1 it slipped. A rule such as **When** `@cohesionLoad > 0.8`, **Set** `cohesion`, **To** `0` lets a clump break apart for good once it is loaded too hard, instead of sticking again when it touches. Only items with a sticky particle get it.
- `@x`, `@y`, `@z` are where it is, `@vx`, `@vy`, `@vz` how fast it moves along each axis, `@speed` how fast it moves, `@age` how many seconds a particle has lived, `@id` its number.
- `frame`, `time` (seconds), `dt` (seconds per frame) and `pi`.
- `near(Ember)` is the distance to the item named Ember, which may be animated. When this solver simulates Ember, it is measured to where the simulation has it: a dynamic body where it is now, and a cloth or soft body moved as the middle of its points has moved since the start. Put names with spaces in quotes: `near("Big Ember")`.
- `posx(Ember)`, `posy(Ember)`, `posz(Ember)` are where that item is, for a target such as a cloth's `pinX` (see [Cloth](cloth.md#values-the-cloth-reads)).
- `rand()` is a random number from 0 to 1, different for each particle and each frame, the same every time you simulate.
- `density(Steam)`, `temperature(Steam)` and `fuel(Steam)` are what the [Smoke Domain](smoke-and-fire.md) named Steam holds where the particle or point is; `flowx(Steam)`, `flowy(Steam)`, `flowz(Steam)` are how fast its air moves there, in m/s. Outside the domain they are 0. See [Reading smoke and bodies](#reading-smoke-and-bodies).
- `dist(Pan)` is how far the particle or point is from the surface of the body named Pan, in metres, below 0 inside it. It names a rigid body; for a cloth or soft body, use `near()`.
- `depth(Beer)` is how far under the surface of the liquid named Beer the particle or point is, in metres, below 0 above it; `flowx(Beer)`, `flowy(Beer)`, `flowz(Beer)` are how fast the liquid flows there, 0 outside it.
- `around(@burn, 0.05)` is the largest `burn` among the other particles or points of the same target within 0.05 m (0 when there are none). This is how something spreads from neighbour to neighbour: fire along a cloth, a glow through a heap of grains. The distance is a plain number.
- `+ - * / % ^`, brackets, and `abs`, `min`, `max`, `clamp(x, low, high)`, `sqrt`, `sin`, `cos`, `floor`, `smoothstep(low, high, x)`, `if(condition, then, otherwise)`.
- Comparisons `<`, `<=`, `>`, `>=`, `==`, `!=` give 1 or 0; join them with `&&` (and), `||` (or), `!` (not).

## Rules on constraints

A rule whose **Target** is a constraint changes that constraint's settings from the next frame on. It sees the constraint where its pivot is on Body A (`@x`, `@y`, `@z`, and `near()` from there), and these values, which start as the constraint's own settings:

| Value | What it is |
|---|---|
| `enabled` | 1 while the constraint holds, 0 while it is off. |
| `motorSpeed`, `motorStrength` | The motor's speed (radians or metres per second) and its most torque or force. Above 0 strength the motor drives; 0 switches it off. |
| `target`, `stiffness`, `damping` | A spring's rest length, or the target of a Custom axis's spring, and how hard it pulls and how quickly it settles. |
| `lower`, `upper` | The limits. Both have to be numbers for a limit; a constraint without limits starts at minus and plus infinity. |

The values act on the constraint's moving axis: a hinge's turn, a slider's slide, a spring's length, and on a Custom constraint the first axis with a drive (or the first one that isn't locked). Radians and metres, not degrees. A keyed setting that changes from one frame to the next replaces the rule's value on that frame. Values that aren't numbers, and limits upside down, leave the setting as it was. Bonds can't be the target.


- Sleeping grains fall where a glowing tip passes: give the emitter `sleep` 1, then **When** `near(Tip) < 0.02`, **Set** `sleep`, **To** `0`.
- Hot particles rise: **When** `@heat > 0.5`, **Set** `vy`, **To** `2`.
- A burn timer: **Set** `burnt`, **To** `@burnt + dt`. Then a second rule takes the particles out after two seconds: **When** `@burnt > 2`, **Set** `remove`, **To** `1`.
- Count how often grains land: **When** `@hit > 0 && @was == 0`, **Set** `landings`, **To** `@landings + 1`, followed by **Set** `was`, **To** `@hit`.
- Some particles stick, at random: **When** `rand() < 0.3 && @age < dt`, **Set** `stick`, **To** `1`.
- A crane lets go of its load over the drop point: target the rope's last constraint, **When** `near(Drop) < 0.5`, **Set** `enabled`, **To** `0`.
- A motor brakes after three seconds: target the hinge, **When** `time > 3`, **Set** `motorSpeed`, **To** `@motorSpeed * 0.9`.
- Fire spreads along a cloth: **Set** `burn`, **To** `max(@burn, around(@burn, 0.05))`, after a first rule that lights one point. [Cloth](cloth.md#values-and-burning) shows a whole burning flag.

Particles a rule changes are simulated on the processor, not the graphics card. A liquid takes rules too: they run on its particles after each frame, `remove` takes particles out, and a rule's `vx`, `vy`, `vz` go into the liquid's flow. A particle the liquid adds to fill itself between frames takes the values of the particle nearest it; one that a source adds starts with the liquid's given values. A liquid particle's `density`, in kg/m³, makes that part of the liquid heavier or lighter than the liquid's own **Density**, so oil floats on water in one liquid: **Set** `density`, **To** `if(@y < 0.1, 800, 1000)` once, with **When** `@density <= 0`. The light part rises through the heavy part. Rising stirs the two together; the liquid's **Separation** unmixes them again into a clean layer, and its **Interface Tension** pulls the border between them smooth and round (see [Sand, snow and liquids](sand-snow-liquids.md)). A liquid particle's `viscosity`, in Pa·s, makes its part thicker or thinner than the liquid's own **Viscosity**, so honey stays thick inside water. For both, 0 means the liquid's own. On a cloth, `@age` is 0 and `@id` is the point's number in the mesh.

## Reading smoke and bodies

A rule can read what is around its particles, points or bodies:

- **Smoke**: `density()`, `temperature()`, `fuel()` and `flowx()`, `flowy()`, `flowz()` name a Smoke Domain of the same Dynamics Solver. The smoke moves after everything else in a frame, so a rule reads the smoke of the frame before; at the first frame there is none yet. A body in a domain whose **Collide** is on keeps the smoke out of itself, so it reads no smoke at its own centre.
- **Bodies**: `dist()` names a rigid body of the same solver (static, keyed or dynamic). It is measured to where the body is in this frame, to the nearest of its collision shapes.
- **Liquids**: `depth()` and `flowx()`, `flowy()`, `flowz()` name a liquid of the same solver. Depth is measured to the nearest air, not to the walls of the liquid's box. The liquid moves after the other solvers, so particles, cloth and sand read the liquid of the frame before; a rule on the liquid reads it as it just moved.

Examples:

- A match head lights where the flame is hot: **When** `temperature(Flame) > 400`, **Set** `burning`, **To** `1`.
- Embers drift with the smoke: **Set** `vx`, **To** `@vx + flowx(Smoke) * dt * 4`, and the same for `vy` and `vz`.
- Kernels heat up on a hot pan: target the solver, **Set** `heat`, **To** `@heat + dt * (dist(Pan) < 0.004)`.
- Bubbles rise to the top of a glass of beer and stop there: on the bubbles, **Set** `under`, **To** `depth(Beer) > 0`, and a Directional force up with **Scale by Value** `under`.
- Grains near a wall glow: **Set** `glow`, **To** `1 - smoothstep(0, 0.05, dist(Wall))`.

## Making new particles

A rule can't make elements itself, but it can set a value that an **Element Values** emitter reads: the emitter makes new particles where that value is above 0, and they can take the element's values (see [Particles born from elements](particles.md#particles-born-from-elements)). Rules read `@generation` to tell new particles from the ones they came from. Examples:

- Sparks where particles land: **Set** `burst`, **To** `@hit`.
- Ash from a burning flag: on the cloth, **Set** `ash`, **To** `@burning * 0.2`.
- Steam from a kernel that pops: on the body, **Set** `steam`, **To** `@popped`.

## Every substep

A rule runs once a frame, after the solver's small steps (substeps) for that frame. A fast particle can pass a place between two frames without a rule ever seeing it there. Turn on **Every Substep** and the rule runs after each substep instead: `dt` is then the substep's length and `time` the moment within the frame, so `@clock + dt` still counts seconds. Use it for particles that must react at once: sparks that stop the moment they pass a plate, or a speed limit that holds within the frame. Every-substep rules cost more and keep their particles off the graphics card. They read `@hit` from the end of the frame before. Script: `operandi.physics.rule.set index:1 attr:everySubstep value:on`.

## Forces that push only some

A force's **Scale by Value** row (see [Rigid-body physics](rigid-body-physics.md#push-bodies-with-forces)) names a value: the force then pushes each particle, cloth point, grain, liquid particle or dynamic body by that value, from 0 to 1. A rule decides where:

- Hot smoke particles rise, cold ones don't: a Directional force up with **Scale by Value** `hot`, and a rule **Set** `hot`, **To** `smoothstep(0.2, 0.8, @heat)`.
- A leaf blower only reaches what it touches first: **Set** `blown`, **To** `max(@blown, near(Blower) < 0.5)`.
- Only grains that are on the ground get swept: **Set** `swept`, **To** `@hit`.

## Rules on bodies

A rule whose target is a dynamic body, or the Dynamics Solver for all of them, runs once a frame on each body, after the bodies move and before particles, cloth and sand meet them. `@x`, `@y`, `@z` are where the body is, `@vx`, `@vy`, `@vz` how fast it moves; setting `vx`, `vy` or `vz` gives the body that speed. `@id` is the body's item number, `@age` is 0. Two names move bodies:

| Value | What the body does |
|---|---|
| `active` | Below 0.5 the body is held where it is, as if keyed, until a rule sets it back to 1 (it starts at 1). Held bodies still push others. |
| `goal` | From 0 to 1, how much of the way the body moves each frame to `goalX`, `goalY`, `goalZ`; an axis without one keeps the body's start place. 1 holds it there. |

Examples:

- A crate hangs until frame 50: target the crate, **Set** `active`, **To** `if(frame < 50, 0, 1)`. (With **When** `frame < 50` and **To** `0` it would never be let go: a value keeps what a rule last set.)
- Balloons on strings: target the solver, **Set** `goal`, **To** `0.1`, then **Set** `goalY`, **To** `3`. Each body drifts up to 3 m above the ground and stays near its start on the ground plan.
- A body jumps when a marker passes: **When** `near(Marker) < 0.5`, **Set** `vy`, **To** `5`.

A body's values are cached with the simulation, so a resumed simulation carries on with them. Bodies have no Values section yet: every name starts at 0 (`active` at 1).

## Scripts

`operandi.physics.rule.add target:<item> when:"@y > 1" set:heat to:1` adds a rule, `operandi.physics.rule.set index:1 attr:to value:"@heat + dt"` changes one part (`enable`, `target`, `when`, `set` or `to`), and `operandi.physics.rule.remove index:1` deletes it. `operandi.physics.query` lists every solver's rules under `rules`; `operandi.physics.rules item:<item>` lists only the rules that change that item, each with its solver and index. To check what the rules did, `operandi.physics.points item:<item> frame:<n>` reads the item's simulated points at a frame: how many, their box, average place and speed, the range and average of each value, and the points themselves (`every:10` lists every tenth, `limit:0` only the summary).

## Related

- [Particles](particles.md)
- [Sand, snow, soil and liquids](sand-snow-liquids.md)
- [Rigid-body physics](rigid-body-physics.md)
