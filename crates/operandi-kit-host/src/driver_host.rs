//! Route typed scene channel batches to enabled API 4 kit generations.
use crate::{EvaluationPort, Workers};
use operandi_core::eval_state::RuntimeHost;
use operandi_core::eval_state::driver_records::Catalog;
use operandi_core::eval_state::drivers::{KitGeneration, Request, Value};
use operandi_kit_api::fixture::EvaluationKind;
use operandi_kit_api::identity::SnapshotBasis;
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) struct DriverHost {
    basis: SnapshotBasis,
    declarations: Catalog,
    routes: BTreeMap<(String, u32), (EvaluationPort, String)>,
}

impl DriverHost {
    pub(crate) fn active(workers: &Workers, basis: SnapshotBasis) -> Option<Arc<dyn RuntimeHost>> {
        let mut host = Self {
            basis,
            declarations: Catalog::new(),
            routes: BTreeMap::new(),
        };
        for (id, activation) in &workers.kits {
            if activation.drivers.is_empty() {
                continue;
            }
            let Some(port) = workers.evaluation(id) else {
                continue;
            };
            for driver in &activation.drivers {
                let key = (driver.kind(id), driver.version);
                host.declarations.insert(key.clone(), driver.declaration());
                host.routes
                    .insert(key, (port.clone(), driver.callback.clone()));
            }
        }
        (!host.routes.is_empty()).then(|| Arc::new(host) as Arc<dyn RuntimeHost>)
    }
}

impl RuntimeHost for DriverHost {
    fn catalog(&self) -> &Catalog {
        &self.declarations
    }

    fn generation(&self, kind: &str, version: u32) -> Option<KitGeneration> {
        let (port, _) = self.routes.get(&(kind.to_string(), version))?;
        port.is_live().then(|| port.generation())
    }

    fn evaluate(&self, request: Request<'_>) -> Result<Vec<Value>, String> {
        let (port, callback) = self
            .routes
            .get(&(request.batch.kind.clone(), request.batch.version))
            .filter(|(port, _)| port.generation() == request.generation)
            .ok_or("Kit driver generation is no longer available")?;
        if self.basis.document != request.document {
            return Err("Kit driver document changed".into());
        }
        let (values, bytes) = port.run(
            EvaluationKind::ChannelDriver,
            callback,
            Some(self.basis),
            arguments(request),
            Vec::new(),
        )?;
        if bytes.is_some() {
            return Err("A channel driver reply cannot carry mesh data".into());
        }
        Ok(values)
    }
}

fn arguments(request: Request<'_>) -> serde_json::Value {
    let outputs: Vec<_> = request
        .batch
        .outputs
        .iter()
        .map(|output| json!({"item": output.target.item, "key": output.target.channel}))
        .collect();
    json!({
        "kind": request.batch.kind,
        "version": request.batch.version,
        "item": request.id.item,
        "slot": request.id.slot,
        "time_ticks": request.time,
        "settings": request.batch.settings,
        "inputs": request.inputs,
        "outputs": outputs,
    })
}
