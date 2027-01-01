//! A MaterialX material as boxes and links for the Node View panel (node
//! editor, A3, slice 1: a read-only view; docs/MATERIALX_GRAPHS.md).
//!
//! Every node the material reaches becomes a `GraphNode` whose `idname`
//! is `mtlx:<category>` (so it is never taken for one of the Cycles node
//! set's), with its set values as inputs and a link per connection.
//! Nodegraph nodes are named `<nodegraph>/<node>`; a nodegraph's own
//! inputs show on the nodes that read them. The material itself is the
//! last node, `<material>`, with its shader inputs.
use super::doc::{Document, Element, Port};
use crate::Result;
use crate::node_graph::{GraphLink, GraphMaterial, GraphNode, SocketRef, SocketType, SocketValue};
use std::collections::BTreeMap;

/// The prefix of a MaterialX node's `idname` in the view.
pub const PREFIX: &str = "mtlx:";

/// The category of a view node (`image` for `mtlx:image`), `None` for a
/// Cycles node.
pub fn category(idname: &str) -> Option<&str> {
    idname.strip_prefix(PREFIX)
}

fn kind(ty: &str) -> SocketType {
    match ty {
        "float" => SocketType::Value,
        "color3" | "color4" => SocketType::Rgba,
        "integer" => SocketType::Int,
        "boolean" => SocketType::Boolean,
        "surfaceshader" | "displacementshader" | "volumeshader" | "material" => SocketType::Shader,
        _ => SocketType::Vector,
    }
}

/// A port's value as the view shows it: numbers, or text.
fn value(p: &Port) -> Option<SocketValue> {
    let v = p.value.as_deref()?;
    let value = match super::doc::numbers(v) {
        Some(n) if !matches!(p.ty.as_str(), "string" | "filename") => serde_json::json!(n),
        _ if p.ty == "filename" => format!("{}{v}", p.fileprefix).into(),
        _ => v.to_owned().into(),
    };
    Some(SocketValue {
        kind: kind(&p.ty),
        value,
    })
}

/// Where a scope's names resolve: the top level, or a nodegraph.
#[derive(Clone, Copy)]
enum Scope<'a> {
    Top,
    Graph(&'a Element),
}

struct View<'a> {
    doc: &'a Document,
    nodes: Vec<GraphNode>,
    links: Vec<GraphLink>,
    done: BTreeMap<String, String>,
    /// The nodegraph outputs being followed: one met again is a loop.
    following: Vec<(String, String)>,
}

