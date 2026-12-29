//! Target scenes for the physics plan, run by hand (`--ignored`): each
//! builds a whole effect from the general parts, prints numbers that say
//! how close it comes, and with `OPERANDI_PROBE_OUT` set writes every
//! frame's points as little-endian f32 triples (`<scene>_<frame>.bin`)
//! for a preview. Too slow for the normal run.
//!
//! The milk crown: a drop falls into a thin layer of milk and throws up a
//! thin crown of liquid whose rim breaks into fingers, in slow motion.

use std::sync::atomic::AtomicBool;

use crate::test_scenes::*;
use crate::*;

/// Writes the points of a frame when `OPERANDI_PROBE_OUT` names a folder.
fn dump(scene: &str, frame: i32, points: &[Vec3]) {
    let Some(dir) = std::env::var_os("OPERANDI_PROBE_OUT") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let bytes: Vec<u8> = points
        .iter()
        .flat_map(|p| p.iter().flat_map(|v| v.to_le_bytes()))
        .collect();
    std::fs::write(dir.join(format!("{scene}_{frame:03}.bin")), bytes).unwrap();
}

/// The milk crown's sizes, in metres and seconds. The drop is four times
/// a real one (16 mm across) so the grid can resolve it; the surface
/// tension is raised to keep the Weber number of a real milk drop
/// (about 600: ρ v² D / σ), which decides the crown's shape.
pub(crate) struct Crown {
    /// Half the width of the square dish.
    pub half: f32,
    pub height: f32,
    pub voxel: f32,
    /// Depth of the milk layer.
    pub layer: f32,
    pub drop_radius: f32,
    /// Speed of the drop when it meets the layer.
    pub speed: f32,
    pub surface_tension: f32,
    /// Simulated seconds per real second.
    pub time_scale: f32,
    pub frames: i32,
}

impl Crown {
    /// The standard crown; `OPERANDI_CROWN_VOXEL` and `OPERANDI_CROWN_LAYER`
    /// (metres) override the grid and the layer for a sweep.
    pub fn standard() -> Crown {
        let env = |name: &str, default: f32| {
            std::env::var(name)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(default)
        };
        Crown {
            half: 0.08,
            height: 0.07,
            voxel: env("OPERANDI_CROWN_VOXEL", 0.0015),
            layer: env("OPERANDI_CROWN_LAYER", 0.004),
            drop_radius: 0.008,
            speed: 2.5,
            surface_tension: env("OPERANDI_CROWN_TENSION", 0.17),
            time_scale: 1.0 / 48.0,
            frames: 48,
        }
    }

    pub fn weber(&self) -> f32 {
        1000.0 * self.speed * self.speed * 2.0 * self.drop_radius / self.surface_tension
    }

    pub fn setup(&self) -> SimSetup {
        let h = self.half;
        let mut desc = FlipDesc::new(FlipId(1), [-h, 0.0, -h], [h, self.height, h], self.voxel);
        desc.transfer = FlipTransfer::Apic;
        desc.reseed = true;
        desc.keep_sheets = std::env::var_os("OPERANDI_CROWN_NO_SHEETS").is_none();
        desc.surface_tension = self.surface_tension;
        // The layer: the whole floor of the dish.
        desc.fills.push(FlipFill {
            shape: FlipShape::Box {
                half_extents: [h, 0.5 * self.layer, h],
            },
            frame: Pose::at([0.0, 0.5 * self.layer, 0.0]),
            velocity: [0.0; 3],
        });
        // The drop, two voxels above the layer, already falling.
        let gap = 2.0 * self.voxel;
        desc.fills.push(FlipFill {
            shape: FlipShape::Sphere {
                radius: self.drop_radius,
            },
            frame: Pose::at([0.0, self.layer + gap + self.drop_radius, 0.0]),
            velocity: [0.0, -self.speed, 0.0],
        });
        let mut settings = settings(self.frames);
        settings.time_scale = vec![self.time_scale];
        SimSetup {
            settings,
            bodies: Vec::new(),
            colliders: Vec::new(),
            kinematic_tracks: Vec::new(),
            constraint_tracks: Vec::new(),
            constraints: Vec::new(),
            flips: vec![desc],
            forces: Vec::new(),
            goals: Vec::new(),
            hook_key: None,
            shape_hook_key: None,
            particles: Vec::new(),
            cloths: Vec::new(),
            mpms: Vec::new(),
            smokes: Vec::new(),
            whitewaters: Vec::new(),
            worlds: Vec::new(),
            rules: Vec::new(),
        }
    }
}

/// What the crown looks like at one frame.
#[derive(Debug)]
pub(crate) struct CrownShape {
    /// The highest liquid above the layer, m.
    pub rim_height: f32,
    /// The radius at which the crown's wall stands highest, m.
    pub wall_radius: f32,
    /// Fingers round the rim: peaks of the highest liquid by angle.
    pub fingers: usize,
    /// Liquid above twice the layer, as a share of all of it.
    pub lifted: f32,
}

