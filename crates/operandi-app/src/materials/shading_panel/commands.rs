//! Shading tab: command-line and MCP layer commands.
use super::*;
use crate::materials::image_sequence_ui::{ADD, SET};

impl Operandi {
    /// Run a Node Material command line, or its help topic.
    fn node_canonical(&mut self, text: &str) -> bool {
        let Ok(args) = crate::command::tokens(text) else {
            return false;
        };
        let Some(first) = args.first().map(|a| a.to_ascii_lowercase()) else {
            return false;
        };
        let help = |name: &str| {
            NODE_COMMANDS
                .iter()
                .find(|(c, _)| c.eq_ignore_ascii_case(name))
                .map(|(_, h)| *h)
        };
        if first == "help" && args.len() == 2 {
            if let Some(h) = help(&args[1]) {
                self.status = h.into();
                return true;
            }
            return false;
        }
        let Some(usage) = help(&first) else {
            return false;
        };
        let usage = usage.trim_start_matches("Help: ").to_owned();
        // key:value arguments, else positional.
        let named = |key: &str| {
            args[1..].iter().find_map(|a| {
                a.split_once(':')
                    .filter(|(k, _)| k.eq_ignore_ascii_case(key))
                    .map(|(_, v)| v.to_owned())
            })
        };
        let positional: Vec<&String> = args[1..]
            .iter()
            .filter(|a| !a.contains(':') || std::path::Path::new(a).is_absolute())
            .collect();
        match first.as_str() {
            "operandi.nodematerial.import" => {
                let Some(path) =
                    named("filename").or_else(|| positional.first().map(|s| s.to_string()))
                else {
                    self.status = usage;
                    return true;
                };
                let layer = named("layer").and_then(|v| v.parse().ok());
                self.import_node_graph_from(std::path::Path::new(&path), layer);
            }
            "operandi.nodematerial.showgraph" => {
                let tree = &self.editor.scene.shader_tree;
                // A Material Group (named, else selected) shows as nodes.
                let group = named("layer")
                    .and_then(|v| v.parse::<NodeId>().ok())
                    .or_else(|| self.shading.selected.last().copied())
                    .filter(|&g| matches!(tree.get(g).map(|n| &n.kind), Some(NodeKind::Group(_))));
                if let Some(g) = group.filter(|_| named("graph").is_none()) {
                    self.open_group_nodes(g);
                    return true;
                }
                // Bare: the selected Node Material layer.
                let layer: Option<NodeId> =
                    named("layer").and_then(|v| v.parse().ok()).or_else(|| {
                        self.shading.selected.last().copied().filter(|&l| {
                            matches!(
                                tree.get(l).map(|n| &n.kind),
                                Some(NodeKind::NodeMaterial(_))
                            )
                        })
                    });
                let graph = named("graph")
                    .and_then(|v| v.parse().ok())
                    .or_else(|| {
                        layer.and_then(|l| match tree.get(l).map(|n| &n.kind) {
                            Some(NodeKind::NodeMaterial(m)) => m.graph,
                            _ => None,
                        })
                    })
                    .or(self.shading.graph);
                match graph.filter(|g| tree.node_graphs.get(*g).is_some()) {
                    Some(g) => self.open_graph_window(g, layer),
                    None => self.status = usage,
                }
            }
            "operandi.nodematerial.setdefault" => {
                let pick = |key: &str, k: usize| {
                    named(key).or_else(|| positional.get(k).map(|s| s.to_string()))
                };
                let (Some(graph), Some(input), Some(value)) = (
                    pick("graph", 0).and_then(|v| v.parse::<u64>().ok()),
                    pick("input", 1),
                    pick("value", 2),
                ) else {
                    self.status = usage;
                    return true;
                };
                let exposed = self
                    .editor
                    .scene
                    .shader_tree
                    .node_graphs
                    .get(graph)
                    .and_then(|g| g.exposed(&input))
                    .cloned();
                let Some(exposed) = exposed else {
                    self.status = format!("Graph {graph} has no exposed input “{input}”");
                    return true;
                };
                if value.trim() == "?" {
                    self.status = exposed
                        .default_value()
                        .iter()
                        .map(|v| v.to_string())
                        .collect::<Vec<_>>()
                        .join(",");
                    return true;
                }
                let parsed: std::result::Result<Vec<f64>, std::num::ParseFloatError> =
                    value.split(',').map(|v| v.trim().parse::<f64>()).collect();
                match parsed {
                    Ok(value) => {
                        self.run(Command::ShaderTree(ShaderTreeEdit::SetNodeGraphDefault {
                            graph,
                            input,
                            value,
                            continuing: false,
                        }))
                    }
                    Err(_) => self.status = usage,
                }
            }
            _ => self.status = usage,
        }
        true
    }

