//! Render passes: named variants of one scene, for rendering the same
//! scene several ways (colourways, lighting setups, product variants).
//!
//! A **pass group** holds a list of channels (any item channel, shader
//! layer channel or scene channel `item.channel` can set) and a list of
//! **passes**. A pass stores an override value for some of the group's
//! channels; a channel a pass stores nothing for *inherits* the base value
//! (what the scene holds with no pass of the group active). At most one
//! pass per group is active; activating it writes its overrides into the
//! scene, deactivating puts the base back. Several groups can be active at
//! once (one pass each), which is what combinations render.
//!
//! While a pass is active, an edit to one of the group's channels goes
//! into that pass: [`sync`] runs after every undo step and moves the
//! changed value into the active pass's overrides. Editing an inactive
//! pass (from the pass table or `operandi.pass.setValue`) never switches
//! passes.
//!
//! Behaviour follows Leonard Billeke's PassMonkey kit (MIT; see docs/DEPENDENCIES.md),
//! rewritten for Operandi's own scene model; no spec yet, so choices here
//! are provisional (RP-Q* in docs/SPECIFICATION_QUESTIONS.md).
//!
//! Saved with the scene (native version 73). Every change is one undo
//! step; picking the group the table shows is view state.
use crate::channels::Target;
use crate::{Command, Editor, Result, Scene};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Longest group or pass name, bytes.
pub const MAX_NAME: usize = 256;
/// Most channels in one group.
pub const MAX_CHANNELS: usize = 10_000;
/// Most passes in one group.
pub const MAX_PASSES: usize = 4096;
/// Most pass groups in a scene.
pub const MAX_GROUPS: usize = 1024;

// ------------------------------------------------------------ addresses

/// One channel a pass group carries: what `item.channel` addresses.
/// Saved as text: `3:pos.X` (item 3), `layer:7:diffuse_amount` (shader
/// layer 7) or `scene:fps`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ChannelAddr {
    pub target: AddrTarget,
    pub name: String,
}

/// Where a [`ChannelAddr`]'s channel lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AddrTarget {
    Item(u64),
    Layer(u64),
    Scene,
}

impl ChannelAddr {
    pub fn item(id: u64, name: &str) -> Self {
        ChannelAddr {
            target: AddrTarget::Item(id),
            name: name.to_owned(),
        }
    }
    pub fn layer(id: u64, name: &str) -> Self {
        ChannelAddr {
            target: AddrTarget::Layer(id),
            name: name.to_owned(),
        }
    }
    pub fn scene(name: &str) -> Self {
        ChannelAddr {
            target: AddrTarget::Scene,
            name: name.to_owned(),
        }
    }
    /// The text form (see the type).
    pub fn text(&self) -> String {
        match self.target {
            AddrTarget::Item(id) => format!("{id}:{}", self.name),
            AddrTarget::Layer(id) => format!("layer:{id}:{}", self.name),
            AddrTarget::Scene => format!("scene:{}", self.name),
        }
    }
    /// Reads the text form; `item:3:pos.X` is accepted for an item too.
    pub fn parse(text: &str) -> Result<Self> {
        let bad =
            || format!("A pass channel is item:name, layer:id:name or scene:name, not \"{text}\"");
        let t = text.trim();
        let (head, rest) = t.split_once(':').ok_or_else(bad)?;
        let named = |id: &str, name: &str, layer: bool| -> Result<Self> {
            let id: u64 = id.trim().parse().map_err(|_| bad())?;
            let name = name.trim();
            if name.is_empty() {
                return Err(bad());
            }
            Ok(if layer {
                Self::layer(id, name)
            } else {
                Self::item(id, name)
            })
        };
        match head.trim().to_ascii_lowercase().as_str() {
            "scene" if !rest.trim().is_empty() => Ok(Self::scene(rest.trim())),
            "layer" => {
                let (id, name) = rest.split_once(':').ok_or_else(bad)?;
                named(id, name, true)
            }
            "item" => {
                let (id, name) = rest.split_once(':').ok_or_else(bad)?;
                named(id, name, false)
            }
            _ => named(head, rest, false),
        }
    }
    /// The `item.channel` target.
    pub fn channel_target(&self) -> Target {
        match self.target {
            AddrTarget::Item(id) => Target::Item(id),
            AddrTarget::Layer(id) => Target::Layer(id),
            AddrTarget::Scene => Target::Scene,
        }
    }
    /// Whether the item or layer it names still exists.
    pub fn exists(&self, scene: &Scene) -> bool {
        match self.target {
            AddrTarget::Item(id) => scene.item(id).is_some(),
            AddrTarget::Layer(id) => scene.render_shader_tree().get(id).is_some(),
            AddrTarget::Scene => true,
        }
    }
    /// "Cube › pos.X", for tables and messages.
    pub fn label(&self, scene: &Scene) -> String {
        match self.target {
            AddrTarget::Item(id) => match scene.item(id) {
                Some(i) => format!("{} › {}", i.name, self.name),
                None => self.text(),
            },
            AddrTarget::Layer(id) => match scene.render_shader_tree().get(id) {
                Some(n) => format!("{} › {}", n.name, self.name),
                None => self.text(),
            },
            AddrTarget::Scene => format!("Scene › {}", self.name),
        }
    }
    /// The owner's name alone ("Cube"), for grouping table rows.
    pub fn owner(&self, scene: &Scene) -> String {
        match self.target {
            AddrTarget::Item(id) => scene
                .item(id)
                .map_or_else(|| format!("#{id}"), |i| i.name.clone()),
            AddrTarget::Layer(id) => scene
                .render_shader_tree()
                .get(id)
                .map_or_else(|| format!("layer #{id}"), |n| n.name.clone()),
            AddrTarget::Scene => "Scene".into(),
        }
    }
}

impl From<ChannelAddr> for String {
    fn from(a: ChannelAddr) -> String {
        a.text()
    }
}
impl TryFrom<String> for ChannelAddr {
    type Error = String;
    fn try_from(s: String) -> Result<Self> {
        ChannelAddr::parse(&s)
    }
}

/// The value channel `a` holds now, as text (`item.channel ?` gives the
/// same); transform and rig channels that only the animation layer knows
/// come as plain numbers.
pub fn read(scene: &Scene, a: &ChannelAddr) -> Option<String> {
    if !a.exists(scene) {
        return None;
    }
    if let Ok(v) = crate::channels::get(scene, a.channel_target(), &a.name) {
        return Some(v);
    }
    if let AddrTarget::Item(id) = a.target {
        let key = crate::animation::ChannelKey::new(id, &a.name);
        return crate::animation::read(scene, &key).map(number_text);
    }
    None
}

fn number_text(v: f64) -> String {
    // Shortest text that reads back to the same number.
    format!("{v}")
}

/// Whether `a` is a channel that passes can carry: it has a value now
/// and is not a whole-matrix or read-only one.
pub fn carriable(scene: &Scene, a: &ChannelAddr) -> bool {
    read(scene, a).is_some()
}

/// Writes `value` into channel `a` as an editor command (recorded; the
/// caller folds the steps into one).
fn write(e: &mut Editor, a: &ChannelAddr, value: &str) -> Result<()> {
    if !a.exists(&e.scene) {
        return Err(format!("{} no longer exists", a.text()));
    }
    let target = a.channel_target();
    match crate::channels::command_for(&e.scene, target, &a.name, value) {
        Ok(command) => e.dispatch(command),
        Err(err) => {
            // Transform and rig channels: the animation layer writes them.
            if let AddrTarget::Item(id) = a.target
                && crate::channels::find(&e.scene, target, &a.name).is_none()
            {
                let key = crate::animation::ChannelKey::new(id, &a.name);
                if crate::animation::read(&e.scene, &key).is_some() {
                    let v: f64 = value
                        .trim()
                        .parse()
                        .map_err(|_| format!("{} takes a number, not \"{value}\"", a.text()))?;
                    return crate::animation::write(&mut e.scene, &key, v);
                }
            }
            Err(err)
        }
    }
}

// ------------------------------------------------------------ data

/// One render pass: its overrides and whether batch renders include it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderPass {
    /// From the scene's id counter, so renames keep links.
    pub id: u64,
    pub name: String,
    /// Rendered by a batch render (PassMonkey's Render row / "eye").
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub render: bool,
    /// What the pass stores: channel → value text. Channels missing here
    /// inherit the base.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<ChannelAddr, String>,
}

fn yes() -> bool {
    true
}
fn is_yes(b: &bool) -> bool {
    *b
}

/// A pass group: its channels, passes and which one is active.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PassGroup {
    pub id: u64,
    pub name: String,
    /// The channels the passes may override, in the order added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channels: Vec<ChannelAddr>,
    /// The group's items, in the order added (native version 78). They
    /// are the group's own list of what it is about: the Groups panel
    /// shows them, clicking the list selects them, the Channels picker
    /// offers their channels and Passes From Items uses them when nothing
    /// is selected. Membership alone changes no value (RP-Q11).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passes: Vec<RenderPass>,
    /// The active pass, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<u64>,
    /// While a pass is active: the values the channels had before it was
    /// (what deactivating puts back). Empty while none is.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub base: BTreeMap<ChannelAddr, String>,
    /// Written by Combinations > To Pass Group; left out of the
    /// combination categories by default.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub output: bool,
}

/// Every pass group of a scene, and the one the pass table shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderPasses {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<PassGroup>,
    /// The group the pass table shows (view state, saved so a scene
    /// reopens on it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<u64>,
    /// The groups combinations pick from, in order (empty: every group
    /// that isn't an output).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<u64>,
    /// The combination list: one pass from each of several groups.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub combinations: Vec<Combination>,
}

/// One combination: a pass from each of several groups, rendered at once.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Combination {
    /// Pass ids, one per group, in category order.
    pub passes: Vec<u64>,
    /// Ticked for rendering.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub render: bool,
}

impl RenderPasses {
    pub fn is_default(&self) -> bool {
        self.groups.is_empty()
            && self.current.is_none()
            && self.categories.is_empty()
            && self.combinations.is_empty()
    }
}

