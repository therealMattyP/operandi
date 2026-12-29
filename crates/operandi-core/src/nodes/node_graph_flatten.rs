//! A saved graph as Cycles nodes ([`StoredGraph::flatten`]): its groups
//! opened, its pass-through nodes gone and its exposed values put in.
use super::*;

/// Links by their consumer: (node, input key) to (node, output key), with
/// full names.
type Links = BTreeMap<(String, String), (String, String)>;

/// What one flatten works from.
struct Opened<'a> {
    /// The material's name, for errors.
    name: &'a str,
    /// Every node, groups inlined.
    raws: Vec<Raw<'a>>,
    links: Links,
    /// The Material Output's index in `raws`.
    output: usize,
    /// Exposed sockets, by (full node name, socket key).
    exposed_at: BTreeMap<(String, String), FlatValue>,
}

impl StoredGraph {
    /// The graph as Cycles nodes, with `exposed` applied.
    pub fn flatten(&self, exposed: &ExposedValues) -> crate::Result<FlatGraph> {
        if let Some(mx) = &self.materialx {
            return mx.cycles_nodes().map(|g| (*g).clone());
        }
        let opened = self.opened(exposed)?;
        let (mut flat, index) = opened.nodes();
        opened.connect(&mut flat, &index);
        opened.put_exposed(&mut flat, &index)?;
        drop_driven_links(&mut flat);
        let name = opened.name;
        check_acyclic(&flat).map_err(|e| format!("{name}: {e}"))?;
        if flat.feeding("Surface").is_none() && flat.feeding("Displacement").is_none() {
            return Err(format!(
                "{name}: nothing is connected to the Material Output"
            ));
        }
        Ok(flat)
    }

    fn opened(&self, exposed: &ExposedValues) -> crate::Result<Opened<'_>> {
        let m = &self.material;
        if let Some((node, idname)) = self.unsupported().first() {
            return Err(format!(
                "{}: node “{node}” is a {idname}, which Node Materials can't render",
                m.name
            ));
        }
        let mut raws: Vec<Raw> = Vec::new();
        self.collect(&m.nodes, "", None, 0, &mut raws)?;
        check_graph_node_count(raws.len(), &m.name)?;
        let links = links_by_consumer(&m.links, &raws);
        for ((to, _), (from, _)) in &links {
            if find(&raws, to).is_none() || find(&raws, from).is_none() {
                return Err(format!(
                    "{}: a link names a node that isn't there (“{}”)",
                    m.name,
                    if find(&raws, to).is_none() { to } else { from }
                ));
            }
        }
        let output =
            output_node(m, &raws).ok_or_else(|| format!("{}: no Material Output node", m.name))?;
        Ok(Opened {
            name: &m.name,
            raws,
            links,
            output,
            exposed_at: exposed_sockets(m, exposed),
        })
    }
}

fn find(raws: &[Raw], name: &str) -> Option<usize> {
    raws.iter().position(|r| r.name == name)
}

fn links_by_consumer(top: &[GraphLink], raws: &[Raw]) -> Links {
    let mut links = Links::new();
    let mut add = |list: &[GraphLink], prefix: &str| {
        for l in list {
            let from = format!("{prefix}{}", l.from.node());
            let to = format!("{prefix}{}", l.to.node());
            links.insert((to, l.to.key().into()), (from, l.from.key().into()));
        }
    };
    add(top, "");
    for r in raws {
        if let (Some(g), Some(inner)) = (r.group, &r.inner) {
            add(&g.links, inner);
        }
    }
    links
}

/// The output the material names, or its first one outside a group.
fn output_node(m: &GraphMaterial, raws: &[Raw]) -> Option<usize> {
    find(raws, &m.output)
        .filter(|&i| role(&raws[i].node.idname) == Some(Role::Output))
        .or_else(|| {
            raws.iter()
                .position(|r| r.parent.is_none() && role(&r.node.idname) == Some(Role::Output))
        })
}

fn exposed_sockets(
    m: &GraphMaterial,
    exposed: &ExposedValues,
) -> BTreeMap<(String, String), FlatValue> {
    let mut exposed_at: BTreeMap<(String, String), FlatValue> = BTreeMap::new();
    for e in &m.exposed {
        let at = (e.to.node().to_string(), e.to.key().to_string());
        let v = if let Some(&d) = exposed.drivers.get(&e.name) {
            FlatValue::Driven(d)
        } else {
            let n = exposed
                .values
                .get(&e.name)
                .cloned()
                .unwrap_or_else(|| e.default_value());
            match e.value_kind() {
                ValueKind::Float => FlatValue::Float(n.first().copied().unwrap_or(0.)),
                _ => {
                    let n = ValueKind::Color.fit(&n);
                    FlatValue::Vec3([n[0], n[1], n[2]])
                }
            }
        };
        exposed_at.insert(at, v);
    }
    exposed_at
}

