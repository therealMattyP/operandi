//! Physics: bodies, Dynamics Solvers, simulating and baking (one section
//! of `COMMANDS`, in table order; physics_commands.rs runs them). The map
//! has no physics commands: the names are Operandi's own placeholders.
use super::*;

const ITEM: JsonArg = jopt("item", "integer", "The item; default the selected items.");
const ONE_ITEM: JsonArg = jopt("item", "integer", "The item; default the selected one.");
const SHATTER_ARGS: &[JsonArg] = &[
    jopt("item", "integer", "The mesh; default the selected one."),
    jopt(
        "preset",
        "string",
        "A material to start from: glass, ceramic, ice, concrete or stone (pieces, pattern, break force and density); other arguments win.",
    ),
    jopt(
        "pieces",
        "integer",
        "How many pieces, 2 to 500; default 20.",
    ),
    jopt(
        "seed",
        "integer",
        "Another seed gives other pieces; default 1.",
    ),
    jopt(
        "pattern",
        "string",
        "uniform (default): pieces of about one size; impact: small pieces around impact, large ones away from it.",
    ),
    jopt(
        "impact",
        "any",
        "Where the impact pattern crowds its pieces: [x, y, z] in metres (world), or hit: where the mesh is first hit hard when the scene is simulated (sets pattern impact); default the mesh's middle.",
    ),
    jopt("glue", "boolean", "Bond neighbouring pieces; default true."),
    jopt(
        "breakForce",
        "any",
        "The bonds' Break Force: newtons of impact past the body's weight, or none to never break; default 500.",
    ),
    jopt(
        "minVolume",
        "number",
        "Leave out pieces smaller than this share of the mesh's volume, 0 to 0.5; default 0.0001.",
    ),
    jopt(
        "levels",
        "integer",
        "Secondary Shatter: 1 to 3; each level past the first breaks every piece again into subPieces bonded pieces, glued twice as strongly; default 1.",
    ),
    jopt(
        "subPieces",
        "integer",
        "How many pieces each piece breaks into on a deeper level, 2 to 50; default 6.",
    ),
    jopt(
        "crumbs",
        "integer",
        "Grains thrown off where a bond breaks (a Particles item with a Bond Breaks emitter), 0 to 1000; default 0 (none).",
    ),
];
const CLOTH_MAKE_ARGS: &[JsonArg] = &[
    jopt(
        "preset",
        "string",
        "cloth (default), softBody: Keep Shape 0.5, stiffer bend and stretch, or solidBody: Solid on with VBD (Cage on from 1000 points; closed meshes only).",
    ),
    ITEM,
];
const CLOTH_SET_ARGS: &[JsonArg] = &[
    jreq(
        "attr",
        "string",
        "enable, solver, mass, stretch, bend, strainLimit, tethers, pressure, drag, dragAlong, damping, gravityScale, collide, pushBodies, thickness, friction, selfCollide, substeps, shape, massPerLength, method, passes, solid, tetSize, density, stiffness, poisson, cage or value.",
    ),
    jreq(
        "value",
        "any",
        "The new value: a number, on/off, or an item id (solver; none for the first). SI units: mass kg/m², stretch and bend m/N, thickness m; strainLimit and pressure 0 for off; shape (Keep Shape) 0 to 1, massPerLength kg/m for lines; method xpbd or vbd; solid on fills a closed mesh with tetrahedra about tetSize m apart, with density kg/m³, stiffness (Young's modulus) Pa and poisson 0 to 0.49 (cage on: a coarse cage carries the mesh); value a number or none (with name).",
    ),
    VALUE_NAME,
    ITEM,
];
const CONTINUUM_MAKE_ARGS: &[JsonArg] = &[
    jopt(
        "type",
        "string",
        "sand (default), snow, soil, slurry (a thick liquid on the material-point solver), liquid (the FLIP solver) or jelly (an elastic solid: jelly, rubber, foam).",
    ),
    ITEM,
];
const CONTINUUM_SET_ARGS: &[JsonArg] = &[
    jreq(
        "attr",
        "string",
        "enable, solver, type, preset, resolution, domainMargin, domain, grow, velocity, gravityScale, collide, pushBodies, friction, frictionAngle, cohesion, stiffness, density, poissonRatio, criticalCompression, criticalStretch, hardening, bulkModulus, viscosity, splash, noSlip, openTop, apic, reseed, surfaceTension, liquidViscosity, liquidDensity, interfaceTension, separation, keepFull, keepFullStart, keepFullEnd, narrowBand, cfl, maxSubsteps, method, iterations, value, fillMesh, takeFrom, takeBy, colorBy, colorLow, colorHigh, colorFrom or colorTo.",
    ),
    jreq(
        "value",
        "any",
        "The new value: a number, on/off, a type word, [x, y, z] (velocity), auto or [minX, minY, minZ, maxX, maxY, maxZ] (domain), or an item id (solver; none for the first). SI units: resolution and domainMargin m, frictionAngle degrees, cohesion and stiffness Pa (0 the material's own), density kg/m³ (0 the material's own), poissonRatio 0 to 0.49, criticalCompression and criticalStretch shares of 1 (snow), hardening (snow), bulkModulus Pa (slurry) (these five: own for the type's own value), viscosity Pa·s (slurry), surfaceTension N/m, liquidViscosity Pa·s (0 to 10000) and liquidDensity kg/m³ (1 to 25000, water 1000), interfaceTension N/m (0 to 10) and separation s (0 to 10) between parts of different particle density, keepFull on/off, keepFullStart and keepFullEnd a frame or auto (liquid); splash 0 calm to 1 lively; narrowBand 0 (off) or 2 to 16 voxels; cfl 0.5 to 16 voxels a step and maxSubsteps 1 to 64 steps a frame (liquid); method mls or positionBased (sand, snow, soil, slurry); iterations 1 to 64 (positionBased); value a number or none (with name); fillMesh on/off, takeFrom the Particles item, Material Body or cloth a liquid takes in (none for nothing) and takeBy the value that turns them into liquid (none for none). colorBy (a value's name, or none), colorLow and colorHigh [r, g, b] 0 to 1, colorFrom and colorTo numbers: the viewport shows the points from colorLow at colorFrom to colorHigh at colorTo by that value (only the drawing). preset fills the type and every material value: drySand, gravel, fineSand, packedSnow, powderSnow, wetSnow, crustySnow, dampSoil, wetSand, clay, slurry, mud, honey or water.",
    ),
    VALUE_NAME,
    ITEM,
];
/// `name` of `attr:value` on the emitter and Material Body set commands.
const VALUE_NAME: JsonArg = jopt(
    "name",
    "string",
    "With attr:value: the simulation value's name, letters, digits and _ (stick, sleep, remove or one of your own); value none takes it away.",
);
const SURFACE_SET_ARGS: &[JsonArg] = &[
    jreq(
        "attr",
        "string",
        "enable, source, radius, voxelSize, reach, smoothing, useSizes, material, pointSmoothing, blobShape or stretch.",
    ),
    jreq(
        "value",
        "any",
        "The new value: a number, on/off, an item id (source), a material name or round/stretched (blobShape). SI units: radius and voxelSize m; reach is a multiple of the radius (1 to 8); smoothing is a pass count (0 to 50); pointSmoothing 0 to 1 (how far each particle moves to its neighbours' mean); stretch 1 to 8 (how much longer than wide a stretched blob may get).",
    ),
    ITEM,
];
const WORLD_ADD_ARGS: &[JsonArg] = &[
    jreq(
        "kind",
        "string",
        "The kind of simulation, by its name in this build (operandi.physics.query lists the World items and their kinds).",
    ),
    jopt(
        "links",
        "any",
        "The items it reads: an item id or a list of them; default the selected items.",
    ),
];
const WORLD_SET_ARGS: &[JsonArg] = &[
    jreq(
        "attr",
        "string",
        "enable, solver, links, or the name of one of its kind's settings.",
    ),
    jreq(
        "value",
        "any",
        "The new value: on/off for enable, a Dynamics Solver's id (or null for the scene's first) for solver, an item id or a list for links; for a setting, the value as its kind reads it (a number, a word, a list), or null to take the kind's default again.",
    ),
    ITEM,
];
const WHITEWATER_SET_ARGS: &[JsonArg] = &[
    jreq(
        "attr",
        "string",
        "enable, source, waveCrestRate, trappedAirRate, waveCrestFrom, waveCrestTo, trappedAirFrom, trappedAirTo, speedFrom, speedTo, foamLifetimeFrom, foamLifetimeTo, buoyancy, bubbleDrag, sprayDrag, maxParticles, seed, colorBy, colorLow, colorHigh, colorFrom or colorTo.",
    ),
    jreq(
        "value",
        "any",
        "The new value: a number, on/off or an item id (source: a liquid). SI units: the rates are particles a voxel makes a second (0 to 100000); the From and To of trappedAir and speed are m/s; waveCrest From and To are a crest's sharpness (0 flat, about 3 a thin sheet's edge); foamLifetime seconds; buoyancy times gravity (-100 to 100); the drags 1/s; maxParticles at most 16000000. A From above its To moves the To with it, and the other way round.",
    ),
    ITEM,
];
const SMOKE_ADD_ARGS: &[JsonArg] = &[jopt(
    "position",
    "array",
    "[x, y, z] in metres (world) for the middle of the domain's floor; default under the selected item, else the origin.",
)];
const SMOKE_SOURCE_ARGS: &[JsonArg] = &[
    jopt(
        "type",
        "string",
        "smoke (default) or fire (fuel that burns).",
    ),
    ITEM,
];
const SMOKE_SET_ARGS: &[JsonArg] = &[
    jreq(
        "attr",
        "string",
        "enable, solver, voxelSize, size, buoyancy, weight, fade, cooling, swirl, collide, closedFloor, grow, ignition, burnMode, burnRate, flameHeat, flameSmoke, expansion, richLimit, flameLife, flameSpeed, substeps, cfl or maxSubsteps.",
    ),
    jreq(
        "value",
        "any",
        "The new value: a number, on/off, [x, y, z] (size, m), or an item id (solver; none for the first). voxelSize m; buoyancy m/s² per kelvin; weight m/s² per density; fade and cooling share lost per second; ignition and flameHeat kelvin; burnMode proportional (burnRate is the share of the fuel burnt a second) or fixed (burnRate units a second); expansion 0 to 50 (gas made per unit of fuel burnt); richLimit the fuel too thick to burn, 0 (none) to 10000; flameLife seconds the flame lasts, 0 (only where fuel burns) to 10; flameSpeed metres a second the flame moves on through fuel beside it, 0 (it catches only from the hot air) to 20; substeps the fewest and maxSubsteps the most steps a frame (1 to 64); cfl 0.5 to 16 voxels a step.",
    ),
    ITEM,
];
const SMOKE_SOURCE_SET_ARGS: &[JsonArg] = &[
    jreq(
        "attr",
        "string",
        "enable, domain, density, temperature, fuel, velocity, radius, thickness, start, end, emitFrom, inherit or byValue.",
    ),
    jreq(
        "value",
        "any",
        "The new value: a number, on/off, [x, y, z] (velocity, m/s in the item's space), an item id (domain; none for every domain; emitFrom: a simulated Particles item, Material Body, cloth or rigid body, none for the source itself), or a frame or auto (start, end). density and fuel per second, temperature kelvin above ambient, radius and thickness m, inherit 0 to 1; byValue a simulation value's name (each element of what it emits from emits as much as that value, 0 to 1) or none.",
    ),
    ITEM,
];
const SMOKE_EXPORT_ARGS: &[JsonArg] = &[
    jreq(
        "folder",
        "string",
        "The folder the .vdb files go into, one subfolder per domain.",
    ),
    ITEM,
];
const CLOTH_PIN_ARGS: &[JsonArg] = &[
    jopt(
        "item",
        "integer",
        "The mesh; default the one whose points are selected.",
    ),
    jopt(
        "points",
        "array",
        "Point indices; default the selected points.",
    ),
    jopt("pinned", "boolean", "false unpins them; default true."),
];