/// A batch render the app runs (it needs Cycles): each run activates
/// passes, renders one picture to `<name>_<label>.<format>` and moves on;
/// the passes active before come back at the end.
#[derive(Clone, Debug, PartialEq)]
pub enum PassRequest {
    Render(PassBatch),
    Cancel,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PassBatch {
    pub runs: Vec<PassRun>,
    /// Folder; `None`: the project's renders folder.
    pub folder: Option<String>,
    pub name: String,
    /// `png` or `exr`.
    pub format: String,
    pub samples: Option<u32>,
    pub size: Option<[u32; 2]>,
    pub camera: Option<u64>,
    /// Frames to render each run at, in order; empty: one picture per run
    /// at the current time. With frames, run `r` renders every frame
    /// before run `r + 1` starts (one pass switch per run).
    pub frames: Vec<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PassRun {
    /// For the file name and the Image Viewer's Pass list.
    pub label: String,
    /// (group, pass) to activate before rendering.
    pub activate: Vec<(u64, u64)>,
    /// A shot list run (shots/shot_render.rs): the shot to enter, with
    /// `activate` as its pass combination; its file name is the label
    /// alone.
    pub shot: Option<u64>,
    /// This run's own frames, instead of the batch's.
    pub frames: Option<Vec<i64>>,
}

impl PassBatch {
    /// The frames run `r` renders (empty: one picture at the current time).
    fn run_frames<'a>(&'a self, r: &'a PassRun) -> &'a [i64] {
        r.frames.as_deref().unwrap_or(&self.frames)
    }

    /// Pictures in all: one per run, or one per run and frame.
    pub fn pictures(&self) -> usize {
        self.runs
            .iter()
            .map(|r| self.run_frames(r).len().max(1))
            .sum()
    }

    /// Picture `k`'s run and frame (`None`: the current time).
    pub fn picture(&self, k: usize) -> (&PassRun, Option<i64>) {
        let (r, i) = self.place(k);
        let run = &self.runs[r];
        (run, self.run_frames(run).get(i).copied())
    }

    /// Picture `k` as (run index, picture index inside the run).
    fn place(&self, mut k: usize) -> (usize, usize) {
        for (r, run) in self.runs.iter().enumerate() {
            let n = self.run_frames(run).len().max(1);
            if k < n {
                return (r, k);
            }
            k -= n;
        }
        (self.runs.len().saturating_sub(1), 0)
    }

    /// Whether picture `k` is its run's first (where passes switch).
    pub fn first_of_run(&self, k: usize) -> bool {
        self.place(k).1 == 0
    }

    /// The file picture `k` writes: `<name>_<pass>.<format>`, with
    /// `_<frame>` (four digits, `-` below 0) before the extension when the
    /// batch renders frames.
    pub fn path(&self, folder: &std::path::Path, k: usize) -> std::path::PathBuf {
        let (run, frame) = self.picture(k);
        let frame = frame.map_or_else(String::new, |f| {
            let sign = if f < 0 { "-" } else { "" };
            format!("_{sign}{:04}", f.unsigned_abs())
        });
        if run.shot.is_some() {
            return folder.join(format!(
                "{}{frame}.{}",
                safe_file_part(&run.label),
                self.format
            ));
        }
        folder.join(format!(
            "{}_{}{frame}.{}",
            safe_file_part(&self.name),
            safe_file_part(&run.label),
            self.format
        ))
    }
}

/// `operandi.pass.render`'s frames: `frames:true` is the current range,
/// `start:`/`end:` an explicit one (either defaults to the current
/// range's end); none of them: no frames, the current time.
fn batch_frames(scene: &Scene, a: &serde_json::Map<String, Value>) -> Result<Vec<i64>> {
    let number = |k: &str| -> Result<Option<i64>> {
        match a.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => v
                .as_f64()
                .or_else(|| v.as_str().and_then(|t| t.trim().parse().ok()))
                .map(|f| Some(f.round() as i64))
                .ok_or_else(|| format!("{k} is a frame number")),
        }
    };
    let (start, end) = (number("start")?, number("end")?);
    if !bool_arg(a, "frames")?.unwrap_or(false) && start.is_none() && end.is_none() {
        return Ok(Vec::new());
    }
    let rate = scene.time.rate;
    let (r0, r1) = crate::animation::current_range(scene);
    let whole = |t| crate::animation::frames(rate, t).round() as i64;
    let (start, end) = (start.unwrap_or(whole(r0)), end.unwrap_or(whole(r1)));
    if start > end {
        return Err("The range's start is after its end".into());
    }
    if end - start > 100_000 {
        return Err("That range is too long".into());
    }
    Ok((start..=end).collect())
}

/// `text` with characters file systems refuse made `_` ("Body + Look"
/// stays as it is).
pub fn safe_file_part(text: &str) -> String {
    let t: String = text
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let t = t.trim().trim_matches('.').to_owned();
    if t.is_empty() { "_".into() } else { t }
}

impl PassGroup {
    pub fn pass(&self, id: u64) -> Option<&RenderPass> {
        self.passes.iter().find(|p| p.id == id)
    }
    fn pass_mut(&mut self, id: u64) -> Option<&mut RenderPass> {
        self.passes.iter_mut().find(|p| p.id == id)
    }
    pub fn active_pass(&self) -> Option<&RenderPass> {
        self.active.and_then(|id| self.pass(id))
    }
    /// The base value of `a`: the saved one while a pass is active, else
    /// what the scene holds.
    pub fn base_value(&self, scene: &Scene, a: &ChannelAddr) -> Option<String> {
        if self.active.is_some()
            && let Some(v) = self.base.get(a)
        {
            return Some(v.clone());
        }
        read(scene, a)
    }
    /// What pass `pass` shows for `a`, and whether it stores it (else the
    /// value is the base it inherits). The active pass shows the scene.
    pub fn value(&self, scene: &Scene, pass: u64, a: &ChannelAddr) -> Option<(String, bool)> {
        let p = self.pass(pass)?;
        let held = p.values.contains_key(a);
        if self.active == Some(pass) {
            return read(scene, a).map(|v| (v, held));
        }
        match p.values.get(a) {
            Some(v) => Some((v.clone(), true)),
            None => self.base_value(scene, a).map(|v| (v, false)),
        }
    }
    /// Pass ids in order whose `render` is on.
    pub fn render_list(&self) -> Vec<u64> {
        self.passes
            .iter()
            .filter(|p| p.render)
            .map(|p| p.id)
            .collect()
    }
    /// Pass names used more than once (combinations and CSV go by name).
    pub fn duplicate_names(&self) -> Vec<String> {
        let mut seen = std::collections::BTreeSet::new();
        let mut twice = std::collections::BTreeSet::new();
        for p in &self.passes {
            if !seen.insert(p.name.as_str()) {
                twice.insert(p.name.clone());
            }
        }
        twice.into_iter().collect()
    }
}

impl Scene {
    pub fn pass_group(&self, id: u64) -> Option<&PassGroup> {
        self.render_passes.groups.iter().find(|g| g.id == id)
    }
    fn pass_group_mut(&mut self, id: u64) -> Result<&mut PassGroup> {
        self.render_passes
            .groups
            .iter_mut()
            .find(|g| g.id == id)
            .ok_or_else(|| format!("No pass group {id}"))
    }
    /// The group the pass table shows, when it still exists.
    pub fn current_pass_group(&self) -> Option<&PassGroup> {
        self.render_passes
            .current
            .and_then(|id| self.pass_group(id))
    }
    /// The group that holds pass `pass`.
    pub fn group_of_pass(&self, pass: u64) -> Option<&PassGroup> {
        self.render_passes
            .groups
            .iter()
            .find(|g| g.pass(pass).is_some())
    }
    /// Channels in more than one group, with the groups' names: whichever
    /// group's pass was activated last decides their value.
    pub fn shared_pass_channels(&self) -> Vec<(ChannelAddr, Vec<String>)> {
        let mut by: BTreeMap<&ChannelAddr, Vec<String>> = BTreeMap::new();
        for g in &self.render_passes.groups {
            for a in &g.channels {
                by.entry(a).or_default().push(g.name.clone());
            }
        }
        by.into_iter()
            .filter(|(_, g)| g.len() > 1)
            .map(|(a, g)| (a.clone(), g))
            .collect()
    }
}

// ------------------------------------------------------------ sync

/// Keeps pass data in step with the scene; run after every undo step
/// (`Editor::record`). Drops channels whose item or layer is gone, and
/// moves edits of an active pass's channels into that pass.
pub fn sync(scene: &mut Scene) {
    if scene.render_passes.groups.is_empty() {
        return;
    }
    let mut groups = std::mem::take(&mut scene.render_passes.groups);
    for g in &mut groups {
        g.items.retain(|id| scene.item(*id).is_some());
        if g.channels.iter().any(|a| !a.exists(scene)) {
            g.channels.retain(|a| a.exists(scene));
            for p in &mut g.passes {
                p.values.retain(|a, _| a.exists(scene));
            }
            g.base.retain(|a, _| a.exists(scene));
        }
        if g.active.is_some() && g.active_pass().is_none() {
            g.active = None;
        }
        let Some(active) = g.active else {
            g.base.clear();
            continue;
        };
        let PassGroup {
            channels,
            passes,
            base: saved,
            ..
        } = g;
        let Some(p) = passes.iter_mut().find(|p| p.id == active) else {
            continue;
        };
        for a in channels.iter() {
            let Some(live) = read(scene, a) else {
                continue;
            };
            let Some(base) = saved.get(a).cloned() else {
                // Added while the pass was active: what it holds now is base.
                saved.insert(a.clone(), live);
                continue;
            };
            let expected = p.values.get(a).cloned().unwrap_or(base);
            if live != expected {
                p.values.insert(a.clone(), live);
            }
        }
    }
    scene.render_passes.groups = groups;
    if scene.render_passes.current.is_some() && scene.current_pass_group().is_none() {
        scene.render_passes.current = None;
    }
}

// ------------------------------------------------------------ editing

/// Runs `work` as one undo step called `label`: every step it records
/// (channel writes) is folded into one, and an error puts everything back.
fn as_one_step(
    e: &mut Editor,
    label: &str,
    work: impl FnOnce(&mut Editor) -> Result<()>,
) -> Result<()> {
    let before = e.scene.clone();
    let mark = e.history_mark();
    let quiet = e.anim.quiet;
    // Pass switching is not an edit to key (Auto Key stays out of it).
    e.anim.quiet = true;
    let run = work(e);
    e.anim.quiet = quiet;
    let n = e.steps_since(mark);
    let len = e.history.undo.len();
    e.history.undo.truncate(len - n);
    if let Err(err) = run {
        e.scene = before;
        return Err(err);
    }
    if e.scene != before {
        e.record(label.into(), before);
    }
    Ok(())
}

/// Puts back the base of every channel group `gid` has, deactivating its
/// pass; the group stays marked inactive. Writes only what differs.
fn restore_base(e: &mut Editor, gid: u64) -> Result<()> {
    let g = e.scene.pass_group_mut(gid)?;
    if g.active.is_none() {
        return Ok(());
    }
    g.active = None;
    let base = std::mem::take(&mut g.base);
    for (a, v) in base {
        if read(&e.scene, &a).as_deref() != Some(v.as_str()) {
            // A channel that can no longer be written is skipped.
            let _ = write(e, &a, &v);
        }
    }
    Ok(())
}

/// Activates pass `pass` of group `gid` (`None` deactivates the group):
/// one undo step.
pub fn activate(e: &mut Editor, gid: u64, pass: Option<u64>) -> Result<()> {
    let g = e
        .scene
        .pass_group(gid)
        .ok_or_else(|| format!("No pass group {gid}"))?;
    if let Some(p) = pass
        && g.pass(p).is_none()
    {
        return Err(format!("{} has no pass {p}", g.name));
    }
    if g.active == pass {
        return Ok(());
    }
    let label = match pass.and_then(|p| g.pass(p)) {
        Some(p) => format!("Activate Pass {}", p.name),
        None => "Deactivate Passes".to_owned(),
    };
    as_one_step(e, &label, |e| activate_now(e, gid, pass))
}

fn activate_now(e: &mut Editor, gid: u64, pass: Option<u64>) -> Result<()> {
    restore_base(e, gid)?;
    let Some(pid) = pass else {
        return Ok(());
    };
    let g = e.scene.pass_group(gid).ok_or("pass group gone")?;
    let base: BTreeMap<ChannelAddr, String> = g
        .channels
        .iter()
        .filter_map(|a| read(&e.scene, a).map(|v| (a.clone(), v)))
        .collect();
    let values: Vec<(ChannelAddr, String)> = g
        .pass(pid)
        .ok_or("pass gone")?
        .values
        .iter()
        .filter(|(a, _)| g.channels.contains(a))
        .map(|(a, v)| (a.clone(), v.clone()))
        .collect();
    let mut failed = Vec::new();
    for (a, v) in values {
        if base.get(&a) != Some(&v)
            && let Err(err) = write(e, &a, &v)
        {
            failed.push(format!("{}: {err}", a.text()));
        }
    }
    if !failed.is_empty() {
        return Err(format!(
            "The pass couldn't be activated: {}",
            failed.join("; ")
        ));
    }
    let g = e.scene.pass_group_mut(gid)?;
    g.base = base;
    g.active = Some(pid);
    Ok(())
}

/// Sets what pass `pid` stores for `a` (`None` clears it, so the pass
/// inherits the base). An active pass's value reaches the scene too.
pub fn set_value(e: &mut Editor, pid: u64, a: &ChannelAddr, value: Option<&str>) -> Result<()> {
    let g = e
        .scene
        .group_of_pass(pid)
        .ok_or_else(|| format!("No pass {pid}"))?;
    let gid = g.id;
    if !g.channels.contains(a) {
        return Err(format!("{} isn't a channel of {}", a.text(), g.name));
    }
    let active = g.active == Some(pid);
    let name = g.pass(pid).map(|p| p.name.clone()).unwrap_or_default();
    let label = match value {
        Some(_) => format!("Set Pass Value ({name})"),
        None => format!("Clear Pass Value ({name})"),
    };
    let value = value.map(str::to_owned);
    as_one_step(e, &label, |e| {
        if active {
            let g = e.scene.pass_group(gid).ok_or("pass group gone")?;
            let target = match &value {
                Some(v) => v.clone(),
                None => g
                    .base
                    .get(a)
                    .cloned()
                    .or_else(|| read(&e.scene, a))
                    .unwrap_or_default(),
            };
            // Detach the pass while writing so sync doesn't see a half-done
            // state; then store what the scene now reads (canonical text).
            let saved = {
                let g = e.scene.pass_group_mut(gid)?;
                g.active.take()
            };
            let w = write(e, a, &target);
            let g = e.scene.pass_group_mut(gid)?;
            g.active = saved;
            w?;
            let now = read(&e.scene, a).unwrap_or(target);
            let g = e.scene.pass_group_mut(gid)?;
            let p = g.pass_mut(pid).ok_or("pass gone")?;
            match value {
                Some(_) => {
                    p.values.insert(a.clone(), now);
                }
                None => {
                    p.values.remove(a);
                }
            }
            return Ok(());
        }
        // An inactive pass: check the value by writing it to a copy.
        let stored = match &value {
            Some(v) => Some(canonical(e, a, v)?),
            None => None,
        };
        let g = e.scene.pass_group_mut(gid)?;
        let p = g.pass_mut(pid).ok_or("pass gone")?;
        match stored {
            Some(v) => {
                p.values.insert(a.clone(), v);
            }
            None => {
                p.values.remove(a);
            }
        }
        Ok(())
    })
}

/// The text channel `a` reads back after being set to `value`, found on
/// a scratch copy of the editor's scene, so a bad value is refused and a
/// good one is stored the way the table shows it.
fn canonical(e: &Editor, a: &ChannelAddr, value: &str) -> Result<String> {
    let mut scratch = Editor {
        scene: e.scene.clone(),
        ..Editor::default()
    };
    // No pass is active on the copy: sync must not move the write.
    for g in &mut scratch.scene.render_passes.groups {
        g.active = None;
    }
    write(&mut scratch, a, value)?;
    read(&scratch.scene, a).ok_or_else(|| format!("{} has no value", a.text()))
}

// ------------------------------------------------------------ commands

fn check_name(name: &str, what: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(format!("Give the {what} a name"));
    }
    if name.len() > MAX_NAME {
        return Err(format!("A {what} name is at most {MAX_NAME} bytes"));
    }
    Ok(name.to_owned())
}

