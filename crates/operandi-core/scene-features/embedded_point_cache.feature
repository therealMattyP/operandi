# A mesh carries its points per sample time in the scene file, played by
# a Point Cache Playback row (an imported simulation's point animation).
check: crate::meshop_point_cache::has_point_caches
holds: a mesh with a point cache kept in the scene