impl Opened<'_> {
    /// What feeds input `key` of `node`, through any pass-through nodes.
    fn source(&self, node: usize, key: &str) -> Source {
        let mut at = (node, key.to_string());
        for _ in 0..=self.raws.len() * 2 + 2 {
            let r = &self.raws[at.0];
            let Some((from, fkey)) = self.links.get(&(r.name.clone(), at.1.clone())) else {
                // Unlinked: the node's own value, if any.
                return r
                    .node
                    .inputs
                    .get(&at.1)
                    .or_else(|| {
                        r.node
                            .inputs
                            .iter()
                            .find(|(k, _)| socket_base(k) == socket_base(&at.1))
                            .map(|(_, v)| v)
                    })
                    .cloned()
                    .map_or(Source::None, Source::Value);
            };
            let Some(fi) = find(&self.raws, from) else {
                return Source::None;
            };
            let src = &self.raws[fi];
            match role(&src.node.idname) {
                Some(Role::Cycles(_)) => return Source::Out(fi, fkey.clone()),
                Some(Role::PassThrough) => match src.node.idname.as_str() {
                    "NodeReroute" => at = (fi, "Input".into()),
                    // A group node's output: what its Group Output receives.
                    "ShaderNodeGroup" => {
                        let Some(go) = self.raws.iter().position(|x| {
                            x.parent == Some(fi) && x.node.idname == "NodeGroupOutput"
                        }) else {
                            return Source::None;
                        };
                        at = (go, fkey.clone());
                    }
                    // A Group Input's socket: the group node's input.
                    "NodeGroupInput" => {
                        let Some(g) = src.parent else {
                            return Source::None;
                        };
                        let fallback = self.raws[g].group.and_then(|grp| {
                            grp.inputs.iter().find(|s| s.key() == fkey).and_then(|s| {
                                s.kind.map(|kind| SocketValue {
                                    kind,
                                    value: s.default.clone(),
                                })
                            })
                        });
                        if !self
                            .links
                            .contains_key(&(self.raws[g].name.clone(), fkey.clone()))
                            && !self.raws[g].node.inputs.contains_key(fkey)
                        {
                            return fallback.map_or(Source::None, Source::Value);
                        }
                        at = (g, fkey.clone());
                    }
                    _ => return Source::None,
                },
                _ => return Source::None,
            }
        }
        Source::None
    }

    /// The nodes Cycles has, and where each of `raws` went.
    fn nodes(&self) -> (FlatGraph, Vec<Option<usize>>) {
        let mut flat = FlatGraph::default();
        let mut index: Vec<Option<usize>> = vec![None; self.raws.len()];
        for (i, r) in self.raws.iter().enumerate() {
            let cycles = match role(&r.node.idname) {
                Some(Role::Cycles(c)) => cycles_type(r.node, c),
                Some(Role::Output) if i == self.output => "output",
                _ => continue,
            };
            index[i] = Some(flat.nodes.len());
            flat.nodes.push(FlatNode {
                cycles,
                name: r.name.clone(),
                values: props(r.node, cycles),
            });
        }
        (flat, index)
    }

    /// Every input's link or value.
    fn connect(&self, flat: &mut FlatGraph, index: &[Option<usize>]) {
        for (i, r) in self.raws.iter().enumerate() {
            let Some(to) = index[i] else { continue };
            // Every socket this node has a link or a value for.
            let mut keys: Vec<String> = r.node.inputs.keys().cloned().collect();
            for (to_name, key) in self.links.keys() {
                if *to_name == r.name && !keys.contains(key) {
                    keys.push(key.clone());
                }
            }
            for key in keys {
                let cycles = flat.nodes[to].cycles;
                let Some(socket) = cycles_input(&r.node.idname, cycles, &key) else {
                    continue;
                };
                if let Some(v) = self.exposed_at.get(&(r.name.clone(), key.clone())) {
                    flat.nodes[to].values.retain(|(s, _)| *s != socket);
                    flat.nodes[to].values.push((socket, v.clone()));
                    continue;
                }
                match self.source(i, &key) {
                    Source::Out(from, fkey) => {
                        let Some(from_flat) = index[from] else {
                            continue;
                        };
                        let fnode = self.raws[from].node;
                        let from_socket =
                            cycles_output(&fnode.idname, flat.nodes[from_flat].cycles, &fkey);
                        flat.links.push(FlatLink {
                            from: from_flat,
                            from_socket,
                            to,
                            to_socket: socket,
                        });
                    }
                    Source::Value(v) => {
                        if let Some(fv) = flat_value(&v) {
                            flat.nodes[to].values.retain(|(s, _)| *s != socket);
                            flat.nodes[to].values.push((socket, fv));
                        }
                    }
                    Source::None => {}
                }
            }
        }
    }

    /// Exposed inputs whose socket had neither link nor value.
    fn put_exposed(&self, flat: &mut FlatGraph, index: &[Option<usize>]) -> crate::Result<()> {
        for ((node, key), v) in &self.exposed_at {
            let Some(i) = find(&self.raws, node) else {
                return Err(format!(
                    "{}: exposed input names a missing node “{node}”",
                    self.name
                ));
            };
            let Some(to) = index[i] else { continue };
            if let Some(socket) =
                cycles_input(&self.raws[i].node.idname, flat.nodes[to].cycles, key)
                && !flat.nodes[to].values.iter().any(|(s, _)| *s == socket)
            {
                flat.links
                    .retain(|l| !(l.to == to && l.to_socket == socket));
                flat.nodes[to].values.push((socket, v.clone()));
            }
        }
        Ok(())
    }
}

/// A driven socket takes no link from the graph.
fn drop_driven_links(flat: &mut FlatGraph) {
    let driven: Vec<(usize, String)> = flat
        .nodes
        .iter()
        .enumerate()
        .flat_map(|(i, n)| {
            n.values
                .iter()
                .filter(|(_, v)| matches!(v, FlatValue::Driven(_)))
                .map(move |(s, _)| (i, s.clone()))
        })
        .collect();
    flat.links
        .retain(|l| !driven.iter().any(|(i, s)| *i == l.to && *s == l.to_socket));
}
