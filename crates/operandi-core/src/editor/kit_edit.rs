//! Resolved, owned document edits for the API 4 host.
pub use crate::anim::kit_channels::{ChannelDescriptor, Unit, describe, list};
pub use crate::anim::kit_drivers::{DriverMix, DriverOutput, DriverRecord, DriverStack, combine};
pub use crate::scene_items::kit_package::{PackageRecord, Packages};
use crate::{Command, Editor, Result, Scene};
use operandi_kit_api::identity::ItemId;
use operandi_kit_api::value::{ChannelAddress, Value};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Caps the work staged by one document edit.
const MAX_OPERATIONS: usize = 64;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditPlan {
    pub operations: Vec<Edit>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    Attach {
        item: ItemId,
        package: String,
        record: PackageRecord,
    },
    SetDrivers {
        item: ItemId,
        drivers: DriverStack,
    },
    SetChannel {
        address: ChannelAddress,
        package_version: Option<u32>,
        value: Value,
    },
    SetKey {
        address: ChannelAddress,
        package_version: Option<u32>,
        time: crate::time_tick::Tick,
        value: Value,
    },
    Detach {
        item: ItemId,
        package: String,
        version: u32,
    },
}

impl EditPlan {
    /// Replay a host-resolved plan on an authored scene. The worker boundary
    /// must authorize live replies before using this entry point.
    pub fn replay(self, editor: &mut Editor) -> Result<()> {
        editor.dispatch(Command::KitEdit(Arc::new(self)))
    }

    fn validate_size(&self) -> Result<()> {
        if self.operations.is_empty() || self.operations.len() > MAX_OPERATIONS {
            return Err(format!("A kit edit needs 1–{MAX_OPERATIONS} operations"));
        }
        Ok(())
    }
}

impl Edit {
    fn apply(&self, scene: &mut Scene) -> Result<()> {
        let id = match self {
            Self::Attach { item, .. }
            | Self::Detach { item, .. }
            | Self::SetDrivers { item, .. } => *item,
            Self::SetChannel { address, .. } | Self::SetKey { address, .. } => address.item,
        };
        let item = scene.item(id.0).ok_or("Missing kit edit item")?;
        if item.is_locked() {
            return Err(format!("{} is locked (Assembly > Lock)", item.name));
        }
        match self {
            Self::Attach {
                package, record, ..
            } => scene
                .item_mut(id.0)
                .ok_or("Missing kit edit item")?
                .common
                .kit_packages
                .attach(package.clone(), record.clone()),
            Self::Detach {
                package, version, ..
            } => {
                scene
                    .item_mut(id.0)
                    .ok_or("Missing kit edit item")?
                    .common
                    .kit_packages
                    .detach(package, *version)?;
                scene.animation.channels.retain(|channel, _| {
                    channel.item != id.0
                        || crate::anim::kit_channels::package_field(&channel.channel)
                            .is_none_or(|(kind, _)| kind != package)
                });
                Ok(())
            }
            Self::SetDrivers { item, drivers } => {
                crate::anim::kit_drivers::replace(scene, *item, drivers.clone())
            }
            Self::SetChannel {
                address,
                package_version,
                value,
            } => crate::anim::kit_channels::set(scene, address, *package_version, value),
            Self::SetKey {
                address,
                package_version,
                time,
                value,
            } => crate::anim::kit_channels::set_key(scene, address, *package_version, *time, value),
        }
    }
}

