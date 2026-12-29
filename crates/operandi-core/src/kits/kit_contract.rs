//! The part of an API 4 manifest only its worker needs: `[kit]` with its
//! capability lists, `[[meshop]]`, `[[tool]]`, `[[falloff]]` and
//! `[[selection_op]]`. The tables API 4 shares with API 1–3 are read as API 1–3
//! reads them (`kit_worker_package.rs`).
use crate::Result;
use crate::kits::kit_falloff_decl::{self, FalloffDecl};
use crate::kits::kit_manifest::check_meshop_decls;
use crate::kits::kit_manifest::{KitInfo, MANIFEST_FILE, refuse_newer};
use crate::kits::kit_meshop_bulk::WorkerMeshOp;
use crate::kits::kit_selection_op::{self, SelectionOpDecl};
use crate::kits::kit_tool_decl::{self, ToolDecl};
use operandi_kit_api::MANIFEST_API;
use operandi_kit_api::capability::{Catalog, Requirements};
use serde::Deserialize;
use toml::Value;

#[derive(Clone, Debug)]
pub struct KitContract {
    pub kit: KitInfo,
    /// The `[[meshop]]`s, then the steps of tools with `meshop = true`.
    pub meshops: Vec<WorkerMeshOp>,
    pub tools: Vec<ToolDecl>,
    pub falloffs: Vec<FalloffDecl>,
    pub selection_ops: Vec<SelectionOpDecl>,
    requirements: Requirements,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawContract {
    kit: toml::Table,
    #[serde(default, rename = "meshop")]
    meshops: Vec<toml::Table>,
    #[serde(default, rename = "tool")]
    tools: Vec<toml::Table>,
    #[serde(default, rename = "falloff")]
    falloffs: Vec<toml::Table>,
    #[serde(default, rename = "selection_op")]
    selection_ops: Vec<toml::Table>,
}

fn capability_list(kit: &mut toml::Table, name: &str) -> Result<Vec<String>> {
    kit.remove(name)
        .map(|value| {
            value.try_into().map_err(|e: toml::de::Error| {
                format!(
                    "{MANIFEST_FILE}: [kit].{name} must be a list of capability strings: {}",
                    e.message()
                )
            })
        })
        .transpose()
        .map(Option::unwrap_or_default)
}

impl KitContract {
    /// Validate a worker manifest without loading code or registering contributions.
    pub fn parse(text: &str) -> Result<Self> {
        let decode_error = |e: toml::de::Error| format!("{MANIFEST_FILE}: {}", e.message());
        let value: Value = toml::from_str(text).map_err(decode_error)?;
        if let Some(kit) = value.get("kit") {
            refuse_newer(kit, MANIFEST_API)?;
        }
        let RawContract {
            mut kit,
            meshops,
            tools,
            falloffs,
            selection_ops,
        } = value.try_into().map_err(decode_error)?;
        let required = capability_list(&mut kit, "required_capabilities")?;
        let optional = capability_list(&mut kit, "optional_capabilities")?;
        let kit: KitInfo = Value::Table(kit).try_into().map_err(decode_error)?;
        if kit.api_version != MANIFEST_API {
            return Err(format!(
                "Worker contracts need api_version = {MANIFEST_API}"
            ));
        }
        kit.check_metadata()?;
        let requirements = Requirements::parse(&required, &optional)?;
        let mut meshops = meshops
            .into_iter()
            .map(WorkerMeshOp::parse)
            .collect::<Result<Vec<_>>>()?;
        let (tools, steps) = kit_tool_decl::parse(tools)?;
        meshops.extend(steps);
        check_meshop_decls(meshops.iter().map(|op| &op.decl))?;
        Ok(Self {
            kit,
            meshops,
            tools,
            falloffs: kit_falloff_decl::parse(falloffs)?,
            selection_ops: kit_selection_op::parse(selection_ops)?,
            requirements,
        })
    }

    /// Whether the kit names any capability, required or optional.
    pub fn asks_capabilities(&self) -> bool {
        !self.requirements.is_empty()
    }

    /// Call with the capabilities available to this generation before publishing anything.
    pub fn negotiate(&self, offered: &Catalog) -> Result<Catalog> {
        self.requirements.negotiate(offered)
    }
}
