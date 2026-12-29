# PHYS-Q74: Simulated points coloured by a value

**Asked:** 2026-12-25, from the physics test scenes (two liquids that should show red and blue; a liquid that unmixes by density).

**Beyond Modo.** Modo shows particles in one colour per item. Operandi adds a per-item **Color By** setting on Particles, Material Bodies and Whitewater: a value's name, two colours and a range. Only the viewport's drawing reads it; renders, the simulation and its cache don't.

For renders, a Replicator's copy reads the vertex maps of its own point: a Vertex Map (Weight) texture on the prototype's material that names a map the point cloud carries renders each copy at its point's value. Modo's Replicator has no such lookup as far as we know.

**Open:** the names (Color By, Low Color, High Color, Color From, Color To); whether Color By should also colour renders directly, without a texture; whether a selected item should keep its value colours with a selection outline instead of the plain selection colour (now: the selection colour, UIC-01); whether copies should read RGB maps too (now: weight maps only).
