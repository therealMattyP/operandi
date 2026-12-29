//! What a node declares: its inputs with their types and defaults, and its
//! outputs, from its own document's definitions or the bundled libraries.
//! Editing a graph asks this before it changes an input.
use super::doc::{Document, Element, Port};
use super::stdlib;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The type of a node with several outputs.
pub const MULTI_OUTPUT: &str = "multioutput";
/// A definition inherits from at most this many others.
const MAX_INHERITED: usize = 8;

/// The inputs and outputs of one node.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Declared {
    /// The definition's name (`ND_noise3d_color3`); empty for a node graph,
    /// which declares its own ports.
    pub def: String,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
}
impl Declared {
    pub fn input(&self, name: &str) -> Option<&Port> {
        self.inputs.iter().find(|p| p.name == name)
    }
    pub fn output(&self, name: &str) -> Option<&Port> {
        self.outputs.iter().find(|p| p.name == name)
    }
}

/// One definition with everything it inherits.
struct Definition {
    ports: Declared,
    version: Option<String>,
    is_default: bool,
}

impl Definition {
    /// Definition `def`; what it inherits is found by name in `among`.
    fn new<'a>(def: &'a Element, among: &impl Fn(&str) -> Option<&'a Element>) -> Self {
        // The definition, then what it inherits, one after the other.
        let mut chain = vec![def];
        while let Some(base) = chain[chain.len() - 1]
            .attrs
            .get("inherit")
            .and_then(|n| among(n))
            .filter(|_| chain.len() <= MAX_INHERITED)
        {
            chain.push(base);
        }
        let mut ports = Declared {
            def: def.name.clone(),
            ..Default::default()
        };
        // Inherited ports come first; a definition's own say replaces them.
        for d in chain.iter().rev() {
            merge(&mut ports.inputs, &d.inputs);
            merge(&mut ports.outputs, &d.outputs);
        }
        Definition {
            ports,
            version: def.attrs.get("version").cloned(),
            is_default: def
                .attrs
                .get("isdefaultversion")
                .is_some_and(|v| v == "true"),
        }
    }

    /// Whether it gives what `el` says it gives.
    fn gives(&self, el: &Element) -> bool {
        let outputs = &self.ports.outputs;
        match el.ty.as_str() {
            "" => true,
            MULTI_OUTPUT => outputs.len() > 1,
            ty => outputs.len() == 1 && outputs[0].ty == ty,
        }
    }

    /// How badly it fits `el`, least first: how many of `el`'s own inputs
    /// it doesn't declare with their type, then whether it is another
    /// version than `el` means.
    fn misfit(&self, el: &Element) -> (usize, bool) {
        let strangers = el.inputs.iter().filter(|p| {
            self.ports
                .input(&p.name)
                .is_none_or(|i| !p.ty.is_empty() && i.ty != p.ty)
        });
        let other_version = match el.attrs.get("version") {
            Some(v) => self.version.as_ref() != Some(v),
            None => self.version.is_some() && !self.is_default,
        };
        (strangers.count(), other_version)
    }
}

/// Adds `more` to `ports`, each in place of one with its name.
fn merge(ports: &mut Vec<Port>, more: &[Port]) {
    for p in more {
        match ports.iter_mut().find(|q| q.name == p.name) {
            Some(q) => *q = p.clone(),
            None => ports.push(p.clone()),
        }
    }
}

/// The bundled definitions by the node they define, in library order.
fn bundled() -> &'static BTreeMap<&'static str, Vec<Definition>> {
    static BY: OnceLock<BTreeMap<&'static str, Vec<Definition>>> = OnceLock::new();
    BY.get_or_init(|| {
        let named = |name: &str| stdlib::all_defs().find(|d| d.name == name);
        let mut out: BTreeMap<&str, Vec<Definition>> = BTreeMap::new();
        for d in stdlib::all_defs() {
            if let Some(node) = d.attrs.get("node") {
                out.entry(node)
                    .or_default()
                    .push(Definition::new(d, &named));
            }
        }
        out
    })
}

/// The definitions `doc` itself brings for nodes of category `node`.
fn own(doc: &Document, node: &str) -> Vec<Definition> {
    let named = |name: &str| {
        let bundled = stdlib::all_defs().map(|d| -> &Element { d });
        doc.all("nodedef").chain(bundled).find(|d| d.name == name)
    };
    doc.all("nodedef")
        .filter(|d| d.attrs.get("node").is_some_and(|n| n == node))
        .map(|d| Definition::new(d, &named))
        .collect()
}