    /// Run an image command line, or its help topic. False when `text`
    /// isn't one.
    pub(crate) fn image_canonical(&mut self, text: &str) -> bool {
        if self.node_canonical(text) {
            return true;
        }
        let Ok(args) = crate::command::tokens(text) else {
            return false;
        };
        let Some(first) = args.first().map(|a| a.to_ascii_lowercase()) else {
            return false;
        };
        let help = |name: &str| {
            IMAGE_COMMANDS
                .iter()
                .find(|(c, _)| c.eq_ignore_ascii_case(name))
                .map(|(_, h)| *h)
        };
        if first == "help" && args.len() == 2 {
            if let Some(h) = help(&args[1].to_ascii_lowercase()) {
                self.status = h.into();
                return true;
            }
            return false;
        }
        let Some(usage) = help(&first) else {
            return false;
        };
        let usage = usage.trim_start_matches("Help: ").to_owned();
        let images = &self.editor.scene.images;
        match (first.as_str(), args.len()) {
            ("image.list", 1) => {
                self.status = if images.is_empty() {
                    "No images in the scene".into()
                } else {
                    images
                        .iter()
                        .map(|i| format!("{} — {} ({}×{})", i.name, i.path, i.width, i.height))
                        .collect::<Vec<_>>()
                        .join("; ")
                };
            }
            ("clip.addstill", 2) => {
                let path = args[1]
                    .split_once(':')
                    .filter(|(key, _)| key.eq_ignore_ascii_case("filename"))
                    .map_or(args[1].as_str(), |(_, path)| path);
                let path = std::path::PathBuf::from(path);
                self.load_image_file(&path);
            }
            ("clip.reload", 1 | 2) => {
                let all = "all".to_owned();
                let want = args.get(1).unwrap_or(&all);
                let paths: Vec<String> = images
                    .iter()
                    .filter(|i| {
                        want.eq_ignore_ascii_case("all") || i.name == *want || i.path == *want
                    })
                    .map(|i| i.path.clone())
                    .collect();
                if paths.is_empty() {
                    self.status = format!("No scene image named {want}");
                } else {
                    // Files added to or gone from a sequence's folder count
                    // from now on (IMS-20).
                    self.editor.refresh_image_sequences();
                    for path in &paths {
                        self.resident_cache.reload_image(path);
                        self.sky_cache.forget(path);
                    }
                    // IP-09: the Image Preview shows the new pixels too.
                    self.image_preview.reloaded(&paths);
                    self.status = format!("Reloaded {}", paths.join(", "));
                }
            }
            (c, _) if [ADD, SET].iter().any(|n| n.eq_ignore_ascii_case(c)) => {
                self.image_sequence_command(c, &args[1..], usage)
            }
            (c, _) if c.starts_with("operandi.clip.") => self.clip_command(c, &args[1..], usage),
            _ => self.status = usage,
        }
        true
    }

    /// `operandi.clip.rename` / `.delete` / `.replace` (Images panel).
    fn clip_command(&mut self, name: &str, args: &[String], usage: String) {
        use operandi_core::shader_tree::ClipEdit;
        let arg = |key: &str| {
            args.iter().find_map(|a| {
                a.split_once(':')
                    .filter(|(k, _)| k.eq_ignore_ascii_case(key))
                    .map(|(_, v)| v.to_owned())
            })
        };
        let Some(wanted) = arg("image") else {
            self.status = usage;
            return;
        };
        let Some(image) = self
            .editor
            .scene
            .images
            .iter()
            .find(|i| i.name == wanted)
            .map(|i| i.id)
        else {
            self.status = format!("No scene image named {wanted}");
            return;
        };
        let edit = match (name, arg("name"), arg("filename")) {
            ("operandi.clip.rename", Some(name), _) => ClipEdit::Rename { image, name },
            ("operandi.clip.delete", ..) => ClipEdit::Delete { image },
            ("operandi.clip.replace", _, Some(file)) => {
                let path = self.adopt_file(
                    crate::project_files::SOURCE_IMAGES,
                    std::path::Path::new(&file),
                );
                match crate::backdrop_ui::decode(&path) {
                    Ok((_, (width, height))) => ClipEdit::Replace {
                        image,
                        path: path.to_string_lossy().into_owned(),
                        width,
                        height,
                    },
                    Err(error) => {
                        self.status = error;
                        return;
                    }
                }
            }
            _ => {
                self.status = usage;
                return;
            }
        };
        self.run(Command::ShaderTree(ShaderTreeEdit::Clip(edit)));
    }
}

