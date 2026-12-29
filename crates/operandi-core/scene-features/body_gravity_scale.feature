# A rigid body feels only a share of the solver's gravity, or none
# (Modo's Affected by Gravity).
check: crate::physics_items::has_body_gravity_scale
holds: a rigid body with its own share of gravity