const CLOTH_ATTACH_ARGS: &[JsonArg] = &[
    jopt(
        "item",
        "integer",
        "The cloth mesh; default the one whose points are selected.",
    ),
    jreq("body", "integer", "The rigid body item the points hang on."),
    jopt(
        "points",
        "array",
        "Point indices; default the selected points. With attached:false and no points, all of them come off.",
    ),
    jopt(
        "map",
        "string",
        "The weight map that holds them; default the body's map so far, or \"Attach <body>\".",
    ),
    jopt("attached", "boolean", "false takes them off; default true."),
];
const CLOTH_FREEZE_ARGS: &[JsonArg] = &[
    ITEM,
    jopt(
        "duplicate",
        "boolean",
        "Duplicate and Freeze: new mesh items take the shape, the cloths stay; default false.",
    ),
];
const SET_ARGS: &[JsonArg] = &[
    jreq(
        "attr",
        "string",
        "type, shape, massMode, density, mass, friction, bounce, margin, velocity, spin, sleep, asleep (start asleep until hit), reshape (the Mesh Stack runs on its shape after every frame), group, filter, size or solver.",
    ),
    jreq(
        "value",
        "any",
        "The new value: a word, a number, on/off, or [x, y, z] for velocity and spin. SI units (kg/m³, kg, m, m/s, rad/s); solver 0 is the scene's first solver.",
    ),
    ITEM,
];
/// The solver of the rule commands.
const RULE_SOLVER: JsonArg = jopt(
    "item",
    "integer",
    "The Dynamics Solver; default the selected one, else the scene's first.",
);
/// The rule's number, from 1.
const RULE_INDEX: JsonArg = jreq(
    "index",
    "integer",
    "The rule's number, from 1 (as the Solver tab and the query list them).",
);
const RULE_ADD_ARGS: &[JsonArg] = &[
    jopt(
        "target",
        "integer",
        "The Particles item, Material Body (liquids too), cloth, dynamic body or constraint (not a bond) it changes, or the Dynamics Solver for all its dynamic bodies.",
    ),
    jopt(
        "when",
        "string",
        "The condition, an expression; empty applies everywhere. Reads @name values, @x @y @z @vx @vy @vz @speed @age @id, frame, time, dt, pi, rand(), near(Item), around(@name, radius) (the largest @name among the other elements within radius m); compares with < <= > >= == !=, joins with && || !.",
    ),
    jopt(
        "set",
        "string",
        "The value it sets (letters, digits and _), or vx, vy, vz for the velocity; default heat.",
    ),
    jopt(
        "to",
        "string",
        "The new value, an expression like the condition (abs, min, max, clamp, sqrt, sin, cos, floor, smoothstep, if(condition, then, else)); default 1.",
    ),
    jopt(
        "everySubstep",
        "any",
        "on runs the rule after every substep instead of once a frame (rules on particles only); default off.",
    ),
    RULE_SOLVER,
];
const RULE_SET_ARGS: &[JsonArg] = &[
    RULE_INDEX,
    jreq(
        "attr",
        "string",
        "enable, target, when, set, to or everySubstep.",
    ),
    jreq(
        "value",
        "any",
        "The new value: on/off (enable, everySubstep), an item id or none (target), or the text (when, set, to).",
    ),
    RULE_SOLVER,
];
const RULE_REMOVE_ARGS: &[JsonArg] = &[RULE_INDEX, RULE_SOLVER];
const SOLVER_SET_ARGS: &[JsonArg] = &[
    jreq(
        "attr",
        "string",
        "enable, start, end, substeps, iterations, gravity, seed, checkpoint, timeScale, method or compute.",
    ),
    jreq(
        "value",
        "any",
        "The new value; start and end take a frame or auto (the scene's time range), gravity [x, y, z] in m/s², timeScale the simulated time per frame (1 real time, 0.1 ten times slower; 0.001 to 100), method rapier or avbd, compute cpu or gpu (particles on the graphics card).",
    ),
    jopt(
        "item",
        "integer",
        "The solver; default the selected one, else the scene's first.",
    ),
];