impl Editor {
    pub(super) fn apply_kit_edit(&mut self, plan: Arc<EditPlan>) -> Result<()> {
        if self.session.has_active_task()
            || self.session.armed.is_some()
            || self.selection_start.is_some()
        {
            return Err(
                "Finish or cancel the current tool or selection gesture before a kit edit".into(),
            );
        }
        plan.validate_size()?;
        let before = self.scene.clone();
        for operation in &plan.operations {
            operation.apply(&mut self.scene)?;
        }
        if plan
            .operations
            .iter()
            .any(|edit| matches!(edit, Edit::SetDrivers { .. }))
        {
            crate::meshops::eval_driver_records::resolve(&self.scene, &Default::default())?;
        }
        if before != self.scene {
            // UIC-225/226: one undoable command, with an owned replay payload
            // independent of the capped command-history display.
            let fold = self.history.undo_fold.take();
            let mut record = crate::command_record::CommandRecord::new(
                "Kit Edit",
                crate::command_record::CommandClass::Undoable,
                crate::command_record::Source::Script,
                0.0,
            );
            record.resolved_kit_edit = Some(plan);
            self.history.pending_records.0.push(record);
            self.record("Kit Edit".into(), before);
            self.history.undo_fold = fold;
            self.revision = self.revision.wrapping_add(1);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{camera_light::LightKind, persistence};
    use serde_json::json;

    const LOOM: &str = "loom.profile";

    fn light_scene() -> (Editor, ItemId) {
        let mut editor = Editor::default();
        editor
            .dispatch(Command::NewLight(LightKind::Point))
            .unwrap();
        let id = ItemId(editor.scene.active().unwrap().id);
        (editor, id)
    }

    fn attach(item: ItemId) -> Edit {
        let mut record = PackageRecord::new(1, json!({"gain": 0.5, "future": {"shape": [1, 2]}}));
        record.extra.insert("future_envelope".into(), json!(true));
        Edit::Attach {
            item,
            package: LOOM.into(),
            record,
        }
    }

    /// `item.channel` writes what it reads: a kit's field on an item.
    #[test]
    fn item_channel_sets_a_kits_field_in_one_undo_step() {
        use crate::channels::{Target, get, set};
        let (mut editor, id) = light_scene();
        let target = Target::Item(id.0);
        assert!(set(&mut editor, target, "loom.profile.gain", "1").is_err());
        let plan = EditPlan {
            operations: vec![attach(id)],
        };
        plan.replay(&mut editor).unwrap();
        let before = editor.scene.clone();
        let mark = editor.history.history_mark;
        set(&mut editor, target, "loom.profile.gain", "0.75").unwrap();
        assert_eq!(editor.steps_since(mark), 1);
        assert_eq!(
            get(&editor.scene, target, "loom.profile.gain").unwrap(),
            "0.75"
        );
        editor.dispatch(Command::Undo).unwrap();
        assert_eq!(editor.scene, before);
        for (name, value) in [
            ("loom.profile.gain", "much"),
            ("loom.profile.none", "1"),
            ("loom.other.gain", "1"),
        ] {
            assert!(set(&mut editor, target, name, value).is_err(), "{name}");
        }
        assert_eq!(editor.scene, before);
    }

    #[test]
    fn kit_edit_round_trips_on_a_light_without_loom() {
        let (mut editor, id) = light_scene();
        editor.dispatch(Command::NewLight(LightKind::Spot)).unwrap();
        let selected = editor.scene.selection.item.unwrap();
        let base = editor.scene.clone();
        let mark = editor.history.history_mark;
        let plan = EditPlan {
            operations: vec![attach(id)],
        };
        plan.clone().replay(&mut editor).unwrap();
        assert_eq!(editor.steps_since(mark), 1);
        assert_eq!(editor.scene.selection.item, Some(selected));
        assert!(editor.scene.item(id.0).unwrap().light.is_some());
        assert!(editor.scene.item(id.0).unwrap().kit.is_none());

        let mut replayed = Editor {
            scene: base.clone(),
            ..Editor::default()
        };
        let record = &editor.history.undo.last().unwrap().records.0[0];
        (**record.resolved_kit_edit.as_ref().unwrap())
            .clone()
            .replay(&mut replayed)
            .unwrap();
        assert_eq!(editor.scene, replayed.scene);
        let after = editor.scene.clone();
        editor.dispatch(Command::Undo).unwrap();
        assert_eq!(editor.scene, base);
        editor.dispatch(Command::Redo).unwrap();
        assert_eq!(editor.scene, after);

        let bytes = persistence::encode(&after).unwrap();
        let plain: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let previous: serde_json::Value =
            serde_json::from_slice(&persistence::encode(&base).unwrap()).unwrap();
        assert_eq!(plain["version"], 113);
        assert!(previous["version"].as_u64().unwrap() < 113);
        let mut reopened = Editor {
            scene: persistence::decode(&bytes).unwrap(),
            ..Editor::default()
        };
        let saved_package = after.item(id.0).unwrap().common.kit_packages.clone();
        assert_eq!(
            reopened.scene.item(id.0).unwrap().common.kit_packages,
            saved_package
        );
        reopened.dispatch(Command::DeleteItem).unwrap();
        let saved_again =
            persistence::decode(&persistence::encode(&reopened.scene).unwrap()).unwrap();
        assert_eq!(
            saved_again.item(id.0).unwrap().common.kit_packages,
            saved_package
        );
    }

    #[test]
    fn kit_edit_rejects_an_invalid_batch_without_publishing() {
        let (mut editor, id) = light_scene();
        let base = editor.scene.clone();
        let mark = editor.history.history_mark;
        let plan = EditPlan {
            operations: vec![attach(id), attach(id)],
        };
        assert!(plan.replay(&mut editor).is_err());
        assert!(
            EditPlan {
                operations: vec![attach(ItemId(u64::MAX))]
            }
            .replay(&mut editor)
            .is_err()
        );
        assert_eq!(editor.scene, base);
        assert_eq!(editor.history.history_mark, mark);
    }

    #[test]
    fn kit_edit_rejects_an_incompatible_detach() {
        let (mut editor, id) = light_scene();
        EditPlan {
            operations: vec![attach(id)],
        }
        .replay(&mut editor)
        .unwrap();
        let detach = |version| EditPlan {
            operations: vec![Edit::Detach {
                item: id,
                package: LOOM.into(),
                version,
            }],
        };
        assert!(detach(2).replay(&mut editor).is_err());
        detach(1).replay(&mut editor).unwrap();
        assert!(
            editor
                .scene
                .item(id.0)
                .unwrap()
                .common
                .kit_packages
                .is_empty()
        );
        editor.dispatch(Command::Undo).unwrap();
        assert!(
            editor
                .scene
                .item(id.0)
                .unwrap()
                .common
                .kit_packages
                .get(LOOM)
                .is_some()
        );
    }
}

#[cfg(test)]
mod animation_tests {
    use super::*;
    use crate::camera_light::LightKind;
    use crate::time_tick::Tick;
    use serde_json::json;

    #[test]
    fn kit_edit_keys_and_driver_order_survive_reopen_and_reject_cycles() {
        let mut editor = Editor::default();
        editor
            .dispatch(Command::NewLight(LightKind::Point))
            .unwrap();
        let item = ItemId(editor.scene.active().unwrap().id);
        let gain = ChannelAddress {
            item,
            key: "loom.profile.gain".into(),
        };
        let light = ChannelAddress {
            item,
            key: "intensity".into(),
        };
        let key = |address, package_version, seconds, v| Edit::SetKey {
            address,
            package_version,
            time: Tick::from_seconds(seconds),
            value: Value::Number(v),
        };
        EditPlan {
            operations: vec![
                Edit::Attach {
                    item,
                    package: "loom.profile".into(),
                    record: PackageRecord::new(1, json!({"gain": 0.0})),
                },
                key(gain.clone(), Some(1), 0.0, 0.0),
                key(gain.clone(), Some(1), 2.0, 1.0),
                key(light.clone(), None, 0.0, 1.0),
                key(light.clone(), None, 2.0, 3.0),
            ],
        }
        .replay(&mut editor)
        .unwrap();
        editor
            .set_current_time(Tick::from_seconds(1.0), false)
            .unwrap();
        assert_eq!(
            describe(&editor.scene, gain.clone()).unwrap().value,
            Value::Number(0.5)
        );
        assert_eq!(
            describe(&editor.scene, light).unwrap().value,
            Value::Number(2.0)
        );

        let make_driver = |kind: &str, inputs, mix| DriverRecord {
            kind: kind.into(),
            version: 1,
            settings: json!({"future_option": true}),
            inputs,
            outputs: vec![DriverOutput {
                channel: gain.key.clone(),
                mix,
            }],
        };
        let first = make_driver("loom.profile_driver", vec![], DriverMix::Override);
        let second = make_driver("loom.trim", vec![], DriverMix::Blend { weight: 0.25 });
        let set_drivers = |records| EditPlan {
            operations: vec![Edit::SetDrivers {
                item,
                drivers: DriverStack::new(records).unwrap(),
            }],
        };
        set_drivers(vec![first.clone(), second.clone()])
            .replay(&mut editor)
            .unwrap();
        let before = editor.scene.clone();
        set_drivers(vec![second.clone(), first.clone()])
            .replay(&mut editor)
            .unwrap();
        editor.dispatch(Command::Undo).unwrap();
        assert_eq!(editor.scene, before);
        let result = combine(&first, &[Value::Number(0.5)], &[Value::Number(0.0)]).unwrap();
        assert_eq!(
            combine(&second, &result, &[Value::Number(1.0)]).unwrap(),
            [Value::Number(0.25)]
        );

        let cyclic = make_driver("loom.cycle", vec![Some(gain.clone())], DriverMix::Override);
        assert!(
            set_drivers(vec![cyclic])
                .replay(&mut editor)
                .unwrap_err()
                .contains("loom.profile.gain")
        );
        assert_eq!(editor.scene, before);
        let bytes = crate::persistence::encode(&before).unwrap();
        let reopened = crate::persistence::decode(&bytes).unwrap();
        assert_eq!(
            reopened.item(item.0).unwrap().common.kit_drivers.records(),
            &[first, second]
        );
    }
}
