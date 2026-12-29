//! The Rules section of the Dynamics Solver tab (operandi-core
//! physics_rules.rs): per rule its Target, When, Set and To, an on/off
//! box and a ✕, and Add Rule. Each change replaces the solver's list of
//! rules in one undo step, the same edit `operandi.physics.rule.add`,
//! `rule.set` and `rule.remove` make. Labels are provisional (PHYS-Q30).
use crate::*;
use operandi_core::physics_commands::PhysicsCommand;
use operandi_core::physics_items::SolverEdit;
use operandi_core::physics_rules::{RulePart, SimRule, can_target};

/// Width of a rule's text fields, points.
const TEXT_WIDTH: f32 = 160.;

impl Operandi {
    /// The rows of the solver's rules and Add Rule.
    pub(crate) fn rules_rows(&mut self, ui: &mut Ui, solver: u64, rules: &[SimRule]) {
        let targets: Vec<(Option<u64>, String)> = std::iter::once((None, "None".to_string()))
            .chain(
                (self.editor.scene.items.iter())
                    .filter(|i| can_target(&self.editor.scene, i.id))
                    .map(|i| (Some(i.id), i.name.clone())),
            )
            .collect();
        let mut change: Option<Vec<SimRule>> = None;
        for (n, r) in rules.iter().enumerate() {
            let mut part = None;
            ui.horizontal(|ui| {
                let mut on = r.enabled;
                if crate::option_row::check(ui, &format!("Rule {}", n + 1), &mut on).changed() {
                    part = Some(RulePart::Enabled(on));
                }
                if ui
                    .small_button("✕")
                    .on_hover_text("Delete this rule")
                    .clicked()
                {
                    let mut next = rules.to_vec();
                    next.remove(n);
                    change = Some(next);
                }
            });
            let mut target = r.target;
            let options: Vec<(Option<u64>, &str)> = targets
                .iter()
                .map(|(id, name)| (*id, name.as_str()))
                .collect();
            if crate::option_row::choice(
                ui,
                &format!("rule-target-{solver}-{n}"),
                "Target",
                &mut target,
                &options,
            )
            .inner
            {
                part = Some(RulePart::Target(target));
            }
            let mut every = r.every_substep;
            if crate::option_row::check(ui, "Every Substep", &mut every)
                .on_hover_text("Run after every substep instead of once a frame (particles only)")
                .changed()
            {
                part = Some(RulePart::EverySubstep(every));
            }
            for (label, text, hint, make) in [
                (
                    "When",
                    &r.when,
                    "everywhere",
                    RulePart::When as fn(String) -> RulePart,
                ),
                ("Set", &r.set, "value name or vx, vy, vz", RulePart::Set),
                ("To", &r.to, "expression", RulePart::To),
            ] {
                if let Some(t) = self.rule_text(ui, (solver, n, label), text, hint) {
                    part = Some(make(t));
                }
            }
            if let Some(p) = part {
                let mut next = rules.to_vec();
                p.apply(&mut next[n]);
                change = Some(next);
            }
        }
        if crate::option_row::button(ui, "Add Rule")
            .on_hover_text(
                "A rule sets a value on every particle or point where When holds, once a frame",
            )
            .clicked()
        {
            let mut next = rules.to_vec();
            next.push(SimRule {
                target: targets.get(1).and_then(|t| t.0),
                ..SimRule::default()
            });
            change = Some(next);
        }
        if let Some(rules) = change {
            self.run(Command::Physics(PhysicsCommand::EditSolver {
                item: solver,
                edit: SolverEdit::Rules(rules),
            }));
        }
    }

    /// A rule's text row, committed on Enter or focus loss (UIC-51).
    pub(crate) fn rule_text(
        &mut self,
        ui: &mut Ui,
        key: (u64, usize, &str),
        text: &str,
        hint: &str,
    ) -> Option<String> {
        let id = egui::Id::new(("rule-text", key.0, key.1, key.2));
        let mut draft: String = ui.data_mut(|d| d.get_temp(id).unwrap_or_else(|| text.to_owned()));
        let mut done = None;
        crate::option_row::row(ui, key.2, |ui| {
            let r = ui.add(
                crate::controls::field_edit::singleline(&mut draft)
                    .desired_width(TEXT_WIDTH)
                    .hint_text(hint),
            );
            self.text_editors.insert(r.id);
            crate::numeric_tab::register(ui, &r, Some(&draft));
            if r.changed() {
                ui.data_mut(|d| d.insert_temp(id, draft.clone()));
            }
            if r.lost_focus() {
                ui.data_mut(|d| d.remove::<String>(id));
                if crate::numeric_tab::accepted(&r) && draft != text {
                    done = Some(draft.clone());
                }
            }
        });
        done
    }
}