const CONSTRAINT_ADD_ARGS: &[JsonArg] = &[
    jopt(
        "type",
        "string",
        "fixed (glue), ball, hinge, slider, spring, bond or custom (each of the six axes set on its own); default fixed.",
    ),
    jopt(
        "bodyA",
        "integer",
        "The body that moves; default the first selected body.",
    ),
    jopt(
        "bodyB",
        "integer",
        "The body it is held to; default the second selected body, else the world.",
    ),
];
const CONSTRAINT_SET_ARGS: &[JsonArg] = &[
    jreq(
        "attr",
        "string",
        "type, bodyA, bodyB, limits, lower, upper, motor, motorSpeed, motorStrength, springEnd, restLength, stiffness, damping, breakForce, breakTorque, collide, enabled, follow (a constraint item to follow, or none) or followRatio; for a custom constraint also <axis>.<field>, axis moveX, moveY, moveZ, turnX, turnY or turnZ and field mode (free, locked, limited), lower, upper, drive (none, motor, spring), velocity, maxForce, target, stiffness or damping.",
    ),
    jreq(
        "value",
        "any",
        "The new value: a word, a number, on/off, an item id (bodyB 0 or world: the world) or [x, y, z] for springEnd. SI units (rad or m, rad/s or m/s, N·m or N, N/m); breakForce and breakTorque none or 0 never break, restLength auto keeps the start distance.",
    ),
    jopt(
        "item",
        "integer",
        "The constraint; default the selected ones.",
    ),
];

