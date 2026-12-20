//! Set Point Cloud (`operandi.cloud.set`): a Replicator's points with a
//! rotation and scale each, from scripts and the MCP bridge.
use super::*;

pub(super) const ENTRY: Entry = script("operandi.cloud.set", Items, "Set Point Cloud: replaces a mesh item with a points-only cloud for Replicators, each point with its own rotation and scale, as one undo step (scripts).")
        .on_editor(
            "Set Point Cloud: mesh item (default the active item) becomes a points-only cloud, as the Replica tools make: points place the copies' pivots (item space, metres), rotations (XYZ angles in radians, as item rotations) and scales (factors; one number is a uniform scale) go in the cloud's Replica Rotation and Replica Scale maps, one per point. Each point's instance id is its index, so rewriting a cloud with as many points keeps every copy's random values. Point a Replicator's Point Source at the item (operandi.replicator.set) to place copies there. One undo step; a list of the wrong length or a value that isn't finite is refused and nothing changes.",
            &[
                jopt("item", "integer", "Mesh item id; default the active item."),
                jreq("points", "array", "Points as [x, y, z] lists."),
                jopt("rotations", "array", "Per point [x, y, z] rotation in radians; default none."),
                jopt("scales", "array", "Per point [x, y, z] scale, or one number for a uniform scale; default 1."),
            ],
            crate::duplication::cloud_set::run,
        )
        .undo()
        .operandi()
        .example("operandi.cloud.set points:[[0,0,0],[1,0,0]] rotations:[[0,0,0],[0,1.5708,0]] scales:[1,0.5]");
