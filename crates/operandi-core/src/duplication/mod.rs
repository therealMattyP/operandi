//! The `duplication` area (docs/CODEMAP.md). Its files used to be included
//! from the crate root with `#[path]`; the root re-exports them, so
//! `crate::<module>` paths still work.

pub mod array_generator;
pub mod best_fit;
pub mod cloud_set;
pub mod copy_pick;
pub mod curve_generator;
pub mod duplicate;
pub mod duplicate_copier;
pub(crate) mod duplicate_hierarchy;
pub mod duplicate_items;
pub mod duplicate_sweep;
pub mod duplicate_transform;
pub mod generator;
pub mod instance_lod;
pub mod instance_override;
pub mod instance_set;
pub mod instance_source;
pub(crate) mod instance_stacks;
pub mod instance_time;
pub(crate) mod instance_time_mesh;
pub mod instance_to_mesh;
pub(crate) mod instancer_commands;
pub mod merge_instance;
pub mod mesh_instance;
pub mod onion_shapes;
pub(crate) mod painted_instancer;
pub mod point_filter;
pub mod point_freeze;
pub mod point_op;
pub mod point_set;
pub mod push_apart;
pub mod radial;
pub mod replica_carry;
pub mod replica_point_maps;
pub mod replicator;
pub mod stitch;
pub mod stitch_holes;
pub mod stitch_item;
pub mod stitch_shapes;
pub mod surface_generator;
pub mod transform_duplicate;