const FORCE_ADD_ARGS: &[JsonArg] = &[
    jopt(
        "type",
        "string",
        "directional, wind, radial, newton, drag, vortex, turbulence, surface, flow (a Smoke Domain's air) or water (floats bodies on flat water at the force, or on the picked Ocean item's sea); default directional.",
    ),
    jopt(
        "position",
        "array",
        "Where it goes, [x, y, z] in metres; default the middle of the selection, else the origin.",
    ),
];
const FORCE_SET_ARGS: &[JsonArg] = &[
    jreq(
        "attr",
        "string",
        "type, strength, ignoreMass, speed, softening, spinDrag, inward, frequency, octaves, seed, falloff, falloffSize, curve, invert, bodies, enable, surface, domain, byValue, water, waterDensity, waterDrag, wake, wakeSize, wakeCell or wakeDamping.",
    ),
    jreq(
        "value",
        "any",
        "The new value: a word, a number, on/off, [x, y, z] for falloffSize, a list of item ids it pushes (or all) for bodies: dynamic bodies, Particles, cloth, Material Bodies, liquids or Smoke Domains, a mesh item id (or none) for surface, a Smoke Domain item id (or none) for domain, a simulation value's name (or none) for byValue (the push on each particle, cloth point or grain is scaled by that value, 0 to 1), an item with an Ocean op (or none for flat water at the force) for water. SI units: strength in N (m/s² with ignoreMass; wind and flow 1/s; water × Archimedes' lift), speed m/s (water: the current along the force's Z axis), sizes m, waterDensity kg/m³, waterDrag 1/s; wake on/off makes the floating bodies' waves over a square wakeSize m wide around the force, wakeCell m cells, wakeDamping 1/s; softening is where a Surface force fades out near the surface.",
    ),
    jopt("item", "integer", "The force; default the selected ones."),
];
const SHAPE_ARG: JsonArg = jopt(
    "type",
    "string",
    "point, sphere, box, disc, surface (a mesh's polygons), impacts (where bodies hit), hits or deaths (of particles), breaks (where constraints break), elements (where elements have a value, by byValue); default point.",
);
const PARTICLES_ADD_ARGS: &[JsonArg] = &[
    SHAPE_ARG,
    jopt(
        "position",
        "array",
        "Where the emitter goes, [x, y, z] in metres; default the middle of the selection, else the origin.",
    ),
    jopt(
        "surface",
        "integer",
        "A surface emitter's mesh item; default the selected mesh.",
    ),
];
const EMITTER_ADD_ARGS: &[JsonArg] = &[
    SHAPE_ARG,
    jopt(
        "position",
        "array",
        "Where it goes, [x, y, z] in metres; default the middle of the selection, else the origin.",
    ),
    jopt(
        "surface",
        "integer",
        "A surface emitter's mesh item; default the selected mesh.",
    ),
    jopt(
        "system",
        "integer",
        "The Particles item it feeds; default the selected one, else the first.",
    ),
];
const PARTICLES_SET_ARGS: &[JsonArg] = &[
    jreq(
        "attr",
        "string",
        "enable, solver, radius, mass, drag, dragBySize, gravityScale, collide, bounce, friction, roll, dieOnHit, keepApart, pushBodies, displaySize, colorBy, colorLow, colorHigh, colorFrom, colorTo, maxParticles, prototypes or seed.",
    ),
    jreq(
        "value",
        "any",
        "The new value: a number, on/off, or an item id (solver; none for the first). SI units: radius m, mass kg, drag 1/s. colorBy a value's name (or none), colorLow and colorHigh [r, g, b] 0 to 1, colorFrom and colorTo numbers: the viewport shows the particles from colorLow at colorFrom to colorHigh at colorTo by that value (only the drawing).",
    ),
    jopt(
        "item",
        "integer",
        "The Particles item; default the selected ones.",
    ),
];
const EMITTER_SET_ARGS: &[JsonArg] = &[
    jreq(
        "attr",
        "string",
        "enable, system, type, size, surface, eventSystem (also what an elements emitter emits from: Particles, cloth, Material Body, body or the solver), byValue, inheritValues, minImpulse, rate, burst, start, end, speed, speedRandom, spread, inherit, lifetime, lifetimeRandom, particleSize, sizeRandom, spin, randomRotation or value.",
    ),
    jreq(
        "value",
        "any",
        "The new value: a word, a number, on/off, [x, y, z] for size, an item id (none to clear), a frame or auto for start and end, a value's name (none to clear) for byValue. Rate per second (per event for impacts, hits, deaths, breaks; per element and unit of the value for elements), speed m/s, spread degrees, lifetime s, spin rad/s; value a number or none (with name).",
    ),
    VALUE_NAME,
    jopt("item", "integer", "The emitter; default the selected ones."),
];

