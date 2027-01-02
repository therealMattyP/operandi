# Edge Bevel on open edges (Boundary Extend)

- **EBC-Q-BEX4 (open).** The reference lists Boundary Extend on Edge Bevel
  too, on after Reset, but what it does there isn't measured. Built: what
  Edge Chamfer does (ECO-06), as the maintainer is moving Edge Chamfer's
  options into Edge Bevel (2027-01-02). In Mode Width the flap is 1.414
  times the Width, as far as the sides of a square edge move; that is our
  choice.
- **Mesh Stack.** An Edge Bevel step still refuses open edges. Every saved
  step already says Boundary Extend on, so switching it on would change old
  scenes. The Edge Chamfer step does open edges.