/// The map's own command for a one-field change it names (UIC-165): a
/// Group's Polygon Tag / Tag Type, a texture's Locator or Vertex Map.
pub(super) fn map_layer_line(old: &Node, new: &Node) -> Option<String> {
    use operandi_core::shader_tree::{NodeKind, TagMask, TextureLayer, TextureSource};
    let id = new.id;
    let brace = |t: &str| format!("{{{t}}}");
    match (&old.kind, &new.kind) {
        (NodeKind::Group(a), NodeKind::Group(b)) => {
            let rest_same =
                |x: &operandi_core::shader_tree::GroupMask,
                 y: &operandi_core::shader_tree::GroupMask| {
                    let mut x = x.clone();
                    x.tag = y.tag.clone();
                    x.tag_type = y.tag_type;
                    x == *y
                };
            if !rest_same(a, b) {
                return None;
            }
            if a.tag_type != b.tag_type && b.tag == TagMask::None {
                Some(format!(
                    "mask.setPTagType name:{} layer:{id}",
                    brace(b.tag_type.label())
                ))
            } else if a.tag_type == b.tag_type && a.tag != b.tag {
                let name = match &b.tag {
                    TagMask::All => "(all)".to_owned(),
                    TagMask::None => "(none)".to_owned(),
                    TagMask::Name(n) => n.clone(),
                };
                Some(format!("mask.setPTag name:{} layer:{id}", brace(&name)))
            } else {
                None
            }
        }
        (NodeKind::Texture(a), NodeKind::Texture(b)) => {
            let mut x = a.clone();
            x.locator = b.locator;
            if x == *b && a.locator != b.locator {
                let to = b.locator.map_or("none".to_owned(), |l| l.to_string());
                return Some(format!("texture.setLocator locator:{to} layer:{id}"));
            }
            if let (
                TextureLayer {
                    source: TextureSource::VertexMap { map: m1, zones: z1 },
                    ..
                },
                TextureLayer {
                    source: TextureSource::VertexMap { map: m2, zones: z2 },
                    ..
                },
            ) = (a, b)
                && z1 == z2
                && m1 != m2
            {
                let mut x = a.clone();
                x.source = b.source.clone();
                if x == *b {
                    let name = m2.as_ref().map_or("none".to_owned(), |m| m.name.clone());
                    return Some(format!("texture.setVMap name:{} layer:{id}", brace(&name)));
                }
            }
            None
        }
        _ => None,
    }
}

/// The command line for a Render Output edit that changes one setting.
pub(crate) fn output_edit_line<T: serde::Serialize>(
    id: u64,
    before: &T,
    after: &T,
) -> Option<String> {
    use operandi_core::channels::json_leaves;
    let (mut was, mut now) = (Vec::new(), Vec::new());
    json_leaves("", &serde_json::to_value(before).ok()?, &mut was);
    json_leaves("", &serde_json::to_value(after).ok()?, &mut now);
    if was.len() != now.len() {
        return None;
    }
    let changed: Vec<_> = was.iter().zip(&now).filter(|(a, b)| a != b).collect();
    let [(_, (path, leaf))] = changed.as_slice() else {
        return None;
    };
    let text = match leaf {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(parts) => parts
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(","),
        other => other.to_string(),
    };
    let text = if text.contains(' ') || text.is_empty() {
        format!("{{{text}}}")
    } else {
        text
    };
    Some(format!("item.channel {path} {text} layer:{id}"))
}