/// What `el`, a node of `doc`, declares; `None` for a kind of node that
/// neither the document nor the bundled libraries define. Of several
/// definitions (a colour times a colour, or times a number) it is the one
/// `el`'s own inputs fit best.
pub fn of(doc: &Document, el: &Element) -> Option<Declared> {
    if el.category == "nodegraph" {
        return Some(Declared {
            def: String::new(),
            inputs: el.inputs.clone(),
            outputs: el.outputs.clone(),
        });
    }
    let own = own(doc, &el.category);
    let bundled = bundled().get(el.category.as_str());
    let all = || own.iter().chain(bundled.into_iter().flatten());
    if let Some(name) = el.attrs.get("nodedef")
        && let Some(d) = all().find(|d| &d.ports.def == name)
    {
        return Some(d.ports.clone());
    }
    all()
        .filter(|d| d.gives(el))
        // The first of equals: `min_by_key` keeps the libraries' order.
        .min_by_key(|d| d.misfit(el))
        .map(|d| d.ports.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materialx::doc::parse;

    fn of_first(inner: &str) -> Option<Declared> {
        let doc = parse(&format!("<materialx version=\"1.39\">{inner}</materialx>")).unwrap();
        let el = doc.elements.last().unwrap();
        of(&doc, el)
    }

    #[test]
    fn a_node_gets_the_definition_its_inputs_fit() {
        let d = of_first(r#"<multiply name="m" type="color3"/>"#).unwrap();
        assert_eq!(d.input("in2").unwrap().ty, "color3");
        let d = of_first(
            r#"<multiply name="m" type="color3"><input name="in2" type="float" value="2"/></multiply>"#,
        )
        .unwrap();
        assert_eq!(d.def, "ND_multiply_color3FA");
        assert_eq!(d.input("in2").unwrap().ty, "float");
        assert_eq!(d.outputs[0].name, "out");
        assert!(of_first(r#"<nonsense name="m" type="color3"/>"#).is_none());
    }

    #[test]
    fn surfaces_have_their_inputs_and_defaults() {
        for (node, input, default) in [
            ("open_pbr_surface", "base_weight", "1"),
            ("standard_surface", "base", "1"),
            ("gltf_pbr", "metallic", "1"),
            ("UsdPreviewSurface", "roughness", "0.5"),
        ] {
            let d = of_first(&format!(r#"<{node} name="s" type="surfaceshader"/>"#)).unwrap();
            let v: f64 = d
                .input(input)
                .unwrap()
                .value
                .as_ref()
                .unwrap()
                .parse()
                .unwrap();
            assert_eq!(v, default.parse::<f64>().unwrap(), "{node}");
        }
        let d = of_first(r#"<surfacematerial name="m" type="material"/>"#).unwrap();
        assert_eq!(d.input("surfaceshader").unwrap().ty, "surfaceshader");
    }

    #[test]
    fn a_definition_that_inherits_its_output_is_found() {
        let d = of_first(r#"<standard_surface name="Surface" type="surfaceshader"/>"#).unwrap();
        assert_eq!(d.input("base").unwrap().value.as_deref(), Some("1.0"));
        assert_eq!(d.outputs.len(), 1);
    }

    #[test]
    fn own_definitions_and_node_graphs_say_their_own_ports() {
        let d = of_first(
            r#"<nodedef name="ND_mine" node="mine"><input name="a" type="float" value="3"/><output name="o" type="color3"/></nodedef>
            <mine name="m" type="color3"/>"#,
        )
        .unwrap();
        assert_eq!((d.def.as_str(), d.inputs.len()), ("ND_mine", 1));
        assert_eq!(d.outputs[0].name, "o");
        let d = of_first(
            r#"<nodegraph name="g"><input name="a" type="float" value="3"/><output name="o" type="color3"/></nodegraph>"#,
        )
        .unwrap();
        assert!(d.def.is_empty() && d.input("a").is_some() && d.output("o").is_some());
        let d = of_first(r#"<separate3 name="s" type="multioutput"/>"#).unwrap();
        assert_eq!(d.outputs.len(), 3);
    }
}
