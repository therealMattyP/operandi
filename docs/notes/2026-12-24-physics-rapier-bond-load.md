## What's new

- **Shatter on Rapier:** a hit now punches a hole. A ball thrown at a bonded
  wall knocks out the pieces it meets and flies on, and the rest of the wall
  stands. Before, the ball bounced off the whole wall while bonds broke far
  away from where it hit.

## Build log

- New bond load model (PHYS-Q19, our own, provisional):
  - Each piece's outside impulse less its mass times its velocity change is
    spread over the bond graph as a least-squares flow into the joints that
    hold the compound (`rapier_bond_stress.rs`). This replaces the old rule
    (load reaching 3 pieces and halving at each).
  - On a break, the substep is taken again with the worst bonds broken, up
    to 16 times (`rapier_solver.rs` `step_breaking`).
  - Joints break only by the substep that stays.
- Tests: `a_hit_breaks_the_bonds_near_it_and_not_the_far_ones` (now a bolted
  wall, not an end-on bar), `a_bonded_wall_stands_under_its_own_weight`, and
  unit tests in `rapier_bond_stress.rs`.
- Open:
  - Twists don't load bonds.
  - Results still depend on the substep count.
  - A very heavy hit (a 500 kg wrecking ball against weak bonds) still
    brings down the wall above the hole.
- Not hand-checked in the app.