/// The channels a command names (`channels:"3:pos.X,layer:7:opacity"`),
/// else the channel selection; each must have a value now.
fn channel_list(e: &Editor, a: &Map<String, Value>) -> Result<Vec<ChannelAddr>> {
    let list: Vec<ChannelAddr> = match a.get("channels") {
        Some(Value::String(s)) => split_list(s)
            .into_iter()
            .map(ChannelAddr::parse)
            .collect::<Result<_>>()?,
        Some(Value::Array(v)) => v
            .iter()
            .map(|x| {
                x.as_str()
                    .ok_or_else(|| "channels are item:name texts".to_string())
                    .and_then(ChannelAddr::parse)
            })
            .collect::<Result<_>>()?,
        Some(Value::Null) | None => e
            .anim
            .selected_channels
            .iter()
            .map(|k| ChannelAddr::item(k.item, &k.channel))
            .collect(),
        Some(_) => return Err("channels is a list of item:name texts".into()),
    };
    for c in &list {
        if !carriable(&e.scene, c) {
            return Err(format!("No channel {}", c.text()));
        }
    }
    Ok(list)
}

/// Adds `list` to group `gid`'s channels (skipping ones it has); with a
/// pass active, what a new channel holds now becomes its base.
fn join_channels(s: &mut Scene, gid: u64, list: &[ChannelAddr]) -> Result<()> {
    let live: Vec<(ChannelAddr, Option<String>)> =
        list.iter().map(|c| (c.clone(), read(s, c))).collect();
    let g = s.pass_group_mut(gid)?;
    for (c, v) in live {
        if !g.channels.contains(&c) {
            g.channels.push(c.clone());
            if g.active.is_some()
                && let Some(v) = v
            {
                g.base.insert(c, v);
            }
        }
    }
    if g.channels.len() > MAX_CHANNELS {
        return Err(format!(
            "A pass group holds at most {MAX_CHANNELS} channels"
        ));
    }
    Ok(())
}

/// Takes `list` out of group `gid`: their pass values go, and with a pass
/// active their base comes back into the scene. Run inside `as_one_step`.
fn drop_channels(e: &mut Editor, gid: u64, list: &[ChannelAddr]) -> Result<()> {
    let back: Vec<(ChannelAddr, String)> = {
        let g = e.scene.pass_group(gid).ok_or("pass group gone")?;
        list.iter()
            .filter_map(|c| g.base.get(c).map(|v| (c.clone(), v.clone())))
            .collect()
    };
    let saved = e.scene.pass_group_mut(gid)?.active.take();
    for (c, v) in back {
        if read(&e.scene, &c).as_deref() != Some(v.as_str()) {
            let _ = write(e, &c, &v);
        }
    }
    let g = e.scene.pass_group_mut(gid)?;
    g.active = saved;
    g.channels.retain(|c| !list.contains(c));
    for c in list {
        g.base.remove(c);
    }
    for p in &mut g.passes {
        p.values.retain(|c, _| !list.contains(c));
    }
    Ok(())
}

/// The items a command names (`items:"3,7"` ids or names, or a list),
/// else the selected items.
fn item_list(e: &Editor, a: &Map<String, Value>) -> Result<Vec<u64>> {
    let find = |t: &str| -> Result<u64> {
        if let Ok(id) = t.parse::<u64>()
            && e.scene.item(id).is_some()
        {
            return Ok(id);
        }
        e.scene
            .items
            .iter()
            .find(|i| i.name == t)
            .map(|i| i.id)
            .ok_or_else(|| format!("No item {t}"))
    };
    match a.get("items") {
        Some(Value::String(s)) => split_list(s).into_iter().map(find).collect(),
        Some(Value::Number(n)) => Ok(vec![find(&n.to_string())?]),
        Some(Value::Array(v)) => v
            .iter()
            .map(|x| match x {
                Value::String(t) => find(t.trim()),
                Value::Number(n) => find(&n.to_string()),
                _ => Err("items are item ids or names".into()),
            })
            .collect(),
        Some(Value::Null) | None => Ok(e.scene.selected_items()),
        Some(_) => Err("items is a list of item ids or names".into()),
    }
}

/// `channels:` on addItems: channel names each item adds too
/// (`channels:visible,pos.X`); none by default.
fn channel_names_arg(a: &Map<String, Value>) -> Result<Vec<String>> {
    Ok(match a.get("channels") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::String(s)) => split_list(s).into_iter().map(str::to_owned).collect(),
        Some(Value::Array(v)) => v
            .iter()
            .map(|x| {
                x.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| "channels are channel names".to_string())
            })
            .collect::<Result<_>>()?,
        Some(_) => return Err("channels is a list of channel names".into()),
    })
}

/// Splits `a,b,c` at commas that are not inside a value (none of ours
/// contain commas, but colour values do: only names are split here).
fn split_list(s: &str) -> Vec<&str> {
    s.split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect()
}

/// `group:` as an id or a name, else the current group.
pub fn group_arg(scene: &Scene, a: &Map<String, Value>) -> Result<u64> {
    match a.get("group") {
        Some(Value::Number(n)) => {
            let id = n.as_u64().ok_or("group is an id or a name")?;
            scene
                .pass_group(id)
                .map(|g| g.id)
                .ok_or_else(|| format!("No pass group {id}"))
        }
        Some(Value::String(s)) => {
            if let Ok(id) = s.trim().parse::<u64>()
                && let Some(g) = scene.pass_group(id)
            {
                return Ok(g.id);
            }
            scene
                .render_passes
                .groups
                .iter()
                .find(|g| g.name == s.trim())
                .map(|g| g.id)
                .ok_or_else(|| format!("No pass group called {s}"))
        }
        Some(Value::Null) | None => scene
            .current_pass_group()
            .map(|g| g.id)
            .ok_or_else(|| "No current pass group (pick one, or give group:)".into()),
        Some(_) => Err("group is an id or a name".into()),
    }
}

