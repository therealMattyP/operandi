# A Mesh Stack step's on/off switch as a channel (`op<id>.enabled`): keyed,
# driven or shown as a port.
check: crate::meshops::step_switch::has_switch_channels
holds: a mesh operation whose on/off switch is keyed or linked