/// Reads the crown off the particles: the wall is the ring where liquid
/// stands highest, fingers are peaks of height round that ring.
pub(crate) fn crown_shape(points: &[Vec3], layer: f32) -> CrownShape {
    const RINGS: usize = 40;
    const SECTORS: usize = 64;
    let reach = points
        .iter()
        .map(|p| (p[0] * p[0] + p[2] * p[2]).sqrt())
        .fold(0.0_f32, f32::max)
        .max(1e-6);
    let mut ring_top = [0.0_f32; RINGS];
    for p in points {
        let r = (p[0] * p[0] + p[2] * p[2]).sqrt();
        let i = ((r / reach) * RINGS as f32).min(RINGS as f32 - 1.0) as usize;
        ring_top[i] = ring_top[i].max(p[1]);
    }
    let (wall, rim) = (ring_top.iter().enumerate())
        .skip(2)
        .fold(
            (0, 0.0_f32),
            |best, (i, &y)| if y > best.1 { (i, y) } else { best },
        );
    let wall_radius = (wall as f32 + 0.5) / RINGS as f32 * reach;
    // Fingers: the top of each sector within the wall's band of radii.
    let band = 3.0 * reach / RINGS as f32;
    let mut sector_top = [0.0_f32; SECTORS];
    for p in points {
        let r = (p[0] * p[0] + p[2] * p[2]).sqrt();
        if (r - wall_radius).abs() > band {
            continue;
        }
        let a = p[2].atan2(p[0]) + std::f32::consts::PI;
        let s = ((a / std::f32::consts::TAU) * SECTORS as f32) as usize % SECTORS;
        sector_top[s] = sector_top[s].max(p[1]);
    }
    let mean = sector_top.iter().sum::<f32>() / SECTORS as f32;
    let fingers = (0..SECTORS)
        .filter(|&s| {
            let (l, r) = ((s + SECTORS - 1) % SECTORS, (s + 1) % SECTORS);
            let y = sector_top[s];
            y > mean * 1.05 && y >= sector_top[l] && y > sector_top[r]
        })
        .count();
    let lifted =
        points.iter().filter(|p| p[1] > 2.0 * layer).count() as f32 / points.len().max(1) as f32;
    CrownShape {
        rim_height: rim - layer,
        wall_radius,
        fingers,
        lifted,
    }
}

#[test]
#[ignore = "a target scene: minutes even optimised"]
fn milk_crown_probe() {
    let crown = Crown::standard();
    println!(
        "milk crown: voxel {} mm, Weber {:.0}, {} frames at 1/{:.0} speed",
        crown.voxel * 1000.0,
        crown.weber(),
        crown.frames,
        1.0 / crown.time_scale
    );
    let mut sim = Simulation::new(crown.setup()).unwrap();
    let started = std::time::Instant::now();
    let mut best = 0.0_f32;
    for frame in 2..=crown.frames {
        sim.advance_to(frame, &AtomicBool::new(false), |_| {})
            .unwrap();
        let liquid = &sim.frame(frame).unwrap().state.flips[0];
        dump("milk_crown", frame, &liquid.positions);
        let shape = crown_shape(&liquid.positions, crown.layer);
        best = best.max(shape.rim_height);
        let ms = (frame - 1) as f32 * crown.time_scale / 24.0 * 1000.0;
        println!(
            "frame {frame:3} ({ms:5.1} ms): {} particles, rim {:.1} mm at r {:.1} mm, \
             {} fingers, {:.0} % lifted, {:.1} s",
            liquid.positions.len(),
            shape.rim_height * 1000.0,
            shape.wall_radius * 1000.0,
            shape.fingers,
            shape.lifted * 100.0,
            started.elapsed().as_secs_f32()
        );
    }
    assert!(
        best > 2.0 * crown.layer,
        "a crown rises well above the layer: {best}"
    );
}

/// Syrup on pancakes: a thin stream of thick syrup poured from above onto
/// a stack of three pancakes on a plate. It should coil where it lands,
/// pool on top and creep over the edges in slow tongues.
pub(crate) struct Syrup {
    pub voxel: f32,
    /// Pa·s.
    pub viscosity: f32,
    pub frames: i32,
    /// The pour: how high above the stack it starts, the nozzle's half
    /// width and the syrup's speed leaving it, m and m/s.
    pub pour_height: f32,
    pub nozzle: f32,
    pub speed: f32,
}

/// The pancakes' radius and thickness, m.
const PANCAKE: (f32, f32) = (0.05, 0.009);
const PLATE_TOP: f32 = 0.01;