/// `pass:` as an id, or a name in `group:` (or the current group).
pub fn pass_arg(scene: &Scene, a: &Map<String, Value>) -> Result<(u64, u64)> {
    let by_name = |name: &str| -> Result<(u64, u64)> {
        let gid = group_arg(scene, a)?;
        let g = scene.pass_group(gid).expect("group_arg checks");
        let mut hits = g.passes.iter().filter(|p| p.name == name);
        let p = hits
            .next()
            .ok_or_else(|| format!("{} has no pass called {name}", g.name))?;
        if hits.next().is_some() {
            return Err(format!(
                "{} has several passes called {name}; give its id",
                g.name
            ));
        }
        Ok((gid, p.id))
    };
    let by_id = |id: u64| -> Result<(u64, u64)> {
        scene
            .group_of_pass(id)
            .map(|g| (g.id, id))
            .ok_or_else(|| format!("No pass {id}"))
    };
    match a.get("pass") {
        Some(Value::Number(n)) => by_id(n.as_u64().ok_or("pass is an id or a name")?),
        Some(Value::String(s)) => match s.trim().parse::<u64>() {
            Ok(id) if scene.group_of_pass(id).is_some() => by_id(id),
            _ => by_name(s.trim()),
        },
        _ => Err("Give pass (an id, or a name with group)".into()),
    }
}

fn new_id(s: &mut Scene) -> Result<u64> {
    if s.next_id >= u64::MAX - 1 {
        return Err("Scene item/identity budget exhausted".into());
    }
    let id = s.next_id;
    s.next_id += 1;
    Ok(id)
}

/// A free pass name in `g`, from `base`.
fn free_pass_name(g: &PassGroup, base: &str) -> String {
    crate::user_defaults::free_name(base, |n| g.passes.iter().any(|p| p.name == n))
}

/// A plain undo step on the scene alone (no channel writes).
fn step(e: &mut Editor, label: &str, edit: impl FnOnce(&mut Scene) -> Result<()>) -> Result<()> {
    let before = e.scene.clone();
    if let Err(err) = edit(&mut e.scene) {
        e.scene = before;
        return Err(err);
    }
    if e.scene == before {
        return Ok(());
    }
    e.record(label.into(), before);
    Ok(())
}

fn bool_arg(a: &Map<String, Value>, k: &str) -> Result<Option<bool>> {
    match a.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(Value::Number(n)) => Ok(Some(n.as_f64().unwrap_or(0.) != 0.)),
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "on" | "yes" => Ok(Some(true)),
            "0" | "false" | "off" | "no" => Ok(Some(false)),
            _ => Err(format!("{k} is true or false")),
        },
        Some(_) => Err(format!("{k} is true or false")),
    }
}

fn value_arg(a: &Map<String, Value>) -> Result<String> {
    Ok(match a.get("value") {
        None | Some(Value::Null) => return Err("value is required".into()),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Array(parts)) => parts
            .iter()
            .map(|p| match p {
                Value::Number(n) => Ok(n.to_string()),
                _ => Err("value lists are numbers (r, g, b)".to_string()),
            })
            .collect::<Result<Vec<_>>>()?
            .join(","),
        Some(_) => return Err("value is a number, true/false, text or a list".into()),
    })
}