pub(super) const COMMANDS: &[Entry] = &[
    script("operandi.physics.makeDynamic", Items, "Makes the selected meshes and locators dynamic bodies the solver moves; adds a Dynamics Solver when the scene has none.")
        .on_editor(
            "Make the selected (or given) mesh and locator items dynamic rigid bodies, keeping the settings of items that already are bodies; adds a Dynamics Solver when the scene has none. One undo step.",
            &[ITEM],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.makeDynamic"),
    script("operandi.physics.makeKinematic", Items, "Makes the selected items kinematic bodies: they follow their own animation and push dynamic bodies.")
        .on_editor(
            "Make the selected (or given) mesh and locator items kinematic rigid bodies: moved by their animation, never by the solver, pushing dynamic bodies. One undo step.",
            &[ITEM],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.makeKinematic"),
    script("operandi.physics.makeCollider", Items, "Makes the selected items colliders: they never move and dynamic bodies hit them.")
        .on_editor(
            "Make the selected (or given) mesh and locator items static colliders that dynamic bodies hit. One undo step.",
            &[ITEM],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.makeCollider"),
    script("operandi.physics.remove", Items, "Takes the physics body off the selected items.")
        .on_editor(
            "Remove the physics body from the selected (or given) items; they are ordinary items again. One undo step.",
            &[ITEM],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.remove"),
    script("operandi.physics.set", Items, "Sets one physics body setting on the selected bodies.")
        .on_editor(
            "Set one setting of the selected (or given) physics bodies. One undo step.",
            SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.set attr:shape value:box"),
    script("operandi.physics.solver.add", Items, "Adds a Dynamics Solver item.")
        .on_editor(
            "Add a Dynamics Solver item and select it. One undo step.",
            &[],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.solver.add"),
    script("operandi.physics.solver.set", Items, "Sets one setting of a Dynamics Solver.")
        .on_editor(
            "Set one setting of a Dynamics Solver. One undo step.",
            SOLVER_SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.solver.set attr:substeps value:8"),
    script("operandi.physics.rule.add", Items, "Adds a simulation rule to a Dynamics Solver.")
        .on_editor(
            "Add a rule to a Dynamics Solver: once a frame, on every particle of a Particles item, point of a Material Body or point of a cloth where its condition holds, it sets a value or a velocity component. One undo step.",
            RULE_ADD_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.rule.add when:\"near(Ember) < 0.05\" set:sleep to:0"),
    script("operandi.physics.rule.set", Items, "Sets one part of a simulation rule.")
        .on_editor(
            "Set one part of a Dynamics Solver's rule: enable, target, when, set, to or everySubstep. One undo step.",
            RULE_SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.rule.set index:1 attr:to value:\"@heat + dt\""),
    script("operandi.physics.rule.remove", Items, "Deletes a simulation rule.")
        .on_editor(
            "Delete a Dynamics Solver's rule; the ones after it move up. One undo step.",
            RULE_REMOVE_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.rule.remove index:1"),
    script("operandi.physics.constraint.add", Items, "Adds a Dynamics Constraint between the two selected bodies, or one body and the world.")
        .on_editor(
            "Add a Dynamics Constraint (fixed, ball, hinge, slider, spring, bond or custom) joining body A to body B, or to the world when only one body is selected; it is placed between their centres with the world's axes (a hinge turns about its X axis) and selected. One undo step.",
            CONSTRAINT_ADD_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.constraint.add type:hinge"),
    script("operandi.physics.constraint.set", Items, "Sets one setting of the selected Dynamics Constraints.")
        .on_editor(
            "Set one setting of the selected (or given) Dynamics Constraints. One undo step.",
            CONSTRAINT_SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.constraint.set attr:breakForce value:5000"),
    script("operandi.physics.constraint.strength", Items, "Makes the selected bonds stronger or weaker, as much as the active falloff weighs each one.")
        .on_editor(
            "Multiply the Break Force and Break Torque of the selected bonds (or of every bond under or joined to the selected pieces or shattered group) by factor, as much as the active falloff weighs each bond's position: weight 1 takes the whole factor, weight 0 keeps the bond as it is. With no falloff every bond gets the whole factor. Reads Linear, Radial, Cylinder and Noise falloffs. One undo step.",
            &[ITEM, jreq("factor", "number", "What the break limits are multiplied by at full weight: below 1 weaker, above 1 stronger (0.001 to 1000).")],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.constraint.strength factor:0.25"),
    script("operandi.physics.glue", Items, "Glues the selected bodies that touch: a fixed constraint for each touching pair.")
        .on_editor(
            "Join every pair of the selected physics bodies whose bounding boxes touch (or are at most distance apart) with a fixed constraint; pairs glued already are skipped. One undo step.",
            &[jopt("distance", "number", "How far apart two bodies may be and still be glued, metres; default 0.001.")],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.glue"),
    script("operandi.physics.force.add", Items, "Adds a Dynamics Force (directional, wind, radial, newton, drag, vortex, turbulence, surface, flow or water) and selects it.")
        .on_editor(
            "Add a Dynamics Force of the given type at the middle of the selection (or position), its axis along world Y; it pushes every dynamic body of every solver until its falloff or body list says otherwise. One undo step.",
            FORCE_ADD_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.force.add type:wind"),
    script("operandi.physics.force.set", Items, "Sets one setting of the selected Dynamics Forces.")
        .on_editor(
            "Set one setting of the selected (or given) Dynamics Forces. One undo step.",
            FORCE_SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.force.set attr:falloff value:sphere"),
    script("operandi.physics.particles.add", Items, "Adds a Particles item with an emitter (point, sphere, box, disc, surface, impacts, hits, deaths, breaks or elements) and selects it.")
        .on_editor(
            "Add a Particles item (its points are the simulated particles) and a Particle Emitter of the given type at the middle of the selection (or position), shooting along world Y; a surface emitter emits from the selected mesh. Adds a Dynamics Solver when the scene has none. One undo step.",
            PARTICLES_ADD_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.particles.add type:disc"),
    script("operandi.physics.particles.set", Items, "Sets one setting of the selected Particles items.")
        .on_editor(
            "Set one setting of the selected (or given) Particles items. One undo step.",
            PARTICLES_SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.particles.set attr:bounce value:0.6"),
    script("operandi.physics.particles.replicate", Items, "Puts a Replicator on the selected Particles item: a copy of a selected mesh on every particle.")
        .on_editor(
            "Add a Replicator whose Point Source is the selected (or given) Particles item and whose prototypes are the other selected meshes; with several, each particle picks one (the item's Prototypes is set to their number). Copies turn and scale with their particles. One undo step.",
            &[jopt("item", "integer", "The Particles item; default the selected one.")],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.particles.replicate"),
    script("operandi.physics.replicas.freeze", Items, "Writes where an Instancer's simulated copies are now into its Point Source and ends its physics.")
        .on_editor(
            "Freeze Simulation on the selected (or given) Instancers that are physics bodies: each copy's point takes the place and turn the copy has at the current frame (its random offsets stay), and the Instancer stops being a body. One undo step.",
            &[ITEM],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.replicas.freeze"),
    script("operandi.physics.emitter.add", Items, "Adds a Particle Emitter feeding a Particles item and selects it.")
        .on_editor(
            "Add a Particle Emitter of the given type at the middle of the selection (or position), shooting along world Y, feeding the selected (or given, else the first) Particles item. One undo step.",
            EMITTER_ADD_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.emitter.add type:sphere"),
    script("operandi.physics.emitter.set", Items, "Sets one setting of the selected Particle Emitters.")
        .on_editor(
            "Set one setting of the selected (or given) Particle Emitters. One undo step.",
            EMITTER_SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.emitter.set attr:rate value:200"),
    script("operandi.physics.cloth.make", Items, "Makes the selected meshes cloth the solver moves; adds a Dynamics Solver when the scene has none.")
        .on_editor(
            "Make the selected (or given) meshes cloth: their polygons stretch, bend, fall and collide with the physics bodies, their lines (polylines, two-point polygons) hang as ropes, and points in their Pin map follow the item. preset:softBody starts them as soft bodies that keep their shape, preset:solidBody as solid bodies filled with tetrahedra. Adds a Dynamics Solver when the scene has none. One undo step.",
            CLOTH_MAKE_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.cloth.make"),
    script("operandi.physics.cloth.remove", Items, "Takes the cloth off the selected meshes.")
        .on_editor(
            "Take the cloth settings off the selected (or given) meshes; their Pin maps stay. One undo step.",
            &[ITEM],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.cloth.remove"),
    script("operandi.physics.cloth.set", Items, "Sets one setting of the selected cloth meshes.")
        .on_editor(
            "Set one setting of the selected (or given) cloth meshes. One undo step.",
            CLOTH_SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.cloth.set attr:pressure value:1.2"),
    script("operandi.physics.cloth.pin", Items, "Pins the selected points of a mesh (Pin map): they follow the item instead of the simulation.")
        .on_editor(
            "Pin (or with pinned:false unpin) the selected (or given) points of a mesh: weight 1 in its Pin weight map, which cloth reads. One undo step.",
            CLOTH_PIN_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.cloth.pin"),
    script("operandi.physics.cloth.attach", Items, "Attaches the selected points of a cloth to a rigid body: they move with it, and a dynamic body feels their pull.")
        .on_editor(
            "Attach (or with attached:false take off) the selected (or given) points of a cloth, rope or soft body to a rigid body item: weight 1 in a weight map the cloth names for that body. The points move with the body; a dynamic body is pulled by them in turn. Attached points stop being pinned, and a point hangs on one body only. One undo step.",
            CLOTH_ATTACH_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.cloth.attach body:12"),
    script("operandi.physics.cloth.freeze", Items, "Writes the simulated cloth at the current frame into its meshes and ends their cloth; duplicate:true makes new mesh items instead.")
        .on_editor(
            "Freeze Simulation on the selected (or given) cloth meshes: their points take the simulated shape at the current frame and the meshes stop being cloth. With duplicate (Duplicate and Freeze), each cloth gets a new mesh item with that shape and no cloth, the cloths stay as they are, and the new items are selected. One undo step.",
            CLOTH_FREEZE_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.cloth.freeze"),
    script("operandi.physics.continuum.make", Items, "Makes the selected closed meshes sand, snow, soil, liquid or jelly that the solver fills them with; adds a Dynamics Solver when the scene has none.")
        .on_editor(
            "Make the selected (or given) closed meshes sand, snow, soil, slurry, liquid or jelly: at the solver's start frame their inside fills with material points (liquid: FLIP particles) that fall, pile, splash and collide with the physics bodies inside a box around the mesh. The simulated frames show the mesh as one point per grain, which a Replicator can instance. A mesh that already is one changes type. Adds a Dynamics Solver when the scene has none. One undo step.",
            CONTINUUM_MAKE_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.continuum.make type:sand"),
    script("operandi.physics.continuum.remove", Items, "Takes the sand, snow, soil or liquid off the selected meshes.")
        .on_editor(
            "Take the material settings off the selected (or given) meshes. One undo step.",
            &[ITEM],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.continuum.remove"),
    script("operandi.physics.continuum.set", Items, "Sets one setting of the selected sand, snow, soil or liquid meshes.")
        .on_editor(
            "Set one setting of the selected (or given) sand, snow, soil or liquid meshes. One undo step.",
            CONTINUUM_SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.continuum.set attr:resolution value:0.03"),
    script("operandi.physics.shatter", Items, "Breaks the selected closed mesh into glued Voronoi pieces that come apart when hit hard enough.")
        .on_editor(
            "Shatter a closed mesh: Voronoi pieces of it (seeds placed evenly or crowded around an impact point) become Dynamic mesh items under a new group, and every two pieces that share a cut face are glued by a Fixed Dynamics Constraint with a Break Force. Cut faces get the material Shatter Inside. The mesh is hidden. Adds a Dynamics Solver when the scene has none. One undo step.",
            SHATTER_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.shatter pieces:30 pattern:impact"),
    script("operandi.physics.smoke.add", Items, "Adds a Smoke Domain: the box of air the solver fills with smoke and fire, shown as a VDB Volume.")
        .on_editor(
            "Add a Smoke Domain: a VDB Volume item whose box (Size wide and deep around it, Size high above it) the Dynamics Solver fills with smoke, heat and fire from the smoke sources. Every simulated frame is written as a .vdb file the volume shows. Adds a Dynamics Solver when the scene has none. One undo step.",
            SMOKE_ADD_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.smoke.add"),
    script("operandi.physics.smoke.export", Items, "Writes every simulated frame of the selected Smoke Domains as .vdb files.")
        .on_editor(
            "Write every simulated frame of the selected (or given, or every) Smoke Domain as an OpenVDB file sequence with density, temperature, flame and fuel grids: folder/<domain>/<domain>.0042.vdb. The scene doesn't change.",
            SMOKE_EXPORT_ARGS,
            crate::physics_commands::run,
        )
        .side_effect()
        .operandi()
        .example("operandi.physics.smoke.export folder:/tmp/smoke"),
    script("operandi.physics.smoke.remove", Items, "Takes the smoke settings off the selected domains and sources.")
        .on_editor(
            "Take the smoke settings off the selected (or given) Smoke Domains and sources; a domain stays a VDB Volume. One undo step.",
            &[ITEM],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.smoke.remove"),
    script("operandi.physics.smoke.set", Items, "Sets one setting of the selected Smoke Domains.")
        .on_editor(
            "Set one setting of the selected (or given) Smoke Domains. One undo step.",
            SMOKE_SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.smoke.set attr:voxelSize value:0.04"),
    script("operandi.physics.smoke.source", Items, "Makes the selected meshes or locators smoke or fire sources.")
        .on_editor(
            "Make the selected (or given) meshes or locators smoke sources (type:fire: fuel that burns once hot). A mesh emits from a shell around its surface, a locator from a ball. Adds a Smoke Domain under the first when the scene has none, and a Dynamics Solver. One undo step.",
            SMOKE_SOURCE_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.smoke.source type:fire"),
    script("operandi.physics.smoke.sourceSet", Items, "Sets one setting of the selected smoke sources.")
        .on_editor(
            "Set one setting of the selected (or given) smoke and fire sources. One undo step.",
            SMOKE_SOURCE_SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.smoke.sourceSet attr:fuel value:2"),
    script("operandi.physics.surface.add", Items, "Adds a Particle Surface: a mesh that wraps the selected particles, liquid or sand in a closed, smooth surface at every frame.")
        .on_editor(
            "Add a Particle Surface around each selected (or given) Particles item, sand, snow, soil or liquid mesh, or any mesh's points: a new mesh item that shows a closed, smooth surface around the simulated particles at every frame (a field from the particles, meshed on a voxel grid), so it renders, exports and freezes like any mesh. Radius and Voxel Size start from the source's particle size; the polygons take the source's material. Selects the new surface. One undo step.",
            &[ITEM],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.surface.add"),
    script("operandi.physics.surface.freeze", Items, "Freezes the selected Particle Surfaces: the surface at the current frame becomes their own mesh.")
        .on_editor(
            "Freeze the selected (or given) Particle Surfaces: the surface shown at the current frame becomes the item's own mesh and the item stops following the particles. Simulates up to the current frame when it isn't cached. One undo step.",
            &[ITEM],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.surface.freeze"),
    script("operandi.physics.surface.set", Items, "Sets one setting of the selected Particle Surfaces.")
        .on_editor(
            "Set one setting of the selected (or given) Particle Surfaces. One undo step.",
            SURFACE_SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.surface.set attr:voxelSize value:0.02"),
    script("operandi.physics.whitewater.add", Items, "Adds a Whitewater to the selected liquids: spray, foam and bubbles made where the liquid traps air, breaks at a crest or runs fast.")
        .on_editor(
            "Add a Whitewater for each selected (or given) liquid (a material body of type Liquid): a new mesh item that shows spray, foam and bubbles as points at every simulated frame. They are made from the liquid's own frames where it traps air, breaks at a wave crest or runs fast, and never act back on the liquid, so changing a Whitewater leaves the liquid's frames as they are and only the whitewater is made again. Each point's member says which kind it is (0 spray, 1 foam, 2 bubble), so a Replicator on the item can show each kind as another mesh. Selects the last one added. One undo step.",
            &[ITEM],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.whitewater.add"),
    script("operandi.physics.whitewater.set", Items, "Sets one setting of the selected Whitewater items.")
        .on_editor(
            "Set one setting of the selected (or given) Whitewater items. One undo step.",
            WHITEWATER_SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.whitewater.set attr:waveCrestRate value:400"),
    script("operandi.physics.world.add", Items, "Adds a simulation of a given kind as a new World item, reading the selected items.")
        .on_editor(
            "Add a World item: a new mesh item that runs a simulation of the given kind in a Dynamics Solver (the scene's first) and shows what it makes at every simulated frame, points or a mesh in place of its own, or values on the items it reads as weight maps. It reads the selected (or given) items. Selects it. One undo step.",
            WORLD_ADD_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.world.add kind:shallow_water"),
    script("operandi.physics.world.set", Items, "Sets one setting of the selected World items.")
        .on_editor(
            "Set one setting of the selected (or given) World items: their own (enable, solver, links) or one of their kind's settings. One undo step.",
            WORLD_SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.world.set attr:enable value:false"),
    script("operandi.physics.simulate", Items, "Simulates every Dynamics Solver to the end of its range (or to frame:). Not undoable; the scene isn't changed.")
        .on_editor(
            "Simulate every Dynamics Solver from its start to its last frame (or to frame), filling the simulation cache. The scene itself doesn't change and nothing is undone; the cache is saved beside the scene as <scene>.opsim.",
            &[jopt("frame", "integer", "Simulate up to this frame; default each solver's last.")],
            crate::physics_commands::run,
        )
        .side_effect()
        .operandi()
        .example("operandi.physics.simulate"),
    script("operandi.physics.cancel", Items, "Stops the simulation that is running; the frames done are kept. Not undoable.")
        .on_editor(
            "Stop the Simulate that is running in the window (playback too, when that started it): the frames done are kept, and simulating again goes on from there.",
            &[],
            crate::physics_commands::run,
        )
        .side_effect()
        .operandi()
        .example("operandi.physics.cancel"),
    script("operandi.physics.clearCache", Items, "Clears every simulation cache: every frame is missing again. Not undoable.")
        .on_editor(
            "Forget every simulated frame of every Dynamics Solver; bodies show their setup poses until simulated again.",
            &[],
            crate::physics_commands::run,
        )
        .side_effect()
        .operandi()
        .example("operandi.physics.clearCache"),
    script("operandi.physics.bake", Items, "Bakes the simulated motion of the dynamic bodies into position and rotation keys; they turn kinematic.")
        .on_editor(
            "Write the cached motion of every dynamic body (or item) as thinned linear position and rotation keys, and make the baked bodies kinematic. One undo step. Simulate first.",
            &[jopt("item", "integer", "Only this body; default every dynamic body.")],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.bake"),
    script("operandi.physics.query", Items, "Reads every Dynamics Solver and physics body, with the cache's state, as JSON (UIC-163).")
        .on_editor(
            "Read the Dynamics Solvers (settings, frame range, cache: valid, stale and missing frames, problems), every physics body's settings (goal included), every Dynamics Constraint (with whether it has broken by the current frame), every Dynamics Force, every Particles item (with how many particles it shows) and every Particle Emitter as JSON.",
            &[],
            crate::physics_commands::run,
        )
        .query()
        .quiet()
        .operandi()
        .example("operandi.physics.query"),
    script("operandi.physics.points", Items, "Reads a simulated item's points at a frame, with their values, as JSON.")
        .on_editor(
            "Read the simulated points of a Particles item, Material Body or liquid at a frame (default the current one), from the cache: how many, their box, average place and speed, each value's range and average, and every point (position, velocity, values; world space), as JSON.",
            &[
                ONE_ITEM,
                jopt("frame", "integer", "The frame; default the current one."),
                jopt("every", "integer", "List every nth point; default 1."),
                jopt("limit", "integer", "List at most this many points; default 1000, 0 for the summary only."),
            ],
            crate::physics_commands::run,
        )
        .query()
        .quiet()
        .operandi()
        .example("operandi.physics.points item:12 frame:48 every:10 limit:200"),
    script("operandi.physics.rules", Items, "Reads the simulation rules that change one item, as JSON.")
        .on_editor(
            "Read every rule of every Dynamics Solver whose Target is the item: its solver, index (as rule.set and rule.remove take it), enable, when, set, to and everySubstep, as JSON.",
            &[ONE_ITEM],
            crate::physics_commands::run,
        )
        .query()
        .quiet()
        .operandi()
        .example("operandi.physics.rules item:12"),
    script("operandi.physics.events", Items, "Reads what happened in the simulated frames: impacts and broken constraints, as JSON.")
        .on_editor(
            "Read every event of the simulated frames of every Dynamics Solver: impacts (two bodies that start touching at least minImpulse hard, with the place) and constraints that broke, by solver and frame, as JSON.",
            &[jopt("minImpulse", "number", "Leave out impacts softer than this, N·s; default 1.")],
            crate::physics_commands::run,
        )
        .query()
        .quiet()
        .operandi()
        .example("operandi.physics.events minImpulse:50"),
];
