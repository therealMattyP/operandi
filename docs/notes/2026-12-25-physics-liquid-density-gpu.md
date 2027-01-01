## What's new

- A liquid of more than one density now runs its pressure on the graphics card too, with Compute GPU.

## Build log

- `flip_pressure.rs` `solve_on_card` no longer refuses a lightness: the card's multigrid conjugate gradients take the rows with the lightness in them. Tests: `flip_pressure::tests::the_cards_method_solves_a_liquid_of_two_densities` runs the card's method on the processor against MIC(0); `flip_gpu_tests::a_liquid_of_two_densities_on_the_card_matches_the_cpu` needs a card (none in the container where this was built, so it passed without comparing).
