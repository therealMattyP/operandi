// SPDX-FileCopyrightText: 2025-2026 Yoshiaki Tazaki
// SPDX-FileCopyrightText: 2026 Operandi contributors
//
// SPDX-License-Identifier: MPL-2.0
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this file,
// You can obtain one at https://mozilla.org/MPL/2.0/.
//
// After Yoshiaki Tazaki's AutoPartByDistance kit
// (https://github.com/tazee/AutoPartByDistance, b99d7e4, source/cluster.cpp):
// the clustering rule and options. Written fresh in Rust; none of the kit's
// Modo SDK code is used.

//! Auto Part by Distance (`operandi.autoPart`, beyond Modo): groups the
//! connected polygon pieces of the selection (every polygon when none are
//! selected) into clusters and writes each cluster's name into its
//! polygons' Part tag.
//!
//! * A piece is polygons joined through shared points. Two pieces join a
//!   cluster when their bounding boxes are within Search Distance in the
//!   chosen Space (the XY, XZ or YZ plane, or XYZ); joining chains, so a
//!   cluster is everything linked by such steps. Search Distance 0 makes
//!   every piece its own cluster.
//! * Cluster names are Prefix plus the cluster's number (from 0, in order
//!   of each cluster's first polygon), or Prefix plus 12 random letters and
//!   digits with Random Names. The random names come from Seed, so a rerun
//!   gives the same names.
//!
//! Differences from the kit: chains are followed all the way (the kit
//! links each piece once), and random names are seeded.
use crate::{Mesh, Result};
use glam::DVec3;

/// Which axes the search distance is measured in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AutoPartSpace {
    #[default]
    Xz,
    Xy,
    Yz,
    Xyz,
}