/// Pass groups: create, delete, rename, make current and add channels. Returns whether `name` was one of them.
fn group_commands(e: &mut Editor, name: &str, a: &Map<String, Value>) -> Result<bool> {
    match name {
        "operandi.passGroup.create" => {
            let list = match a.get("channels") {
                None | Some(Value::Null) => channel_list(e, a).unwrap_or_default(),
                Some(_) => channel_list(e, a)?,
            };
            let base = check_name(
                a.get("name").and_then(Value::as_str).unwrap_or("Passes"),
                "pass group",
            )?;
            // Items join only when named (#188); the default stays channels only.
            let members = match a.get("items") {
                None | Some(Value::Null) => Vec::new(),
                Some(_) => item_list(e, a)?,
            };
            if e.scene.render_passes.groups.len() >= MAX_GROUPS {
                return Err(format!("A scene holds at most {MAX_GROUPS} pass groups"));
            }
            step(e, "Create Pass Group", |s| {
                let id = new_id(s)?;
                let name = crate::user_defaults::free_name(&base, |n| {
                    s.render_passes.groups.iter().any(|g| g.name == n)
                });
                let mut channels = Vec::new();
                for c in list {
                    if !channels.contains(&c) {
                        channels.push(c);
                    }
                }
                let mut items = Vec::new();
                for i in members {
                    if !items.contains(&i) {
                        items.push(i);
                    }
                }
                s.render_passes.groups.push(PassGroup {
                    id,
                    name,
                    channels,
                    items,
                    passes: Vec::new(),
                    active: None,
                    base: BTreeMap::new(),
                    output: false,
                });
                s.render_passes.current = Some(id);
                Ok(())
            })?;
        }
        "operandi.passGroup.delete" => {
            let gid = group_arg(&e.scene, a)?;
            as_one_step(e, "Delete Pass Group", |e| {
                restore_base(e, gid)?;
                let s = &mut e.scene;
                s.render_passes.groups.retain(|g| g.id != gid);
                if s.render_passes.current == Some(gid) {
                    s.render_passes.current = s.render_passes.groups.first().map(|g| g.id);
                }
                Ok(())
            })?;
        }
        "operandi.passGroup.rename" => {
            let gid = group_arg(&e.scene, a)?;
            let name = check_name(req(a, "name")?, "pass group")?;
            step(e, "Rename Pass Group", |s| {
                if s.render_passes
                    .groups
                    .iter()
                    .any(|g| g.id != gid && g.name == name)
                {
                    return Err(format!("A pass group is already called {name}"));
                }
                s.pass_group_mut(gid)?.name = name;
                Ok(())
            })?;
        }
        // View state: not an undo step.
        "operandi.passGroup.current" => {
            let id = match a.get("group") {
                Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("none") => None,
                _ => Some(group_arg(&e.scene, a)?),
            };
            e.scene.render_passes.current = id;
        }
        "operandi.passGroup.addChannels" => {
            let gid = group_arg(&e.scene, a)?;
            let list = channel_list(e, a)?;
            if list.is_empty() {
                return Err(
                    "Select channels to add (click a row's label), or give channels".into(),
                );
            }
            step(e, "Add Pass Channels", |s| join_channels(s, gid, &list))?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Pass groups: remove channels, add and remove items. Returns whether `name` was one of them.
fn group_member_commands(e: &mut Editor, name: &str, a: &Map<String, Value>) -> Result<bool> {
    match name {
        "operandi.passGroup.removeChannels" => {
            let gid = group_arg(&e.scene, a)?;
            let all = bool_arg(a, "all")?.unwrap_or(false);
            let list: Vec<ChannelAddr> = if all {
                e.scene
                    .pass_group(gid)
                    .map(|g| g.channels.clone())
                    .unwrap_or_default()
            } else {
                match a.get("channels") {
                    Some(Value::String(s)) => split_list(s)
                        .into_iter()
                        .map(ChannelAddr::parse)
                        .collect::<Result<_>>()?,
                    _ => channel_list(e, a)?,
                }
            };
            as_one_step(e, "Remove Pass Channels", |e| drop_channels(e, gid, &list))?;
        }
        "operandi.passGroup.addItems" => {
            let gid = group_arg(&e.scene, a)?;
            let list = item_list(e, a)?;
            if list.is_empty() {
                return Err("Select items to add, or give items".into());
            }
            let with_channels = channel_names_arg(a)?;
            as_one_step(e, "Add Pass Items", |e| {
                let g = e.scene.pass_group_mut(gid)?;
                for id in &list {
                    if !g.items.contains(id) {
                        g.items.push(*id);
                    }
                }
                if with_channels.is_empty() {
                    return Ok(());
                }
                let mut add = Vec::new();
                for id in &list {
                    for name in &with_channels {
                        let c = ChannelAddr::item(*id, name);
                        if carriable(&e.scene, &c) {
                            add.push(c);
                        }
                    }
                }
                join_channels(&mut e.scene, gid, &add)
            })?;
        }
        "operandi.passGroup.removeItems" => {
            let gid = group_arg(&e.scene, a)?;
            let list: Vec<u64> = if bool_arg(a, "all")?.unwrap_or(false) {
                e.scene
                    .pass_group(gid)
                    .map(|g| g.items.clone())
                    .unwrap_or_default()
            } else {
                item_list(e, a)?
            };
            if list.is_empty() {
                return Err("Select items to remove, or give items".into());
            }
            let with_channels = bool_arg(a, "channels")?.unwrap_or(false);
            as_one_step(e, "Remove Pass Items", |e| {
                if with_channels {
                    let theirs: Vec<ChannelAddr> = e
                        .scene
                        .pass_group(gid)
                        .ok_or("pass group gone")?
                        .channels
                        .iter()
                        .filter(|c| matches!(c.target, AddrTarget::Item(i) if list.contains(&i)))
                        .cloned()
                        .collect();
                    drop_channels(e, gid, &theirs)?;
                }
                e.scene
                    .pass_group_mut(gid)?
                    .items
                    .retain(|i| !list.contains(i));
                Ok(())
            })?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Passes: create, duplicate, delete, rename and reorder. Returns whether `name` was one of them.
fn pass_commands(e: &mut Editor, name: &str, a: &Map<String, Value>) -> Result<bool> {
    match name {
        "operandi.pass.create" => {
            let gid = group_arg(&e.scene, a)?;
            let base = check_name(
                a.get("name").and_then(Value::as_str).unwrap_or("Pass"),
                "pass",
            )?;
            let activate_it = bool_arg(a, "activate")?.unwrap_or(false);
            as_one_step(e, "Create Pass", |e| {
                let s = &mut e.scene;
                let id = new_id(s)?;
                let g = s.pass_group_mut(gid)?;
                if g.passes.len() >= MAX_PASSES {
                    return Err(format!("A pass group holds at most {MAX_PASSES} passes"));
                }
                let name = free_pass_name(g, &base);
                g.passes.push(RenderPass {
                    id,
                    name,
                    render: true,
                    values: BTreeMap::new(),
                });
                if activate_it {
                    activate_now(e, gid, Some(id))?;
                }
                Ok(())
            })?;
        }
        "operandi.pass.duplicate" => {
            let (gid, pid) = pass_arg(&e.scene, a)?;
            step(e, "Duplicate Pass", |s| {
                let id = new_id(s)?;
                let g = s.pass_group_mut(gid)?;
                if g.passes.len() >= MAX_PASSES {
                    return Err(format!("A pass group holds at most {MAX_PASSES} passes"));
                }
                let i = g
                    .passes
                    .iter()
                    .position(|p| p.id == pid)
                    .ok_or("pass gone")?;
                let mut copy = g.passes[i].clone();
                copy.id = id;
                copy.name = free_pass_name(g, &copy.name);
                g.passes.insert(i + 1, copy);
                Ok(())
            })?;
        }
        "operandi.pass.delete" => {
            let (gid, pid) = pass_arg(&e.scene, a)?;
            as_one_step(e, "Delete Pass", |e| {
                if e.scene.pass_group(gid).and_then(|g| g.active) == Some(pid) {
                    restore_base(e, gid)?;
                }
                let g = e.scene.pass_group_mut(gid)?;
                g.passes.retain(|p| p.id != pid);
                Ok(())
            })?;
        }
        "operandi.pass.rename" => {
            let (gid, pid) = pass_arg(&e.scene, a)?;
            let name = check_name(req(a, "name")?, "pass")?;
            step(e, "Rename Pass", |s| {
                let g = s.pass_group_mut(gid)?;
                if g.passes.iter().any(|p| p.id != pid && p.name == name) {
                    return Err(format!("{} already has a pass called {name}", g.name));
                }
                g.pass_mut(pid).ok_or("pass gone")?.name = name;
                Ok(())
            })?;
        }
        // Make every name in the group unique (combinations go by name).
        "operandi.pass.uniqueNames" => {
            let gid = group_arg(&e.scene, a)?;
            step(e, "Make Pass Names Unique", |s| {
                let g = s.pass_group_mut(gid)?;
                let mut taken = std::collections::BTreeSet::new();
                for i in 0..g.passes.len() {
                    let name = g.passes[i].name.clone();
                    if !taken.insert(name.clone()) {
                        let fresh = crate::user_defaults::free_name(&name, |n| {
                            taken.contains(n) || g.passes.iter().any(|p| p.name == n)
                        });
                        taken.insert(fresh.clone());
                        g.passes[i].name = fresh;
                    }
                }
                Ok(())
            })?;
        }
        "operandi.pass.move" => {
            let (gid, pid) = pass_arg(&e.scene, a)?;
            let to = a.get("to").and_then(Value::as_i64);
            let by = a.get("by").and_then(Value::as_i64);
            step(e, "Move Pass", |s| {
                let g = s.pass_group_mut(gid)?;
                let from = g
                    .passes
                    .iter()
                    .position(|p| p.id == pid)
                    .ok_or("pass gone")?;
                let last = g.passes.len() as i64 - 1;
                let to = match (to, by) {
                    (Some(t), _) => t,
                    (None, Some(b)) => from as i64 + b,
                    (None, None) => return Err("Give to: or by:".into()),
                }
                .clamp(0, last) as usize;
                let p = g.passes.remove(from);
                g.passes.insert(to, p);
                Ok(())
            })?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Passes: sort, activate, values and rendering. Returns whether `name` was one of them.
fn pass_state_commands(e: &mut Editor, name: &str, a: &Map<String, Value>) -> Result<bool> {
    match name {
        // Sort the passes by name (changes the scene's order).
        "operandi.pass.sort" => {
            let gid = group_arg(&e.scene, a)?;
            step(e, "Sort Passes", |s| {
                let g = s.pass_group_mut(gid)?;
                g.passes.sort_by_key(|p| natural(&p.name));
                Ok(())
            })?;
        }
        "operandi.pass.activate" => match a.get("pass") {
            None | Some(Value::Null) => {
                let gid = group_arg(&e.scene, a)?;
                activate(e, gid, None)?;
            }
            Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("none") => {
                let gid = group_arg(&e.scene, a)?;
                activate(e, gid, None)?;
            }
            _ => {
                let (gid, pid) = pass_arg(&e.scene, a)?;
                activate(e, gid, Some(pid))?;
            }
        },
        "operandi.pass.setRender" => {
            let (gid, pid) = pass_arg(&e.scene, a)?;
            let on = bool_arg(a, "value")?;
            step(e, "Set Pass Render", |s| {
                let p = s.pass_group_mut(gid)?.pass_mut(pid).ok_or("pass gone")?;
                p.render = on.unwrap_or(!p.render);
                Ok(())
            })?;
        }
        "operandi.pass.setValue" => {
            let (_, pid) = pass_arg(&e.scene, a)?;
            let c = ChannelAddr::parse(req(a, "channel")?)?;
            let value = value_arg(a)?;
            set_value(e, pid, &c, Some(&value))?;
        }
        "operandi.pass.clearValue" => {
            let (_, pid) = pass_arg(&e.scene, a)?;
            let c = ChannelAddr::parse(req(a, "channel")?)?;
            set_value(e, pid, &c, None)?;
        }
        "operandi.pass.render" => {
            if bool_arg(a, "cancel")?.unwrap_or(false) {
                e.anim.pass_requests.push(PassRequest::Cancel);
                return Ok(true);
            }
            let runs = if bool_arg(a, "combinations")?.unwrap_or(false) {
                combination_runs(&e.scene)?
            } else {
                pass_runs(&e.scene, a)?
            };
            if runs.is_empty() {
                return Err(
                    "Nothing to render: turn Render on for a pass (or a combination)".into(),
                );
            }
            let format = a
                .get("format")
                .and_then(Value::as_str)
                .unwrap_or("png")
                .to_ascii_lowercase();
            if !["png", "exr"].contains(&format.as_str()) {
                return Err(format!("format is png or exr, not {format}"));
            }
            let whole = |k: &str| -> Result<Option<u32>> {
                match a.get(k) {
                    None | Some(Value::Null) => Ok(None),
                    Some(v) => v
                        .as_f64()
                        .or_else(|| v.as_str().and_then(|t| t.trim().parse().ok()))
                        .map(|f| Some(f.round().clamp(1., 1e6) as u32))
                        .ok_or_else(|| format!("{k} is a whole number")),
                }
            };
            let size = match (whole("width")?, whole("height")?) {
                (Some(w), Some(h)) => Some([w, h]),
                (None, None) => None,
                _ => return Err("Give both width and height, or neither".into()),
            };
            let camera = match a.get("camera") {
                None | Some(Value::Null) => None,
                Some(v) => Some(
                    v.as_u64()
                        .or_else(|| v.as_str().and_then(|t| t.trim().parse().ok()))
                        .ok_or("camera is an item id")?,
                ),
            };
            let frames = batch_frames(&e.scene, a)?;
            e.anim.pass_requests.push(PassRequest::Render(PassBatch {
                frames,
                runs,
                folder: a.get("folder").and_then(Value::as_str).map(str::to_owned),
                name: a
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Render")
                    .to_owned(),
                format,
                samples: whole("samples")?,
                size,
                camera,
            }));
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Passes from the scene (record, from items, snapshot) and CSV. Returns whether `name` was one of them.
fn pass_capture_commands(e: &mut Editor, name: &str, a: &Map<String, Value>) -> Result<bool> {
    match name {
        "operandi.pass.record" => {
            let on = bool_arg(a, "enable")?;
            let on = on.unwrap_or(e.anim.pass_recording.is_none());
            if on {
                let gid = group_arg(&e.scene, a)?;
                e.anim.pass_recording = Some(gid);
                e.anim.pass_recorded = 0;
                e.anim.note = Some(format!(
                    "Rec: every channel you change now joins {}",
                    e.scene.pass_group(gid).map_or("", |g| g.name.as_str())
                ));
            } else {
                let n = e.anim.pass_recorded;
                e.anim.pass_recording = None;
                e.anim.note = Some(format!("Rec stopped: {n} channels added"));
            }
        }
        "operandi.pass.fromItems" => {
            let items: Vec<u64> = match a.get("items") {
                Some(Value::String(t)) => split_list(t)
                    .into_iter()
                    .map(|x| {
                        x.parse()
                            .map_err(|_| format!("items are item ids, not {x}"))
                    })
                    .collect::<Result<_>>()?,
                _ => {
                    let picked = e.scene.selected_items();
                    let named = a.get("group").and_then(Value::as_str);
                    let own = match named {
                        Some(n) => e
                            .scene
                            .render_passes
                            .groups
                            .iter()
                            .find(|g| g.name == n || g.id.to_string() == n),
                        None => e.scene.current_pass_group(),
                    };
                    // Nothing selected: the group's own items (RP-Q11).
                    match own {
                        Some(g) if picked.is_empty() => g.items.clone(),
                        _ => picked,
                    }
                }
            };
            let shown =
                visibility_token(a.get("shown").and_then(Value::as_str).unwrap_or("default"))?;
            let hidden =
                visibility_token(a.get("hidden").and_then(Value::as_str).unwrap_or("allOff"))?;
            let group = a.get("group").and_then(Value::as_str).map(str::to_owned);
            passes_from_items(e, &items, group, shown, hidden)?;
        }
        "operandi.pass.snapshot" => {
            let group = a
                .get("group")
                .and_then(Value::as_str)
                .unwrap_or("Snapshots")
                .to_owned();
            let name = check_name(
                a.get("name").and_then(Value::as_str).unwrap_or("Snapshot"),
                "pass",
            )?;
            let mut list = match a.get("channels") {
                Some(Value::String(_)) | Some(Value::Array(_)) => channel_list(e, a)?,
                _ => {
                    let mut v: Vec<ChannelAddr> = e
                        .anim
                        .selected_channels
                        .iter()
                        .map(|k| ChannelAddr::item(k.item, &k.channel))
                        .collect();
                    // The selected items' transforms.
                    for id in &e.scene.selected_items() {
                        for c in crate::animation::TRANSFORM_CHANNELS {
                            let a = ChannelAddr::item(*id, c);
                            if carriable(&e.scene, &a) && !v.contains(&a) {
                                v.push(a);
                            }
                        }
                    }
                    v
                }
            };
            list.dedup();
            if list.is_empty() {
                return Err("Snapshot: select items or channels first".into());
            }
            snapshot(e, &group, &name, &list)?;
        }
        "operandi.passGroup.exportCsv" => {
            let gid = group_arg(&e.scene, a)?;
            let path = req(a, "path")?;
            let semicolon = bool_arg(a, "semicolon")?.unwrap_or(false);
            let text = csv_export(&e.scene, gid, semicolon);
            std::fs::write(path, text).map_err(|err| format!("{path}: {err}"))?;
            e.anim.note = Some(format!("Exported to {path}"));
        }
        "operandi.passGroup.importCsv" => {
            let gid = group_arg(&e.scene, a)?;
            let path = req(a, "path")?;
            let text = std::fs::read_to_string(path).map_err(|err| format!("{path}: {err}"))?;
            let create = bool_arg(a, "create")?.unwrap_or(false);
            let dry = bool_arg(a, "dryRun")?.unwrap_or(false);
            let report = csv_import(e, gid, &text, create, dry)?;
            e.anim.note = Some(report);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Pass combinations. Returns whether `name` was one of them.
fn combo_commands(e: &mut Editor, name: &str, a: &Map<String, Value>) -> Result<bool> {
    match name {
        "operandi.passCombo.categories" => {
            let ids: Vec<u64> = match a.get("groups") {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::String(t)) if t.trim().eq_ignore_ascii_case("all") => Vec::new(),
                Some(Value::String(t)) => split_list(t)
                    .into_iter()
                    .map(|g| {
                        let mut m = Map::new();
                        m.insert("group".into(), Value::String(g.into()));
                        group_arg(&e.scene, &m)
                    })
                    .collect::<Result<_>>()?,
                Some(_) => return Err("groups is a list of group ids or names".into()),
            };
            step(e, "Set Combination Categories", |s| {
                s.render_passes.categories = ids;
                Ok(())
            })?;
        }
        "operandi.passCombo.add" => {
            let t = req(a, "passes")?;
            let mut passes = Vec::new();
            for p in split_list(t) {
                let mut m = Map::new();
                m.insert("pass".into(), Value::String(p.into()));
                // A name is looked up in every category group.
                let found = pass_arg(&e.scene, &m).ok().map(|(_, id)| id).or_else(|| {
                    categories(&e.scene).into_iter().find_map(|g| {
                        e.scene
                            .pass_group(g)?
                            .passes
                            .iter()
                            .find(|x| x.name == p)
                            .map(|x| x.id)
                    })
                });
                passes.push(found.ok_or_else(|| format!("No pass {p}"))?);
            }
            let c = Combination {
                passes,
                render: true,
            };
            check_combination(&e.scene, &c)?;
            step(e, "Add Combination", |s| {
                if !s
                    .render_passes
                    .combinations
                    .iter()
                    .any(|x| x.passes == c.passes)
                {
                    s.render_passes.combinations.push(c);
                }
                Ok(())
            })?;
        }
        "operandi.passCombo.addCross" => {
            let all = cross_product(&e.scene);
            if all.is_empty() {
                return Err("No combinations: the categories need passes".into());
            }
            if all.len() > 100_000 {
                return Err(format!("{} combinations is too many", all.len()));
            }
            step(e, "Add Cross Product", |s| {
                for passes in all {
                    if !s
                        .render_passes
                        .combinations
                        .iter()
                        .any(|x| x.passes == passes)
                    {
                        s.render_passes.combinations.push(Combination {
                            passes,
                            render: true,
                        });
                    }
                }
                Ok(())
            })?;
        }
        "operandi.passCombo.remove" => {
            let all = bool_arg(a, "all")?.unwrap_or(false);
            let index = a.get("index").and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_str().and_then(|t| t.trim().parse().ok()))
            });
            step(e, "Remove Combination", |s| {
                let list = &mut s.render_passes.combinations;
                match (all, index) {
                    (true, _) => list.clear(),
                    (false, Some(i)) if (i as usize) < list.len() => {
                        list.remove(i as usize);
                    }
                    (false, Some(i)) => return Err(format!("No combination {i}")),
                    (false, None) => return Err("Give index or all".into()),
                }
                Ok(())
            })?;
        }
        "operandi.passCombo.setRender" => {
            let all = bool_arg(a, "all")?.unwrap_or(false);
            let index = a.get("index").and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_str().and_then(|t| t.trim().parse().ok()))
            });
            let on = bool_arg(a, "value")?;
            step(e, "Set Combination Render", |s| {
                let list = &mut s.render_passes.combinations;
                if all {
                    let on = on.unwrap_or(!list.iter().all(|c| c.render));
                    for c in list.iter_mut() {
                        c.render = on;
                    }
                    return Ok(());
                }
                let i = index.ok_or("Give index or all")? as usize;
                let c = list
                    .get_mut(i)
                    .ok_or_else(|| format!("No combination {i}"))?;
                c.render = on.unwrap_or(!c.render);
                Ok(())
            })?;
        }
        "operandi.passCombo.toGroup" => {
            let name = check_name(
                a.get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Combinations"),
                "pass group",
            )?;
            let only_ticked = !bool_arg(a, "all")?.unwrap_or(false);
            combinations_to_group(e, &name, only_ticked)?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// The `operandi.passGroup.*` and `operandi.pass.*` commands.
pub fn run(e: &mut Editor, name: &str, a: &Map<String, Value>) -> Result<Option<Command>> {
    let handled = group_commands(e, name, a)?
        || group_member_commands(e, name, a)?
        || pass_commands(e, name, a)?
        || pass_state_commands(e, name, a)?
        || pass_capture_commands(e, name, a)?
        || combo_commands(e, name, a)?;
    if !handled {
        return Err(format!("Unknown command {name}"));
    }
    Ok(None)
}

// ------------------------------------------------------------ batches

/// One run per pass: `passes:` (ids or names in the group), else every
/// pass of the group whose Render is on (`all:true`: every pass).
fn pass_runs(scene: &Scene, a: &Map<String, Value>) -> Result<Vec<PassRun>> {
    let gid = group_arg(scene, a)?;
    let g = scene.pass_group(gid).expect("group_arg checks");
    let ids: Vec<u64> = match a.get("passes") {
        Some(Value::String(t)) => split_list(t)
            .into_iter()
            .map(|p| {
                let mut m = Map::new();
                m.insert("group".into(), Value::from(gid));
                m.insert("pass".into(), Value::String(p.into()));
                pass_arg(scene, &m).map(|(_, id)| id)
            })
            .collect::<Result<_>>()?,
        Some(Value::Null) | None => {
            if bool_arg(a, "all")?.unwrap_or(false) {
                g.passes.iter().map(|p| p.id).collect()
            } else {
                g.render_list()
            }
        }
        Some(_) => return Err("passes is a list of pass ids or names".into()),
    };
    let names = g.duplicate_names();
    ids.into_iter()
        .map(|id| {
            let p = g.pass(id).ok_or_else(|| format!("No pass {id} in {}", g.name))?;
            if names.contains(&p.name) {
                return Err(format!(
                    "{} has several passes called {}: their pictures would overwrite each other (Make Pass Names Unique)",
                    g.name, p.name
                ));
            }
            Ok(PassRun {
                label: p.name.clone(),
                activate: vec![(gid, id)],
                shot: None,
                frames: None,
            })
        })
        .collect()
}

/// The category groups combinations pick from, in order.
pub fn categories(scene: &Scene) -> Vec<u64> {
    let rp = &scene.render_passes;
    if rp.categories.is_empty() {
        rp.groups
            .iter()
            .filter(|g| !g.output && !g.passes.is_empty())
            .map(|g| g.id)
            .collect()
    } else {
        rp.categories
            .iter()
            .copied()
            .filter(|id| scene.pass_group(*id).is_some())
            .collect()
    }
}

/// Every combination of one pass per category group.
pub fn cross_product(scene: &Scene) -> Vec<Vec<u64>> {
    let lists: Vec<Vec<u64>> = categories(scene)
        .into_iter()
        .filter_map(|g| scene.pass_group(g))
        .map(|g| g.passes.iter().map(|p| p.id).collect())
        .collect();
    if lists.is_empty() || lists.iter().any(Vec::is_empty) {
        return Vec::new();
    }
    let mut out: Vec<Vec<u64>> = vec![Vec::new()];
    for list in lists {
        let total = out.len().saturating_mul(list.len());
        if total > 1_000_000 {
            return vec![Vec::new(); total.min(1_000_001)];
        }
        out = out
            .into_iter()
            .flat_map(|prefix| {
                list.iter().map(move |p| {
                    let mut v = prefix.clone();
                    v.push(*p);
                    v
                })
            })
            .collect();
    }
    out
}

/// A combination's groups and passes, checked: every pass exists and no
/// two come from one group.
pub fn check_combination(scene: &Scene, c: &Combination) -> Result<Vec<(u64, u64)>> {
    if c.passes.is_empty() {
        return Err("A combination needs at least one pass".into());
    }
    let mut out: Vec<(u64, u64)> = Vec::new();
    for &p in &c.passes {
        let g = scene
            .group_of_pass(p)
            .ok_or_else(|| format!("Pass {p} no longer exists"))?;
        if out.iter().any(|(gid, _)| *gid == g.id) {
            return Err(format!("Two passes of {} in one combination", g.name));
        }
        out.push((g.id, p));
    }
    Ok(out)
}

/// "Body + Look + Light".
pub fn combination_name(scene: &Scene, c: &Combination) -> String {
    c.passes
        .iter()
        .map(|p| {
            scene
                .group_of_pass(*p)
                .and_then(|g| g.pass(*p))
                .map_or_else(|| format!("#{p}"), |x| x.name.clone())
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

/// One run per ticked combination; ones whose passes are gone are skipped
/// (an error names them when nothing is left).
fn combination_runs(scene: &Scene) -> Result<Vec<PassRun>> {
    let mut runs = Vec::new();
    let mut skipped = Vec::new();
    for c in scene.render_passes.combinations.iter().filter(|c| c.render) {
        match check_combination(scene, c) {
            Ok(activate) => runs.push(PassRun {
                label: combination_name(scene, c),
                activate,
                shot: None,
                frames: None,
            }),
            Err(e) => skipped.push(e),
        }
    }
    if runs.is_empty() && !skipped.is_empty() {
        return Err(skipped.join("; "));
    }
    Ok(runs)
}

/// Combinations > To Pass Group: one pass per combination in group
/// `name` (made when missing, marked as an output). A pass holds, for
/// every channel of the source groups, what the chosen pass of the last
/// category that stores it holds (activation order), else the base.
/// Passes of the same name are replaced.
fn combinations_to_group(e: &mut Editor, name: &str, only_ticked: bool) -> Result<()> {
    let scene = &e.scene;
    let list: Vec<&Combination> = scene
        .render_passes
        .combinations
        .iter()
        .filter(|c| c.render || !only_ticked)
        .collect();
    if list.is_empty() {
        return Err("No combinations to write".into());
    }
    let mut made: Vec<(String, Vec<ChannelAddr>, BTreeMap<ChannelAddr, String>)> = Vec::new();
    for c in list {
        let picks = check_combination(scene, c)?;
        let mut channels: Vec<ChannelAddr> = Vec::new();
        let mut values: BTreeMap<ChannelAddr, String> = BTreeMap::new();
        for (gid, pid) in &picks {
            let g = scene.pass_group(*gid).expect("checked");
            if g.duplicate_names()
                .iter()
                .any(|n| Some(n) == g.pass(*pid).map(|p| &p.name))
            {
                return Err(format!(
                    "{} has several passes called {}; make the names unique first",
                    g.name,
                    g.pass(*pid).map(|p| p.name.as_str()).unwrap_or("")
                ));
            }
            for ch in &g.channels {
                if !channels.contains(ch) {
                    channels.push(ch.clone());
                }
                let held = g.pass(*pid).and_then(|p| p.values.get(ch));
                match held {
                    Some(v) => {
                        values.insert(ch.clone(), v.clone());
                    }
                    None => {
                        if !values.contains_key(ch)
                            && let Some(b) = g.base_value(scene, ch)
                        {
                            values.insert(ch.clone(), b);
                        }
                    }
                }
            }
        }
        made.push((combination_name(scene, c), channels, values));
    }
    let existing = scene
        .render_passes
        .groups
        .iter()
        .find(|g| g.name == name)
        .map(|g| g.id);
    if existing.is_some_and(|id| categories(scene).contains(&id)) {
        return Err(format!(
            "{name} is one of the combination categories; write to another group"
        ));
    }
    as_one_step(e, "Combinations to Pass Group", |e| {
        let gid = match existing {
            Some(id) => {
                restore_base(e, id)?;
                id
            }
            None => {
                let id = new_id(&mut e.scene)?;
                e.scene.render_passes.groups.push(PassGroup {
                    id,
                    name: name.to_owned(),
                    channels: Vec::new(),
                    items: Vec::new(),
                    passes: Vec::new(),
                    active: None,
                    base: BTreeMap::new(),
                    output: true,
                });
                id
            }
        };
        for (pname, channels, values) in made {
            let id = new_id(&mut e.scene)?;
            let g = e.scene.pass_group_mut(gid)?;
            for c in channels {
                if !g.channels.contains(&c) {
                    g.channels.push(c);
                }
            }
            match g.passes.iter_mut().find(|p| p.name == pname) {
                Some(p) => p.values = values,
                None => g.passes.push(RenderPass {
                    id,
                    name: pname,
                    render: true,
                    values,
                }),
            }
        }
        e.scene.render_passes.current = Some(gid);
        Ok(())
    })
}

fn req<'a>(a: &'a Map<String, Value>, k: &str) -> Result<&'a str> {
    a.get(k)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{k} is required"))
}

/// Sort key: digits compare as numbers ("Pass 2" before "Pass 10").
pub fn natural(s: &str) -> Vec<(u8, u64, String)> {
    let mut out = Vec::new();
    let mut digits = String::new();
    let mut text = String::new();
    let flush_text = |text: &mut String, out: &mut Vec<(u8, u64, String)>| {
        if !text.is_empty() {
            out.push((1, 0, std::mem::take(text).to_lowercase()));
        }
    };
    for ch in s.chars() {
        if ch.is_ascii_digit() {
            flush_text(&mut text, &mut out);
            digits.push(ch);
        } else {
            if !digits.is_empty() {
                out.push((0, digits.parse().unwrap_or(u64::MAX), String::new()));
                digits.clear();
            }
            text.push(ch);
        }
    }
    if !digits.is_empty() {
        out.push((0, digits.parse().unwrap_or(u64::MAX), String::new()));
    }
    flush_text(&mut text, &mut out);
    out
}

// ------------------------------------------------------------ Rec

/// Channels Rec leaves out: selection, locks, labels and other
/// bookkeeping that never reaches a render.
fn recordable(name: &str) -> bool {
    !(name.starts_with("pickWalk")
        || name.starts_with("drop")
        || name.starts_with("label")
        || matches!(
            name,
            "select" | "lock" | "showLabel" | "tooltip" | "userTag" | "redirect" | "target"
        ))
}

/// Every channel name `target` has (item channels with the transforms,
/// a layer's fields).
pub fn channel_names(scene: &Scene, target: Target) -> Vec<String> {
    let mut out: Vec<String> = crate::channels::names(scene, target)
        .into_iter()
        .map(str::to_owned)
        .collect();
    match target {
        Target::Item(_) => out.extend(
            crate::animation::TRANSFORM_CHANNELS
                .iter()
                .map(|s| (*s).to_owned()),
        ),
        Target::Layer(_) => {
            for f in crate::channels::layer_fields(scene, target) {
                if !out.contains(&f) {
                    out.push(f);
                }
            }
        }
        Target::Scene => {}
    }
    out
}

/// Rec: the channels that differ between `before` and `scene` join group
/// `gid` (items and shader layers; never scene time). With a pass active,
/// a channel that just joined keeps its old value as base and the new
/// one goes into the active pass, as if it had been a member all along.
/// Returns how many joined.
pub fn record_changes(before: &Scene, scene: &mut Scene, gid: u64) -> usize {
    let Some(g) = scene.pass_group(gid) else {
        return 0;
    };
    let mut changed: Vec<(ChannelAddr, Option<String>)> = Vec::new();
    for item in &scene.items {
        let Some(old) = before.item(item.id) else {
            continue;
        };
        if old == item {
            continue;
        }
        for name in channel_names(scene, Target::Item(item.id)) {
            if !recordable(&name) {
                continue;
            }
            let a = ChannelAddr::item(item.id, &name);
            if g.channels.contains(&a) {
                continue;
            }
            let (was, now) = (read(before, &a), read(scene, &a));
            if was != now && now.is_some() {
                changed.push((a, was));
            }
        }
    }
    let (old_tree, new_tree) = (before.render_shader_tree(), scene.render_shader_tree());
    for node in &new_tree.nodes {
        if old_tree.get(node.id).is_none_or(|o| o == node) {
            continue;
        }
        for name in channel_names(scene, Target::Layer(node.id)) {
            let a = ChannelAddr::layer(node.id, &name);
            if g.channels.contains(&a) {
                continue;
            }
            let (was, now) = (read(before, &a), read(scene, &a));
            if was != now && now.is_some() {
                changed.push((a, was));
            }
        }
    }
    drop(old_tree);
    drop(new_tree);
    if changed.is_empty() {
        return 0;
    }
    let n = changed.len();
    let live: Vec<Option<String>> = changed.iter().map(|(a, _)| read(scene, a)).collect();
    let Ok(g) = scene.pass_group_mut(gid) else {
        return 0;
    };
    for ((a, was), now) in changed.into_iter().zip(live) {
        g.channels.push(a.clone());
        if let Some(pid) = g.active {
            if let Some(was) = was {
                g.base.insert(a.clone(), was);
            }
            if let (Some(p), Some(now)) = (g.passes.iter_mut().find(|p| p.id == pid), now) {
                p.values.insert(a, now);
            }
        }
    }
    n
}

// ------------------------------------------------------------ helpers

/// `default`, `on`, `off`, `allOff` (or Operandi's own Default, Yes, No,
/// No (Hide Children)) as the `visible` channel's choice.
fn visibility_token(t: &str) -> Result<&'static str> {
    Ok(match t.trim().to_ascii_lowercase().as_str() {
        "default" => "Default",
        "on" | "yes" => "Yes",
        "off" | "no" => "No",
        "alloff" | "no (hide children)" => "No (Hide Children)",
        other => {
            return Err(format!(
                "Visibility is default, on, off or allOff, not {other}"
            ));
        }
    })
}

/// Passes from selected items: one pass per item, named after it, in
/// which that item shows (`shown`) and the other given items are hidden
/// (`hidden`). Every pass of the group, old ones too, hides every given
/// item but its own, so a group grows instead of breaking; a pass that
/// already has an item's name is reused. One undo step.
fn passes_from_items(
    e: &mut Editor,
    items: &[u64],
    group: Option<String>,
    shown: &str,
    hidden: &str,
) -> Result<()> {
    if items.is_empty() {
        return Err("Select the items to make passes from".into());
    }
    let named: Vec<(u64, String)> = items
        .iter()
        .map(|id| {
            e.scene
                .item(*id)
                .map(|i| (*id, i.name.clone()))
                .ok_or_else(|| format!("No item {id}"))
        })
        .collect::<Result<_>>()?;
    for (id, _) in &named {
        if !carriable(&e.scene, &ChannelAddr::item(*id, "visible")) {
            return Err(format!("ItemData {id} has no visibility"));
        }
    }
    let existing = match &group {
        Some(name) => e
            .scene
            .render_passes
            .groups
            .iter()
            .find(|g| g.name == *name || g.id.to_string() == *name)
            .map(|g| g.id),
        None => e.scene.current_pass_group().map(|g| g.id),
    };
    let name = group.unwrap_or_else(|| "Items".into());
    as_one_step(e, "Passes From Items", |e| {
        let gid = match existing {
            Some(id) => {
                restore_base(e, id)?;
                id
            }
            None => {
                let id = new_id(&mut e.scene)?;
                e.scene.render_passes.groups.push(PassGroup {
                    id,
                    name: check_name(&name, "pass group")?,
                    channels: Vec::new(),
                    items: Vec::new(),
                    passes: Vec::new(),
                    active: None,
                    base: BTreeMap::new(),
                    output: false,
                });
                id
            }
        };
        for (id, item_name) in &named {
            let found = e
                .scene
                .pass_group(gid)
                .and_then(|g| g.passes.iter().find(|p| p.name == *item_name))
                .map(|p| p.id);
            if found.is_none() {
                let pid = new_id(&mut e.scene)?;
                e.scene.pass_group_mut(gid)?.passes.push(RenderPass {
                    id: pid,
                    name: item_name.clone(),
                    render: true,
                    values: BTreeMap::new(),
                });
            }
            let a = ChannelAddr::item(*id, "visible");
            let g = e.scene.pass_group_mut(gid)?;
            if !g.channels.contains(&a) {
                g.channels.push(a);
            }
            if !g.items.contains(id) {
                g.items.push(*id);
            }
        }
        let g = e.scene.pass_group_mut(gid)?;
        for p in &mut g.passes {
            for (id, item_name) in &named {
                let v = if p.name == *item_name { shown } else { hidden };
                p.values
                    .insert(ChannelAddr::item(*id, "visible"), v.to_owned());
            }
        }
        e.scene.render_passes.current = Some(gid);
        Ok(())
    })
}

/// Snapshot: a new pass in group `group` (made when missing) holding the
/// current values of `list`, which join the group. One undo step.
fn snapshot(e: &mut Editor, group: &str, name: &str, list: &[ChannelAddr]) -> Result<()> {
    let values: BTreeMap<ChannelAddr, String> = list
        .iter()
        .filter_map(|a| read(&e.scene, a).map(|v| (a.clone(), v)))
        .collect();
    let existing = e
        .scene
        .render_passes
        .groups
        .iter()
        .find(|g| g.name == group)
        .map(|g| g.id);
    as_one_step(e, "Snapshot Pass", |e| {
        let gid = match existing {
            Some(id) => {
                // The scene as it is now is what the snapshot holds; an
                // active pass of this group would otherwise hand its own
                // values in as base.
                let g = e.scene.pass_group_mut(id)?;
                g.active = None;
                g.base.clear();
                id
            }
            None => {
                let id = new_id(&mut e.scene)?;
                e.scene.render_passes.groups.push(PassGroup {
                    id,
                    name: check_name(group, "pass group")?,
                    channels: Vec::new(),
                    items: Vec::new(),
                    passes: Vec::new(),
                    active: None,
                    base: BTreeMap::new(),
                    output: false,
                });
                id
            }
        };
        let pid = new_id(&mut e.scene)?;
        let g = e.scene.pass_group_mut(gid)?;
        for a in list {
            if !g.channels.contains(a) {
                g.channels.push(a.clone());
            }
        }
        let name = free_pass_name(g, name);
        g.passes.push(RenderPass {
            id: pid,
            name,
            render: true,
            values,
        });
        e.scene.render_passes.current = Some(gid);
        Ok(())
    })
}

// ------------------------------------------------------------ CSV

fn csv_field(s: &str, sep: char) -> String {
    if s.contains([sep, '"', '\n', '\r']) || s.starts_with(' ') || s.ends_with(' ') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

/// Splits CSV text into rows of fields (quotes as RFC 4180).
pub fn csv_rows(text: &str) -> Vec<Vec<String>> {
    csv_rows_by(text, ',')
}

/// The field separator of `text`: `;` when its header line has
/// semicolons and no commas (what a spreadsheet set to German saves),
/// else `,`. `#` lines are skipped.
pub fn csv_separator(text: &str) -> char {
    let header = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .unwrap_or("");
    if header.contains(';') && !header.contains(',') {
        ';'
    } else {
        ','
    }
}

/// A number written with a decimal comma (`0,5`, `1 0,5 0,2`) with
/// decimal points instead; anything else as it is.
fn decimal_points(cell: &str) -> String {
    let token = |t: &str| {
        let swapped = t.replacen(',', ".", 1);
        if t.contains(',') && !t.contains('.') && swapped.parse::<f64>().is_ok() {
            swapped
        } else {
            t.to_owned()
        }
    };
    cell.split(' ').map(token).collect::<Vec<_>>().join(" ")
}

/// [`decimal_points`] the other way: plain numbers get a decimal comma.
fn decimal_commas(cell: &str) -> String {
    let token = |t: &str| {
        if t.contains('.') && t.parse::<f64>().is_ok() {
            t.replacen('.', ",", 1)
        } else {
            t.to_owned()
        }
    };
    cell.split(' ').map(token).collect::<Vec<_>>().join(" ")
}

/// [`csv_rows`] with `sep` between fields.
pub fn csv_rows_by(text: &str, sep: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            (true, '"') => quoted = false,
            (true, c) => field.push(c),
            (false, '"') if field.is_empty() => quoted = true,
            (false, c) if c == sep => row.push(std::mem::take(&mut field)),
            (false, '\r') => {}
            (false, '\n') => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            (false, c) => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// The group as CSV: a `#` line naming it, a header (`channel`,
/// `label`, then the passes), one row per channel. A cell holds what the
/// pass stores; empty means it inherits. With `semicolon` the fields are
/// separated by `;` and numbers have a decimal comma, which is what a
/// spreadsheet set to German (and other comma-decimal languages) opens
/// as columns.
pub fn csv_export(scene: &Scene, gid: u64, semicolon: bool) -> String {
    let Some(g) = scene.pass_group(gid) else {
        return String::new();
    };
    let sep = if semicolon { ';' } else { ',' };
    let field = |s: &str| csv_field(s, sep);
    let value = |s: &str| {
        if semicolon {
            field(&decimal_commas(s))
        } else {
            field(s)
        }
    };
    // A byte order mark, so the spreadsheet reads names as UTF-8.
    let bom = if semicolon { "\u{feff}" } else { "" };
    let mut out = format!("{bom}# Operandi render passes{sep}{}\n", field(&g.name));
    let mut header = vec!["channel".to_owned(), "label".to_owned()];
    header.extend(g.passes.iter().map(|p| field(&p.name)));
    out.push_str(&header.join(&sep.to_string()));
    out.push('\n');
    for a in &g.channels {
        let mut row = vec![field(&a.text()), field(&a.label(scene))];
        for p in &g.passes {
            row.push(p.values.get(a).map(|v| value(v)).unwrap_or_default());
        }
        out.push_str(&row.join(&sep.to_string()));
        out.push('\n');
    }
    out
}

/// A CSV row's channel: its `channel` cell (`3:pos.X`). When that names
/// no item of this scene (a CSV from another copy of the scene, or typed
/// by hand), the item is found by name instead, from the `label` cell
/// (`Cube › pos.X`) or a `Cube:pos.X` channel cell; `Scene › fps` is the
/// scene's. A name two items share finds neither.
fn csv_channel(scene: &Scene, row: &[String], has_label: bool) -> Result<ChannelAddr> {
    let cell = row.first().map_or("", String::as_str);
    let parsed = ChannelAddr::parse(cell);
    if parsed.as_ref().is_ok_and(|a| a.exists(scene)) {
        return parsed;
    }
    let mut tries: Vec<(&str, &str)> = Vec::new();
    if has_label && let Some(pair) = row.get(1).and_then(|l| l.split_once('›')) {
        tries.push(pair);
    }
    if let Some(pair) = cell.split_once(':') {
        tries.push(pair);
    }
    for (owner, name) in tries {
        let (owner, name) = (owner.trim(), name.trim());
        if name.is_empty() {
            continue;
        }
        if owner.eq_ignore_ascii_case("scene") {
            return Ok(ChannelAddr::scene(name));
        }
        let mut hits = scene.items.iter().filter(|i| i.name == owner);
        if let (Some(i), None) = (hits.next(), hits.next()) {
            return Ok(ChannelAddr::item(i.id, name));
        }
    }
    parsed
}

/// Reads CSV back as a patch: an empty cell or `~` leaves a value alone,
/// `!` clears it (the pass inherits). Unknown pass columns are made when
/// `create`, else refused. `dry` only reports. One undo step.
fn csv_import(e: &mut Editor, gid: u64, text: &str, create: bool, dry: bool) -> Result<String> {
    // A spreadsheet set to German saves `;` and decimal commas.
    let text = text.trim_start_matches('\u{feff}');
    let sep = csv_separator(text);
    let rows: Vec<Vec<String>> = csv_rows_by(text, sep)
        .into_iter()
        .filter(|r| !r.first().is_some_and(|f| f.starts_with('#')))
        .filter(|r| r.iter().any(|f| !f.trim().is_empty()))
        .map(|r| {
            if sep == ';' {
                r.iter().map(|f| decimal_points(f)).collect()
            } else {
                r
            }
        })
        .collect();
    let Some(header) = rows.first() else {
        return Err("The CSV is empty".into());
    };
    if header.first().map(|h| h.trim()) != Some("channel") {
        return Err("The CSV's first column must be \"channel\"".into());
    }
    let skip = if header.get(1).map(|h| h.trim()) == Some("label") {
        2
    } else {
        1
    };
    let g = e.scene.pass_group(gid).ok_or("pass group gone")?;
    let mut columns: Vec<(String, Option<u64>)> = Vec::new();
    for name in &header[skip..] {
        let name = name.trim().to_owned();
        let mut hits = g.passes.iter().filter(|p| p.name == name);
        let id = hits.next().map(|p| p.id);
        if hits.next().is_some() {
            return Err(format!("{} has several passes called {name}", g.name));
        }
        if id.is_none() && !create {
            return Err(format!(
                "{} has no pass called {name} (import with create:true to make it)",
                g.name
            ));
        }
        columns.push((name, id));
    }
    // (column, channel, Some(value) or None to clear)
    let mut changes: Vec<(usize, ChannelAddr, Option<String>)> = Vec::new();
    let mut new_channels = Vec::new();
    for row in &rows[1..] {
        let a = csv_channel(&e.scene, row, skip == 2)?;
        if !g.channels.contains(&a) {
            if !carriable(&e.scene, &a) {
                return Err(format!("No channel {}", a.text()));
            }
            if !new_channels.contains(&a) {
                new_channels.push(a.clone());
            }
        }
        for (k, cell) in row.iter().skip(skip).enumerate() {
            if k >= columns.len() {
                break;
            }
            let cell = cell.trim();
            if cell.is_empty() || cell == "~" {
                continue;
            }
            let value = (cell != "!").then(|| cell.to_owned());
            let now = columns[k]
                .1
                .and_then(|pid| g.pass(pid))
                .and_then(|p| p.values.get(&a).cloned());
            if now != value {
                changes.push((k, a.clone(), value));
            }
        }
    }
    let made: Vec<&str> = columns
        .iter()
        .filter(|c| c.1.is_none())
        .map(|c| c.0.as_str())
        .collect();
    let mut report = format!("{} values change", changes.len());
    if !made.is_empty() {
        report.push_str(&format!(", new passes: {}", made.join(", ")));
    }
    if !new_channels.is_empty() {
        report.push_str(&format!(", {} channels join the group", new_channels.len()));
    }
    if dry {
        return Ok(format!("Dry run: {report}"));
    }
    // Values go in as the table writes them: checked on a scratch copy.
    let mut checked = Vec::with_capacity(changes.len());
    for (k, a, v) in changes {
        let v = match v {
            Some(v) => Some(canonical(e, &a, &v)?),
            None => None,
        };
        checked.push((k, a, v));
    }
    as_one_step(e, "Import Pass CSV", |e| {
        let active = e.scene.pass_group(gid).and_then(|g| g.active);
        restore_base(e, gid)?;
        let mut ids = Vec::new();
        for (name, id) in &columns {
            let id = match id {
                Some(id) => *id,
                None => {
                    let id = new_id(&mut e.scene)?;
                    e.scene.pass_group_mut(gid)?.passes.push(RenderPass {
                        id,
                        name: name.clone(),
                        render: true,
                        values: BTreeMap::new(),
                    });
                    id
                }
            };
            ids.push(id);
        }
        let g = e.scene.pass_group_mut(gid)?;
        g.channels.extend(new_channels);
        for (k, a, v) in checked {
            let p = g.pass_mut(ids[k]).ok_or("pass gone")?;
            match v {
                Some(v) => {
                    p.values.insert(a, v);
                }
                None => {
                    p.values.remove(&a);
                }
            }
        }
        if let Some(pid) = active {
            activate_now(e, gid, Some(pid))?;
        }
        Ok(())
    })?;
    Ok(format!("Imported: {report}"))
}