impl<'a> View<'a> {
    fn element(&self, scope: Scope<'a>, name: &str) -> Option<&'a Element> {
        match scope {
            Scope::Top => self.doc.element(name),
            Scope::Graph(g) => g.child(name),
        }
    }

    /// The node and output port `p` reads, written once; `None` for a
    /// plain value.
    fn source(&mut self, scope: Scope<'a>, p: &'a Port) -> Option<(String, String)> {
        if let Some(i) = &p.interfacename
            && let Scope::Graph(g) = scope
        {
            return self.source(Scope::Top, g.input(i)?);
        }
        if let Some(ng) = &p.nodegraph {
            let g = self
                .doc
                .elements
                .iter()
                .find(|e| e.category == "nodegraph" && &e.name == ng)?;
            let out = match &p.output {
                Some(o) => g.outputs.iter().find(|q| &q.name == o),
                None => g.outputs.first(),
            }?;
            let key = (g.name.clone(), out.name.clone());
            if self.following.contains(&key) {
                return None;
            }
            self.following.push(key);
            let from = self.source(Scope::Graph(g), out);
            self.following.pop();
            return from;
        }
        let n = p.nodename.as_deref()?;
        let name = self.node(scope, n)?;
        Some((name, p.output.clone().unwrap_or_else(|| "out".into())))
    }

    /// Node `name` of `scope` in the view; its view name.
    fn node(&mut self, scope: Scope<'a>, name: &str) -> Option<String> {
        let view_name = match scope {
            Scope::Top => name.to_owned(),
            Scope::Graph(g) => format!("{}/{name}", g.name),
        };
        if let Some(n) = self.done.get(&view_name) {
            return Some(n.clone());
        }
        let el = self.element(scope, name)?;
        // Marked before its inputs, so a loop stops here.
        self.done.insert(view_name.clone(), view_name.clone());
        let node = self.box_of(scope, el, view_name.clone());
        self.nodes.push(node);
        Some(view_name)
    }

    fn box_of(&mut self, scope: Scope<'a>, el: &'a Element, name: String) -> GraphNode {
        let mut inputs = BTreeMap::new();
        for p in &el.inputs {
            match self.source(scope, p) {
                Some((from, output)) => self.links.push(GraphLink {
                    from: SocketRef::new(&from, &output),
                    to: SocketRef::new(&name, &p.name),
                    extra: Default::default(),
                }),
                None => {
                    // A nodegraph input's value shows on the node reading it.
                    let port = match (&p.interfacename, scope) {
                        (Some(i), Scope::Graph(g)) => g.input(i).unwrap_or(p),
                        _ => p,
                    };
                    if let Some(v) = value(port) {
                        inputs.insert(p.name.clone(), v);
                    }
                }
            }
        }
        let mut props = BTreeMap::new();
        if !el.ty.is_empty() {
            props.insert("type".into(), el.ty.clone().into());
        }
        GraphNode {
            name,
            idname: format!("{PREFIX}{}", el.category),
            props,
            image: None,
            inputs,
            extra: Default::default(),
        }
    }
}

/// Material `material` of `doc` (its first when `None`) as a view graph.
pub fn graph(doc: &Document, material: Option<&str>) -> Result<GraphMaterial> {
    let mat = doc
        .all("surfacematerial")
        .find(|m| material.is_none_or(|n| m.name == n))
        .ok_or("The MaterialX document has no such material")?;
    let mut v = View {
        doc,
        nodes: Vec::new(),
        links: Vec::new(),
        done: BTreeMap::new(),
        following: Vec::new(),
    };
    let out = v.box_of(Scope::Top, mat, mat.name.clone());
    v.nodes.push(out);
    // Nodes that feed nothing still show (NE-14), when the file holds
    // only this material.
    if doc.all("surfacematerial").count() == 1 {
        for name in super::write::dangling(doc) {
            v.node(Scope::Top, &name);
        }
    }
    let (nodes, links) = fold_parts(v.nodes, v.links);
    Ok(GraphMaterial {
        name: mat.name.clone(),
        output: mat.name.clone(),
        nodes,
        links,
        exposed: Vec::new(),
        groups_used: Vec::new(),
        extra: Default::default(),
    })
}

/// The MaterialX type a view node gives (its `type` prop).
fn node_type(n: &GraphNode) -> Option<&str> {
    n.props.get("type").and_then(serde_json::Value::as_str)
}

/// A view value's first number.
fn first_number(v: &SocketValue) -> Option<f64> {
    v.value.as_f64().or_else(|| v.value.get(0)?.as_f64())
}

/// NG-270: extract and combine nodes read back as part wires. An
/// `extract` becomes wires from its source's part (`out.g`); a
/// `combine2/3/4` feeding exactly one input becomes wires into that
/// input's parts (`fg.r`), its unwired parts' numbers becoming the
/// input's value. Anything else stays as it is.
fn fold_parts(
    nodes: Vec<GraphNode>,
    mut links: Vec<GraphLink>,
) -> (Vec<GraphNode>, Vec<GraphLink>) {
    let mut gone = Vec::new();
    let mut values = Vec::new();
    for n in &nodes {
        match n.idname.strip_prefix(PREFIX) {
            Some("extract") => {
                if fold_extract(&nodes, &mut links, n) {
                    gone.push(n.name.clone());
                }
            }
            Some(c) if c.starts_with("combine") => {
                if let Some(v) = fold_combine(&mut links, n) {
                    gone.push(n.name.clone());
                    values.push(v);
                }
            }
            _ => {}
        }
    }
    let mut nodes: Vec<GraphNode> = nodes
        .into_iter()
        .filter(|n| !gone.contains(&n.name))
        .collect();
    links.retain(|l| !gone.iter().any(|g| l.from.node() == g || l.to.node() == g));
    for (node, port, ty, numbers) in values {
        if let Some(n) = nodes.iter_mut().find(|n| n.name == node) {
            n.inputs.insert(
                port,
                SocketValue {
                    kind: kind(&ty),
                    value: serde_json::json!(numbers),
                },
            );
        }
    }
    (nodes, links)
}

/// Rewires what extract `n` feeds to its source's part; false when it
/// can't tell the part (it then stays a node).
fn fold_extract(nodes: &[GraphNode], links: &mut [GraphLink], n: &GraphNode) -> bool {
    use crate::nodes::material_parts::parts;
    let Some(src) = links
        .iter()
        .find(|l| l.to.node() == n.name && l.to.name() == "in")
        .map(|l| l.from.clone())
    else {
        return false;
    };
    let k = n.inputs.get("index").and_then(first_number).unwrap_or(0.) as usize;
    let ty = nodes
        .iter()
        .find(|m| m.name == src.node())
        .and_then(node_type);
    let Some(part) = ty.and_then(parts).and_then(|l| l.get(k)) else {
        return false;
    };
    let from = SocketRef::new(src.node(), &format!("{}.{part}", src.key()));
    for l in links.iter_mut().filter(|l| l.from.node() == n.name) {
        l.from = from.clone();
    }
    true
}

/// Rewires combine `n`'s inputs into the parts of the one input it
/// feeds; the input's value (node, port, type, numbers), or `None` when
/// it feeds anything else.
fn fold_combine(
    links: &mut [GraphLink],
    n: &GraphNode,
) -> Option<(String, String, String, Vec<f64>)> {
    use crate::nodes::material_parts::parts;
    let ty = node_type(n)?;
    let list = parts(ty)?;
    let mut outs = links.iter().filter(|l| l.from.node() == n.name);
    let out = outs.next()?;
    if outs.next().is_some() {
        return None;
    }
    let (node, port) = (out.to.node().to_string(), out.to.key().to_string());
    let mut numbers = Vec::new();
    for (k, part) in list.iter().enumerate() {
        let input = format!("in{}", k + 1);
        match links
            .iter_mut()
            .find(|l| l.to.node() == n.name && l.to.name() == input)
        {
            Some(l) => {
                l.to = SocketRef::new(&node, &format!("{port}.{part}"));
                numbers.push(0.);
            }
            None => numbers.push(n.inputs.get(&input).and_then(first_number).unwrap_or(0.)),
        }
    }
    Some((node, port, ty.to_string(), numbers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materialx::doc;

    #[test]
    fn nodes_links_and_nodegraphs_become_boxes() {
        let d = doc::parse(
            r#"<materialx version="1.39">
  <nodegraph name="NG">
    <input name="tint" type="color3" value="0.5, 0.5, 0.5" />
    <image name="img" type="color3">
      <input name="file" type="filename" value="a.png" />
    </image>
    <multiply name="m" type="color3">
      <input name="in1" type="color3" nodename="img" />
      <input name="in2" type="color3" interfacename="tint" />
    </multiply>
    <output name="out" type="color3" nodename="m" />
  </nodegraph>
  <noise3d name="unused" type="float" />
  <open_pbr_surface name="s" type="surfaceshader">
    <input name="base_color" type="color3" nodegraph="NG" output="out" />
    <input name="specular_roughness" type="float" value="0.3" />
  </open_pbr_surface>
  <surfacematerial name="M" type="material">
    <input name="surfaceshader" type="surfaceshader" nodename="s" />
  </surfacematerial>
</materialx>"#,
        )
        .unwrap();
        let g = graph(&d, None).unwrap();
        let names: Vec<&str> = g.nodes.iter().map(|n| n.name.as_str()).collect();
        // A node feeding nothing shows too, after the material (NE-14).
        assert_eq!(names, ["NG/img", "NG/m", "s", "M", "unused"]);
        assert_eq!(category(&g.nodes[1].idname), Some("multiply"));
        // The nodegraph's input shows on the node that reads it.
        assert_eq!(g.nodes[1].inputs["in2"].numbers(), vec![0.5, 0.5, 0.5]);
        assert_eq!(g.nodes[0].inputs["file"].value, "a.png");
        assert_eq!(g.nodes[2].inputs["specular_roughness"].numbers(), vec![0.3]);
        let link = |from: &str, to: &str| {
            g.links
                .iter()
                .any(|l| l.from.node() == from && l.to.node() == to)
        };
        assert!(link("NG/img", "NG/m") && link("NG/m", "s") && link("s", "M"));
        assert_eq!(g.links.len(), 3);
    }

    #[test]
    fn a_tree_material_shows_its_operandi_nodes() {
        use crate::shader_eval::{Expr, ImageLookup, Input, Principled};
        use crate::shader_tree::Filtering;
        let image = Expr::ImageColor(Box::new(ImageLookup::uv(3, Filtering::Bilinear)));
        let p = Principled {
            kit: None,
            inputs: vec![
                (Input::BaseColor, image.clone()),
                (Input::Roughness, Expr::Luma(Box::new(image))),
            ],
            shader: Default::default(),
            bump: None,
            normal_map: None,
            displacement: None,
            coat_bump: 0.,
            see_through: None,
            rounded_edge: None,
            absorption: None,
            scatter: None,
            thin_walled: false,
            glass_principled: false,
            node: None,
            stack: None,
            values: Vec::new(),
        };
        let text = super::super::tree::write(&p, &crate::Scene::default(), "Wood");
        let g = graph(&doc::parse(&text).unwrap(), None).unwrap();
        let cats: Vec<&str> = g.nodes.iter().filter_map(|n| category(&n.idname)).collect();
        for want in [
            "operandi_texcoord",
            "operandi_image",
            "operandi_luma",
            "operandi_surface",
        ] {
            assert!(cats.contains(&want), "{want}: {cats:?}");
        }
        // The shared picture is one box feeding two.
        assert_eq!(cats.iter().filter(|c| **c == "operandi_image").count(), 1);
    }

    #[test]
    fn a_loop_or_missing_node_doesnt_hang() {
        let d = doc::parse(
            r#"<materialx version="1.39">
  <add name="a" type="float"><input name="in1" type="float" nodename="b" /></add>
  <add name="b" type="float"><input name="in1" type="float" nodename="a" /><input name="in2" type="float" nodename="gone" /></add>
  <open_pbr_surface name="s" type="surfaceshader"><input name="base_weight" type="float" nodename="a" /></open_pbr_surface>
  <surfacematerial name="M" type="material"><input name="surfaceshader" type="surfaceshader" nodename="s" /></surfacematerial>
</materialx>"#,
        )
        .unwrap();
        let g = graph(&d, Some("M")).unwrap();
        assert_eq!(g.nodes.len(), 4);
        assert!(graph(&d, Some("Nope")).is_err());
    }

    /// NG-270: extract and combine nodes read back as part wires.
    #[test]
    fn ng270_extract_and_combine_read_back_as_part_wires() {
        let d = doc::parse(
            r#"<materialx version="1.39">
  <noise3d name="n" type="color3" />
  <constant name="k" type="float"><input name="value" type="float" value="0.5" /></constant>
  <extract name="x" type="float">
    <input name="in" type="color3" nodename="n" />
    <input name="index" type="integer" value="1" />
  </extract>
  <combine3 name="c" type="color3">
    <input name="in1" type="float" value="0.2" />
    <input name="in2" type="float" nodename="k" />
    <input name="in3" type="float" value="0.6" />
  </combine3>
  <mix name="m" type="color3">
    <input name="fg" type="color3" nodename="c" />
    <input name="mix" type="float" nodename="x" />
  </mix>
  <standard_surface name="s" type="surfaceshader">
    <input name="base_color" type="color3" nodename="m" />
  </standard_surface>
  <surfacematerial name="M" type="material">
    <input name="surfaceshader" type="surfaceshader" nodename="s" />
  </surfacematerial>
</materialx>"#,
        )
        .unwrap();
        let g = graph(&d, Some("M")).unwrap();
        let names: Vec<&str> = g.nodes.iter().map(|n| n.name.as_str()).collect();
        assert!(!names.contains(&"x") && !names.contains(&"c"), "{names:?}");
        let has = |from: (&str, &str), to: (&str, &str)| {
            g.links
                .iter()
                .any(|l| (l.from.node(), l.from.key()) == from && (l.to.node(), l.to.key()) == to)
        };
        assert!(has(("n", "out.g"), ("m", "mix")), "{:?}", g.links);
        assert!(has(("k", "out"), ("m", "fg.g")), "{:?}", g.links);
        let m = g.nodes.iter().find(|n| n.name == "m").unwrap();
        assert_eq!(m.inputs["fg"].value, serde_json::json!([0.2, 0.0, 0.6]));
    }
}