impl Syrup {
    /// `OPERANDI_SYRUP_VOXEL` (m) and `OPERANDI_SYRUP_VISCOSITY` (Pa·s)
    /// override the grid and the syrup.
    pub fn standard() -> Syrup {
        let env = |name: &str, default: f32| {
            std::env::var(name)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(default)
        };
        Syrup {
            voxel: env("OPERANDI_SYRUP_VOXEL", 0.0025),
            viscosity: env("OPERANDI_SYRUP_VISCOSITY", 5.0),
            frames: env("OPERANDI_SYRUP_FRAMES", 96.0) as i32,
            pour_height: env("OPERANDI_SYRUP_HEIGHT", 0.06),
            nozzle: env("OPERANDI_SYRUP_NOZZLE", 0.004),
            speed: env("OPERANDI_SYRUP_SPEED", 0.2),
        }
    }

    /// The top of the stack.
    pub fn stack_top() -> f32 {
        PLATE_TOP + 3.0 * PANCAKE.1
    }

    pub fn setup(&self) -> SimSetup {
        let h = 0.08;
        let top = Syrup::stack_top() + self.pour_height + 2.0 * self.nozzle;
        let mut desc = FlipDesc::new(FlipId(1), [-h, 0.0, -h], [h, top, h], self.voxel);
        desc.transfer = FlipTransfer::Apic;
        desc.reseed = true;
        desc.viscosity = self.viscosity;
        desc.no_slip = true;
        desc.surface_tension = 0.04;
        let n = self.nozzle;
        let mut emitter = FlipEmitter::new(
            FlipEmitterShape::Box {
                half_extents: [n, n, n],
            },
            Pose::at([0.008, Syrup::stack_top() + self.pour_height, -0.004]),
        );
        emitter.rate = 4.0 * n * n * self.speed;
        emitter.velocity = [0.0, -self.speed, 0.0];
        emitter.end = self.frames * 2 / 3;
        desc.emitters.push(emitter);
        let mut setup = Crown::standard().setup();
        setup.settings = settings(self.frames);
        setup.flips = vec![desc];
        // The plate, then three pancakes, each a little smaller.
        setup
            .bodies
            .push(body(10, BodyKind::Static, [0.0, 0.5 * PLATE_TOP, 0.0]));
        setup.colliders.push(collider(
            BodyId(10),
            ColliderShape::Box {
                half_extents: [0.075, 0.5 * PLATE_TOP, 0.075],
            },
        ));
        for n in 0..3 {
            let id = 11 + n as u64;
            let y = PLATE_TOP + (n as f32 + 0.5) * PANCAKE.1;
            let r = PANCAKE.0 * (1.0 - 0.04 * n as f32);
            setup.bodies.push(body(id, BodyKind::Static, [0.0, y, 0.0]));
            setup
                .colliders
                .push(collider(BodyId(id), pancake(r, 0.5 * PANCAKE.1)));
        }
        setup
    }
}

/// A flat cylinder about y, slightly rounded at its rim.
fn pancake(radius: f32, half: f32) -> ColliderShape {
    const SIDES: usize = 32;
    let mut points = Vec::new();
    for s in 0..SIDES {
        let a = s as f32 / SIDES as f32 * std::f32::consts::TAU;
        let (sin, cos) = a.sin_cos();
        for (r, y) in [
            (radius - half * 0.5, -half),
            (radius, 0.0),
            (radius - half * 0.5, half),
        ] {
            points.push([r * cos, y, r * sin]);
        }
    }
    ColliderShape::ConvexHull { points }
}

#[test]
#[ignore = "a target scene: minutes even optimised"]
fn syrup_probe() {
    let syrup = Syrup::standard();
    println!(
        "syrup: voxel {} mm, {} Pa·s, {} frames, poured from {} mm through {} mm at {} m/s",
        syrup.voxel * 1000.0,
        syrup.viscosity,
        syrup.frames,
        syrup.pour_height * 1000.0,
        syrup.nozzle * 2000.0,
        syrup.speed
    );
    let top = Syrup::stack_top();
    let mut sim = Simulation::new(syrup.setup()).unwrap();
    let started = std::time::Instant::now();
    for frame in 2..=syrup.frames {
        sim.advance_to(frame, &AtomicBool::new(false), |_| {})
            .unwrap();
        let liquid = &sim.frame(frame).unwrap().state.flips[0];
        dump("syrup", frame, &liquid.positions);
        let on_top = liquid.positions.iter().filter(|p| p[1] < top + 0.02);
        let spread = on_top
            .map(|p| (p[0] * p[0] + p[2] * p[2]).sqrt())
            .fold(0.0_f32, f32::max);
        let lowest = liquid
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f32::MAX, f32::min);
        println!(
            "frame {frame:3}: {} particles, spread {:.1} mm, lowest {:.1} mm under the top, {:.1} s",
            liquid.positions.len(),
            spread * 1000.0,
            (top - lowest) * 1000.0,
            started.elapsed().as_secs_f32()
        );
    }
}