impl AutoPartSpace {
    pub const ALL: [Self; 4] = [Self::Xz, Self::Xy, Self::Yz, Self::Xyz];
    pub fn label(self) -> &'static str {
        match self {
            Self::Xz => "XZ",
            Self::Xy => "XY",
            Self::Yz => "YZ",
            Self::Xyz => "XYZ",
        }
    }
    fn axes(self) -> [bool; 3] {
        match self {
            Self::Xz => [true, false, true],
            Self::Xy => [true, true, false],
            Self::Yz => [false, true, true],
            Self::Xyz => [true, true, true],
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AutoPartOptions {
    /// Search distance in world units.
    pub distance: f64,
    pub space: AutoPartSpace,
    pub prefix: String,
    pub random_names: bool,
    pub seed: u32,
}

impl Default for AutoPartOptions {
    fn default() -> Self {
        Self {
            distance: 0.0,
            space: AutoPartSpace::Xz,
            prefix: String::new(),
            random_names: true,
            seed: 0,
        }
    }
}

fn root(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

/// Per chosen polygon (in `chosen` order): its cluster number.
pub fn auto_part_clusters(
    points: &[DVec3],
    mesh: &Mesh,
    chosen: &[usize],
    distance: f64,
    space: AutoPartSpace,
) -> Vec<usize> {
    let n = chosen.len();
    // Pieces: chosen polygons joined through shared points.
    let mut parent: Vec<usize> = (0..n).collect();
    let mut owner: Vec<usize> = vec![usize::MAX; mesh.vertices.len()];
    for (i, &f) in chosen.iter().enumerate() {
        for &v in &mesh.faces[f].vertices {
            let o = owner[v as usize];
            if o == usize::MAX {
                owner[v as usize] = i;
            } else {
                let (a, b) = (root(&mut parent, o), root(&mut parent, i));
                parent[b] = a;
            }
        }
    }
    // Each piece's bounds, in order of its first polygon.
    let mut piece_of = vec![usize::MAX; n];
    let mut bounds: Vec<(DVec3, DVec3)> = Vec::new();
    for (i, &f) in chosen.iter().enumerate() {
        let r = root(&mut parent, i);
        if piece_of[r] == usize::MAX {
            piece_of[r] = bounds.len();
            bounds.push((DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)));
        }
        let b = &mut bounds[piece_of[r]];
        for &v in &mesh.faces[f].vertices {
            b.0 = b.0.min(points[v as usize]);
            b.1 = b.1.max(points[v as usize]);
        }
    }
    // Clusters: pieces whose boxes are within the distance, chained.
    let m = bounds.len();
    let mut cluster: Vec<usize> = (0..m).collect();
    if distance > 0.0 {
        let axes = space.axes();
        for i in 0..m {
            for j in i + 1..m {
                let (a, b) = (bounds[i], bounds[j]);
                let mut sq = 0.0;
                for (k, &on) in axes.iter().enumerate() {
                    if on {
                        let gap = (b.0[k] - a.1[k]).max(a.0[k] - b.1[k]).max(0.0);
                        sq += gap * gap;
                    }
                }
                if sq <= distance * distance {
                    let (ra, rb) = (root(&mut cluster, i), root(&mut cluster, j));
                    if ra != rb {
                        cluster[ra.max(rb)] = ra.min(rb);
                    }
                }
            }
        }
    }
    // Number the clusters in order of their first piece.
    let mut number = vec![usize::MAX; m];
    let mut next = 0;
    (0..n)
        .map(|i| {
            let piece = piece_of[root(&mut parent, i)];
            let c = root(&mut cluster, piece);
            if number[c] == usize::MAX {
                number[c] = next;
                next += 1;
            }
            number[c]
        })
        .collect()
}

/// 12 letters and digits for cluster `index` from `seed`.
fn random_name(seed: u32, index: usize) -> String {
    const CHARS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    (0..12u64)
        .map(|k| {
            let r = crate::vertex_map_texture::random01(
                ((seed as u64) << 40) ^ ((index as u64) << 8) ^ k,
            );
            CHARS[((r * CHARS.len() as f64) as usize).min(CHARS.len() - 1)] as char
        })
        .collect()
}

/// The mesh with the Part tags written, and how many clusters it made.
pub fn auto_part_geometry(
    mesh: &Mesh,
    points: &[DVec3],
    selected: &[u32],
    options: &AutoPartOptions,
) -> Result<(Mesh, usize)> {
    if !(options.distance.is_finite() && options.distance >= 0.0) {
        return Err("Auto Part: Search Distance must be 0 or more".into());
    }
    let mut chosen: Vec<usize> = if selected.is_empty() {
        (0..mesh.faces.len()).collect()
    } else {
        selected.iter().map(|&f| f as usize).collect()
    };
    chosen.sort_unstable();
    chosen.dedup();
    chosen.retain(|&f| f < mesh.faces.len() && !mesh.is_polyline(f));
    if chosen.is_empty() {
        return Err("Auto Part needs polygons".into());
    }
    let clusters = auto_part_clusters(points, mesh, &chosen, options.distance, options.space);
    let count = clusters.iter().max().map_or(0, |&c| c + 1);
    let names: Vec<String> = (0..count)
        .map(|c| {
            if options.random_names {
                format!("{}{}", options.prefix, random_name(options.seed, c))
            } else {
                format!("{}{}", options.prefix, c)
            }
        })
        .collect();
    let mut out = mesh.clone();
    for (&f, &c) in chosen.iter().zip(&clusters) {
        out.faces[f].part = Some(names[c].as_str().into());
    }
    Ok((out, count))
}

impl crate::Editor {
    /// One undo step: Auto Part by Distance on the active mesh.
    pub(crate) fn auto_part(&mut self, options: AutoPartOptions) -> Result<usize> {
        if self.session.live.is_some() {
            return Err("Drop the active tool before Auto Part".into());
        }
        let item = self
            .scene
            .active()
            .filter(|i| i.is_mesh())
            .ok_or("Select a mesh for Auto Part")?;
        let id = item.id;
        let matrix = self.scene.world_matrix(id)?;
        let points: Vec<DVec3> = item
            .mesh
            .vertices
            .iter()
            .map(|&p| matrix.transform_point3(p))
            .collect();
        let selected = if self.scene.selection.mode == crate::Mode::Polygon {
            self.scene.selection.faces.clone()
        } else {
            Default::default()
        };
        let (mesh, count) = auto_part_geometry(&item.mesh, &points, &selected, &options)?;
        if mesh != *item.mesh {
            let before = self.scene.clone();
            self.scene.item_mut(id).ok_or("Missing mesh")?.mesh = mesh.into();
            self.record("Auto Part".into(), before);
        }
        Ok(count)
    }
}
