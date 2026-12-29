# A Material Group's board wires one part of a port (a colour's r, a
# UV's u) or shows a port split into its parts (plan 3.3, NG-270).
check: crate::nodes::material_parts::has_component_wires
holds: a material wire to one part of a colour or vector
