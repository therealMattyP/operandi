<!-- help-ids: physics.ocean ; template: tool ; since: 0.1.2 -->
<!-- requires-feature: physics -->
# Ocean

The **Ocean** operator turns a flat mesh into open sea: rolling swell, wind waves, sharp crests and foam where the crests break. The waves move with time, so playing the timeline plays the sea. A [Water force](#float-things-on-it) makes bodies float on it and ride its waves.

The sea is worked out from a wave spectrum, the way oceanographers describe real seas, so a stronger wind gives longer, higher and faster waves without you having to set them one by one.

## Make a sea

1. Add a plane with plenty of segments (for example 200 × 200 over 100 m). Every vertex moves, so more segments show smaller waves.
2. In its Mesh Stack, choose **Add Operator ▸ Deformers ▸ Ocean**.
3. Play the timeline.

The sea stays put in the world: moving the plane shows another part of the same sea instead of carrying the waves along. Raise or lower the plane to set the water level.

## The Ocean settings

**Waves**
- **Tile Size**: the sea repeats every this many metres. Bigger hides the repeat but needs a higher **Resolution** for the same detail.
- **Resolution**: how many waves fit across a tile, per side. 256 is a good start; 512 and 1024 are slower.
- **Tiles**: 1 to 4 tiles of different sizes laid over each other. Each one adds shorter waves and hides the repeat of the others.
- **Spectrum**: **Pierson-Moskowitz** is a sea that the wind has fully built, **JONSWAP** (the default) a sea still growing over **Fetch**, **TMA (shallow)** the same over shallow water.
- **Wind Speed (m/s)** and **Wind Direction**: the wind that made the waves. 5 is a light breeze, 10 a fresh one, 20 a gale.
- **Fetch**: how far the wind has blown over open water. Short fetch gives short, steep waves.
- **Peak Sharpness**: how much the waves bunch around one length. 1 is a broad mix, 3.3 a typical sea, 7 a very regular one.
- **Swell**: how much the waves line up behind each other. 0 is a confused sea, 1 long lines of swell.
- **Waves Against Wind**: how much of the sea runs against the wind.
- **Chop**: how far the crests lean together and sharpen. 0 gives round waves, 1 natural ones; too much folds them over.
- **Height Scale**: multiplies the wave height.
- **Shortest Wave**: waves shorter than this are left out.
- **Water Depth (0 deep)**: shallow water slows the waves and holds back the long ones. 0 is deep sea.

**Time**
- **Loop Length (s, 0 off)**: the sea repeats after this many seconds, so a render can loop. 0 never repeats.
- **Time Offset (s)**: starts the sea later or earlier.
- **Seed**: picks another sea with the same settings.

**Foam**
- **Foam Threshold**: how little a crest has to pinch before it foams (1 is a flat sea). Higher makes more foam.
- **Foam Softness**: how gently foam fades in above the threshold.
- **Foam Half-Life (s)**: how long foam lingers. After this many seconds half of it is gone. 0 shows only the foam on the crest right now.
- **Foam Build-Up**: how fast foam gathers on a crest.
- **Foam Map**: the weight map the foam goes to, 0 to 1 per vertex. Use it in a material to paint foam white.

Lasting foam drifts with the water and builds up over time. To show it at a frame, Operandi works out the few seconds before it, so the first scrub to a far frame takes a moment.

## Float things on it

A **Water force** makes dynamic bodies float: each body is lifted by the weight of the water it pushes aside, so a light crate rides high, a heavy one sits low and one denser than water sinks. It also drags them along with the water, so they bob, tip and drift on the waves.

1. Make the bodies dynamic ([Rigid-body physics](rigid-body-physics.md)).
2. Select the ocean plane and choose **Animate > Dynamics > Forces > Add Water Force**. With the plane selected, the force floats things on its sea.
3. Simulate.

Without an ocean, the force is flat water at the force item's height. Rotate the force and set **Current** to make the water flow along its Z axis.

| Row | What it does |
|---|---|
| **Water Surface** | The item whose Ocean operator makes the waves. None is flat water at the force's height. |
| **Strength** | Times the lift. 1 is true to life. |
| **Water Density** | How heavy the water is, in kg/m³. 1000 is fresh water, about 1025 sea water. |
| **Water Drag** | How strongly the water carries bodies along and calms their bobbing. 0 lets them bounce freely. |
| **Current** | Flat water only: how fast it flows, in m/s. |
| **All Dynamic Bodies** | Off, only the bodies switched on below float. |
| **Wake** | The floating bodies make waves of their own: rings where something drops in, a bow wave and a V-shaped wake behind a moving boat. They show on the ocean plane. |
| **Wake Size** | The wake is worked out over a square this wide, centred on the force item. Move the force to where things happen. |
| **Wake Cell** | The square's detail. Smaller shows finer ripples and takes longer; 0.25 m suits boats, 0.05 m small objects. |
| **Wake Damping** | How quickly the wake's waves die away. 0 lets them run until they reach the square's edge, where they fade. |

Script: `operandi.physics.force.add type:water`, then `operandi.physics.force.set attr:water value:<ocean item id>`, `attr:waterDensity`, `attr:waterDrag`, `attr:wake value:true`, `attr:wakeSize`, `attr:wakeCell` and `attr:wakeDamping`.

The wake's waves run as deep-water waves do (longer ones faster), but the bodies don't feel their own wake: a boat isn't slowed or rocked by the waves it makes. The wake shows on the ocean plane only where it has vertices, so give the plane enough segments near the bodies.

## Spray and foam

Breaking crests can throw particles: spray that flies off and falls back, and foam that floats and drifts.

1. Select the ocean plane and choose **Animate > Dynamics > Particles > Add Particles (Water Crests Emitter)**. The emitter covers a 40 × 40 m square around itself; move it to where the camera looks and set its **Size**.
2. Set **Crest Foam**: the sea emits where its foam is above this (0 to 0.99). Lower gives more spray. The Ocean operator's **Foam Threshold** decides how much of the sea foams at all (higher: more).
3. For foam that stays on the water, add a **Water force** on the same plane (as above) and make the particles lighter than water: a **Radius** of 0.05 m and a **Mass** of 0.1 kg is a fifth as dense. Spray that falls back then settles and drifts with the waves.
4. Simulate.

The emitter's **Rate** is particles a second if the whole square foamed, so only a share of it comes out. A [rule](simulation-rules.md) can tell spray from foam, for example by setting a value when a particle is near the water.

## Good to know

- Particles feel the sea but not the wake of floating bodies, and a Water Crests emitter emits from the sea's own foam only (not the lasting foam of **Foam Half-Life**).
- The bodies feel the sea that the Ocean operator shows, at the same time. Changing an Ocean setting makes the simulation out of date.
- In slow motion (the solver's **Time Scale** below 1) the sea keeps the scene's time, as an animated item does: the bodies still meet the waves drawn at each frame, and in simulated time the water moves faster.
- With the camera's **Motion Blur** on, a final render blurs the moving waves too.
- Floating is worked out from the body's shape, so a hollow boat floats only if its shape is closed. A body made of many parts floats part by part.
- A Shallow Water floats the bodies in it by itself, so it can't be picked as a **Water Surface**.
- The waves pass through bodies: a floating crate does not make ripples. Use [Sand, snow, soil and liquids](sand-snow-liquids.md) for water that splashes.

## Related

- [Rigid-body physics](rigid-body-physics.md)
- [Whitewater](whitewater.md)
- [Mesh Stack tool steps](../panels/mesh-stack-tool-steps.md)
