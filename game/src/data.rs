//! The converter's manifest and models, as the fight and the picture need them.
use crate::command::Command;
use anyhow::{anyhow, ensure, Context, Result};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use kumite_assets::console::formats::gltf_model::{self as glb, ModelData, Track};
use kumite_sdk as sdk;
use serde::Deserialize;
use std::collections::HashMap;

/// The fighters to choose. The converter's next four are other clothes of [`ALTERNATES`].
pub const COUNT: usize = 20;
const ALTERNATES: [usize; 4] = [2, 4, 7, 13];
pub const COSTUMES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pick {
    pub id: usize,
    /// From [`COSTUMES`] on: those of the fighter's other model.
    pub costume: usize,
    pub partner: usize,
}

#[derive(Deserialize)]
pub struct Catalog {
    pack: String,
    format: u32,
    pub fighters: Vec<Entry>,
    pub arenas: Vec<Arena>,
    /// The pieces of the interface, and what is behind the select screen.
    pub interface: Vec<Interface>,
    pub sounds: Vec<Bank>,
    pub music: Vec<Tune>,
}
#[derive(Clone, Deserialize)]
pub struct Interface {
    pub file: String,
    /// Of each piece its corner in the picture and its size.
    #[serde(default)]
    pub pieces: HashMap<String, [f32; 4]>,
    /// The fighters' schools.
    #[serde(default)]
    pub schools: Vec<String>,
}
#[derive(Deserialize)]
pub struct Tune {
    pub file: String,
}
#[derive(Deserialize)]
pub struct Bank {
    pub bank: String,
    ids: HashMap<String, String>,
}
impl Bank {
    /// Its files by their numbers.
    pub fn files(&self) -> HashMap<u16, String> {
        self.ids.iter().filter_map(|(id, file)| Some((id.parse().ok()?, file.clone()))).collect()
    }
}
#[derive(Deserialize)]
pub struct Arena {
    pub name: String,
    pub file: String,
}
#[derive(Deserialize)]
pub struct Entry {
    pub name: String,
    pub file: String,
    pub faces: [String; 2],
    pub voice: String,
    clips: Vec<ClipEntry>,
    hurt: Hurt,
    defence: i32,
    moves: Vec<serde_json::Value>,
}
#[derive(Clone, Deserialize)]
struct ClipEntry {
    name: String,
    ticks: f32,
    loops: bool,
}
/// The bones that can be hit, and how far around, above and below them.
#[derive(Clone, Debug, Deserialize)]
pub struct Hurt {
    pub bones: Vec<usize>,
    pub radius: f32,
    pub up: f32,
    pub down: f32,
}

impl Catalog {
    pub fn load() -> Result<Self> {
        Self::parse(&sdk::file("assets/manifest.json").context("no asset index")?)
    }
    pub fn parse(data: &[u8]) -> Result<Self> {
        let c: Self = serde_json::from_slice(data)?;
        ensure!(c.pack == "rival_schools" && c.format == 1 && c.fighters.len() == COUNT + ALTERNATES.len() && !c.arenas.is_empty(), "this pak needs to be built again");
        Ok(c)
    }
    /// How many costumes a fighter has.
    pub fn costumes(id: usize) -> usize {
        if ALTERNATES.contains(&id) {
            2 * COSTUMES
        } else {
            COSTUMES
        }
    }
    /// The model of a choice, and its costume.
    pub fn model(&self, pick: Pick) -> (&Entry, usize) {
        let other = ALTERNATES.iter().position(|&id| id == pick.id).filter(|_| pick.costume >= COSTUMES);
        (&self.fighters[other.map_or(pick.id, |i| COUNT + i)], pick.costume % COSTUMES)
    }
    pub fn sound(&self, bank: &str, id: u16) -> Option<&str> {
        self.sounds.iter().find(|b| b.bank == bank)?.ids.get(&id.to_string()).map(String::as_str)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Guard {
    Any,
    Standing,
    Crouching,
    None,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Area {
    pub bone: usize,
    pub radius: f32,
    pub up: f32,
    pub down: f32,
}
/// An attack's blow; lengths are the original's, 1000 to a metre, angles 256 to a turn.
#[derive(Clone, Debug, Deserialize)]
pub struct Hit {
    pub from: f32,
    pub ticks: f32,
    pub damage: i32,
    pub guard: Guard,
    pub areas: Vec<Area>,
    pub reaction: u8,
    pub push: f32,
    pub lift: f32,
    pub angle: f32,
    pub height: u8,
    pub sound: u8,
    pub gauge: u8,
    pub hits: u8,
    pub interval: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Attack,
    Special,
    /// Only out of a guard.
    Counter,
    Throw,
    Team,
}
#[derive(Clone, Debug)]
pub struct Throw {
    pub clip: usize,
    pub victim: usize,
    pub damage: Vec<(f32, i32)>,
    pub then: Vec<Next>,
    /// How far the caught one is put from its thrower, by where the two clips begin.
    pub gap: f32,
    /// Both are on one spot, the caught one's clip has it ahead.
    pub close: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    Move(usize),
    /// A move without a command that comes by itself, when the blow has landed.
    Follow(usize),
    /// The jump after the one hit into the air: at once, or when up is held.
    Chase {
        auto: bool,
    },
}
#[derive(Clone, Debug)]
pub struct Cancel {
    pub to: To,
    pub at: [f32; 2],
}
/// A clip a move goes on with: its number, the tick it starts from, the move's tick it comes at, the ticks to blend.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Next {
    pub clip: usize,
    pub start: f32,
    pub at: f32,
    pub blend: f32,
    /// It leaves out the step of the clip's first pose.
    pub stays: bool,
}
/// One blow of a move, by the move's ticks: 1 is the first.
#[derive(Clone, Debug)]
pub struct Blow {
    pub at: f32,
    pub ticks: f32,
    /// By what the fighter holds, a bat or a sword, or by its hand's flame.
    pub held: bool,
    /// It waits: who strikes this fighter then is struck by it.
    pub answers: bool,
    pub hit: Hit,
}
/// From a tick on, what each moves: to the side, up and ahead in metres; and what is added to that each tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub at: f32,
    pub step: Vec3,
    pub pull: Vec3,
    /// It goes the way it had at first, even if the fighter turns.
    pub straight: bool,
}
/// How far a tick moves, if the path says it; and whether straight on.
pub fn moved(path: &[Step], tick: f32) -> Option<(Vec3, bool)> {
    path.iter().rev().find(|s| s.at <= tick).map(|s| (s.step + s.pull * (tick - s.at), s.straight))
}
/// Something thrown at the other one.
#[derive(Clone, Debug)]
pub struct Thing {
    /// The tick it appears, and the last one it can hit in.
    pub at: f32,
    pub until: f32,
    /// From the fighter's place, or from the middle of these bones: the first list for ahead, the other for up.
    pub place: Vec3,
    pub bones: [Vec<usize>; 2],
    pub blows: Vec<Blow>,
    pub path: Vec<Step>,
}
#[derive(Clone, Debug)]
pub struct Move {
    /// The command as the converter writes it.
    pub name: String,
    pub command: Command,
    pub kind: Kind,
    /// Standing, crouching, in the air.
    pub from: [bool; 3],
    /// Only while running, only out of a guard.
    pub running: bool,
    pub counter: bool,
    pub levels: u8,
    pub blend: f32,
    /// Its clips one after another; the first comes at 0.
    pub clips: Vec<Next>,
    /// The tick it is over, if it does not land before.
    pub end: f32,
    /// It ends on the ground.
    pub lands: bool,
    pub path: Vec<Step>,
    /// From this tick to that one it turns to the other one.
    pub turns: Vec<[f32; 2]>,
    pub blows: Vec<Blow>,
    pub things: Vec<Thing>,
    pub throw: Option<Throw>,
    /// When a throw catches who is near, by the clip's ticks. None: when it starts, or when its blow lands.
    pub catch: Option<[f32; 2]>,
    pub cancels: Vec<Cancel>,
}

pub struct Clip {
    pub name: String,
    pub ticks: f32,
    pub loops: bool,
    /// The tick and the number of its sounds.
    pub sounds: Vec<(f32, u16)>,
    /// From a tick on: the extra models shown, and the nodes whose own they stand for.
    models: Vec<(f32, Vec<[usize; 2]>)>,
    tracks: glb::Clip,
}
/// The place and the turn of every node.
pub type Pose = Vec<(Vec3, Quat)>;

/// A fighter's skeleton, clips and moves, and its model.
pub struct Kit {
    pub model: ModelData,
    pub clips: Vec<Clip>,
    names: HashMap<String, usize>,
    pub moves: Vec<Move>,
    /// What the fighter does as the other one's partner.
    pub team: Option<Move>,
    pub hurt: Hurt,
    pub defence: i32,
    /// The nodes that swing, a parent before its children; and all that are extra models.
    pub swings: Vec<(usize, Swing)>,
    pub extras: Vec<usize>,
}

/// The nodes of the skeleton: the way it travels, the hip, then its bones.
pub const TRAVEL: usize = 0;
pub const BONES: usize = 2;
/// The bones of the hands and the feet, which strike where the disc's data names no bone.
pub const LIMBS: [usize; 4] = [4, 7, 11, 14];
fn limb(bone: usize) -> Area {
    Area { bone, radius: 260., up: 260., down: 260. }
}
/// How far from each other the clips of most throws have their two.
const APART: f32 = 1.;

/// How a node swings, a piece of hair or cloth: metres, radians, ticks.
#[derive(Deserialize, Clone)]
pub struct Swing {
    /// Its place on its parent, where that is not the model's.
    place: Option<Vec3>,
    inertia: f32,
    gravity: f32,
    spring: f32,
    damp: f32,
    /// How far it may turn about x, and about y if it does.
    x: [f32; 2],
    y: Option<[f32; 2]>,
    /// The bone of the leg that lifts it.
    thigh: Option<String>,
    /// It does not bend back while the piece above is at its lowest.
    #[serde(default)]
    pub straight: bool,
}

#[derive(Deserialize)]
struct Extras {
    #[serde(default)]
    sounds: Vec<(f32, u16)>,
    #[serde(default)]
    models: Vec<(f32, Vec<String>)>,
}
#[derive(Deserialize, Default)]
struct Kept {
    swing: Option<Swing>,
    replaces: Option<String>,
}
#[derive(Deserialize)]
struct RawNode {
    #[serde(default)]
    extras: Kept,
}
#[derive(Deserialize)]
struct Animation {
    name: String,
    extras: Extras,
}
#[derive(Deserialize)]
struct Animations {
    animations: Vec<Animation>,
    nodes: Vec<RawNode>,
}

#[derive(Deserialize)]
struct RawCancel {
    command: String,
    clip: Option<String>,
    at: serde_json::Value,
    #[serde(rename = "move")]
    follow: Option<Box<RawMove>>,
}
#[derive(Deserialize)]
struct RawThen {
    clip: String,
    start: f32,
    at: f32,
    blend: f32,
    #[serde(default)]
    stays: bool,
}
#[derive(Deserialize)]
struct RawHit {
    at: f32,
    hit: Hit,
}
#[derive(Deserialize)]
struct RawStep {
    at: f32,
    step: [f32; 3],
    pull: [f32; 3],
    #[serde(default)]
    straight: bool,
}
#[derive(Deserialize)]
struct RawThing {
    at: f32,
    until: f32,
    place: Option<[f32; 3]>,
    bones: [Vec<usize>; 2],
    hits: Vec<RawHit>,
    motion: Vec<RawStep>,
}
#[derive(Deserialize)]
struct RawThrow {
    clip: Option<String>,
    victim: Option<String>,
    damage: Vec<(f32, i32)>,
    #[serde(default)]
    then: Vec<RawThen>,
}
/// Of one that follows by itself the first five are not given.
#[derive(Deserialize)]
struct RawMove {
    #[serde(default)]
    command: String,
    clip: Option<String>,
    #[serde(default)]
    from: Vec<String>,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    levels: u8,
    #[serde(default)]
    conditions: u32,
    #[serde(default)]
    blend: f32,
    #[serde(default)]
    stays: bool,
    #[serde(default)]
    turns: Vec<[f32; 2]>,
    #[serde(default)]
    start: f32,
    hit: Option<Hit>,
    throw: Option<RawThrow>,
    #[serde(default)]
    then: Vec<RawThen>,
    #[serde(default)]
    hits: Vec<RawHit>,
    #[serde(default)]
    motion: Vec<RawStep>,
    #[serde(default)]
    things: Vec<RawThing>,
    end: Option<f32>,
    lands: Option<f32>,
    #[serde(default)]
    cancels: Vec<RawCancel>,
}

/// Ahead, up, to the side in millimetres, as the game's: to the side, up, ahead in metres.
fn metres([z, y, x]: [f32; 3]) -> Vec3 {
    Vec3::new(x, y, z) / 1000.
}
fn path(raw: &[RawStep]) -> Vec<Step> {
    raw.iter().map(|s| Step { at: s.at, step: metres(s.step), pull: metres(s.pull), straight: s.straight }).collect()
}

/// The clip's ticks in which a cancel is taken.
fn window(at: &serde_json::Value, end: f32) -> Option<[f32; 2]> {
    let serde_json::Value::Array(l) = at else { return Some([end - 1., f32::MAX]) };
    let tick = |i: usize| l.get(i).and_then(serde_json::Value::as_f64).map(|t| t as f32);
    Some([tick(0)?, tick(1).unwrap_or(f32::MAX)])
}

impl Kit {
    pub fn load(entry: &Entry, costume: usize) -> Result<Self> {
        Self::read(sdk::file(&format!("assets/{}", entry.file)).with_context(|| format!("no {}", entry.file))?, entry, costume)
    }
    /// `costume`: also the model, in these clothes.
    pub fn read(bytes: Vec<u8>, entry: &Entry, costume: usize) -> Result<Self> {
        // (the loader keeps no model that is hidden by its size)
        let bytes = grown(bytes);
        let mut model = ModelData::from_glb_variant(&bytes, Some(costume as u32)).map_err(|e| anyhow!(e))?;
        // (the loader leaves out what the file adds to its clips)
        let length = bytes.get(12..16).and_then(|b| b.try_into().ok()).map_or(0, u32::from_le_bytes) as usize;
        let json = bytes.get(20..20 + length).context("a model cut short")?;
        let extras: Animations = serde_json::from_slice(json)?;
        let named = |name: &str| model.nodes.iter().position(|n| n.name == name);
        let mut worn = HashMap::new();
        for (i, n) in extras.nodes.iter().enumerate() {
            if let Some(r) = &n.extras.replaces {
                worn.insert(model.nodes.get(i).context("an extra model without a node")?.name.clone(), [i, named(r).context("an extra model for no bone")?]);
            }
        }
        let swings: Vec<_> = extras.nodes.into_iter().enumerate().filter_map(|(i, n)| Some((i, n.extras.swing?))).collect();
        ensure!(extras.animations.iter().flat_map(|a| &a.extras.models).flat_map(|m| &m.1).all(|m| worn.contains_key(m)), "an extra model that is not there");
        let shown = |l: Vec<(f32, Vec<String>)>| l.into_iter().map(|(at, l)| (at, l.iter().map(|m| worn[m]).collect())).collect::<Vec<_>>();
        let mut sounds: HashMap<_, _> = extras.animations.into_iter().map(|a| (a.name, (a.extras.sounds, shown(a.extras.models)))).collect();
        let mut clips = vec![];
        for c in &entry.clips {
            let tracks = model.clips.remove(&c.name).with_context(|| format!("{} has no {}", entry.file, c.name))?;
            let keys = |c: &glb::Channel| match &c.track {
                Track::T(v) | Track::S(v) => v.len(),
                Track::R(v) => v.len(),
            };
            let sound = |c: &glb::Channel| c.node < model.nodes.len() && !c.times.is_empty() && keys(c) >= c.times.len();
            ensure!(tracks.channels.iter().all(sound), "a broken clip {}", c.name);
            let (sounds, models) = sounds.remove(&c.name).unwrap_or_default();
            clips.push(Clip { name: c.name.clone(), ticks: c.ticks.max(1.), loops: c.loops, sounds, models, tracks });
        }
        let raw = entry.moves.iter().map(|m| RawMove::deserialize(m).with_context(|| format!("a move {m}")));
        let mut kit = Self::new(model, clips, raw.collect::<Result<Vec<_>>>()?, entry.hurt.clone(), entry.defence)?;
        ensure!(swings.iter().all(|(i, _)| kit.model.nodes.get(*i).is_some_and(|n| n.parent.is_some_and(|p| p < *i))), "a cloth that hangs on nothing");
        kit.extras = worn.values().map(|w| w[0]).collect();
        kit.swings = swings;
        Ok(kit)
    }

    fn new(model: ModelData, clips: Vec<Clip>, raw: Vec<RawMove>, hurt: Hurt, defence: i32) -> Result<Self> {
        ensure!(!clips.is_empty() && model.nodes.len() > BONES + 14, "a model without a fighter's skeleton");
        let names = clips.iter().enumerate().map(|(i, c)| (c.name.clone(), i)).collect();
        let mut kit = Self { model, clips, names, moves: vec![], team: None, hurt, defence, swings: vec![], extras: vec![] };
        ensure!(kit.names.contains_key("own_001"), "a fighter that cannot stand");
        let last = kit.model.nodes.len() - BONES;
        ensure!(kit.hurt.bones.iter().all(|&b| b < last), "a bone that is not there");
        let mut found = vec![];
        for r in raw {
            if let Some(m) = kit.read_move(&r)? {
                if m.kind == Kind::Team {
                    kit.team.get_or_insert(m);
                } else {
                    kit.moves.push(m);
                    found.push(r);
                }
            }
        }
        // (a cancel names the command and the clip of the move it leads to)
        for (i, r) in found.iter().enumerate() {
            let end = kit.moves[i].end - kit.moves[i].blend + r.start;
            let mut list: Vec<_> = r.cancels.iter().flat_map(|c| kit.cancel(c, &found, end)).collect();
            for c in &r.cancels {
                let Some((follow, clip)) = c.follow.as_ref().zip(c.clip.as_ref()) else { continue };
                let Some(m) = kit.follow(follow, clip)? else { continue };
                // (the blow lands in the last ticks of the window)
                list.extend(window(&c.at, end).map(|[from, to]| Cancel { to: To::Follow(kit.moves.len()), at: [from, to + 3.] }));
                kit.moves.push(m);
            }
            kit.moves[i].cancels = list;
        }
        Ok(kit)
    }

    /// A move may be there twice, for the ground and for the air: the fight takes the one that can start.
    fn cancel(&self, c: &RawCancel, all: &[RawMove], end: f32) -> Vec<Cancel> {
        let Some(at) = window(&c.at, end) else { return vec![] };
        if matches!(c.command.as_str(), "8" | "") && c.clip.as_deref() == Some("own_002") {
            return vec![Cancel { to: To::Chase { auto: c.command.is_empty() }, at }];
        }
        let same = |r: &RawMove| r.command == c.command && r.clip == c.clip && r.kind != "guard cancel";
        all.iter().enumerate().filter(|(_, r)| same(r)).map(|(n, _)| Cancel { to: To::Move(n), at }).collect()
    }

    /// A move that no command starts.
    fn follow(&self, r: &RawMove, clip: &str) -> Result<Option<Move>> {
        let Some(&first) = self.names.get(clip) else { return Ok(None) };
        self.build(r, Command { motion: vec![], buttons: 0 }, Kind::Special, first)
    }

    /// None: a step, a jump or a turn, which the fight does itself, or a move from the back.
    fn read_move(&self, r: &RawMove) -> Result<Option<Move>> {
        let (Some(command), Some(clip)) = (Command::parse(&r.command), r.clip.as_deref()) else { return Ok(None) };
        let kind = match r.kind.as_str() {
            "attack" => Kind::Attack,
            "special" => Kind::Special,
            "guard cancel" => Kind::Counter,
            "throw" => Kind::Throw,
            "team-up" => Kind::Team,
            _ => return Ok(None),
        };
        let back = r.conditions & 0x30_0000 == 0x20_0000 || r.conditions & 0x600_0000 == 0x400_0000;
        let Some(&first) = self.names.get(clip).filter(|_| command.buttons != 0 && !back) else { return Ok(None) };
        self.build(r, command, kind, first)
    }

    fn build(&self, r: &RawMove, command: Command, kind: Kind, first: usize) -> Result<Option<Move>> {
        let mut clips = vec![Next { clip: first, start: r.start, at: 0., blend: r.blend, stays: r.stays }];
        clips.extend(self.then(&r.then));
        // (without an end of its own: when its last clip is over)
        let played = clips.last().map_or(0., |n| n.at + n.blend + (self.clips[n.clip].ticks - n.start).max(1.));
        let airborne = !r.from.is_empty() && r.from.iter().all(|f| f == "airborne");
        let lands = r.lands.is_some();
        let end = match (r.end, r.lands) {
            (Some(end), _) => end,
            // (it holds its last pose until then; from the air that takes as long as it is high)
            (_, Some(tick)) => tick + if airborne { 200. } else { 30. },
            _ => played,
        };
        let named = |name: &Option<String>| name.as_ref().and_then(|n| self.names.get(n)).copied();
        let throw = r.throw.as_ref().and_then(|t| {
            let (clip, victim) = (named(&t.clip)?, named(&t.victim)?);
            let mut damage = t.damage.clone();
            let found: i32 = damage.iter().map(|d| d.1).sum();
            if found < 10 {
                // (one whose damage, or all but its first bit, is in the program's code)
                damage.push(((self.clips[clip].ticks * 0.6).round(), 20 - found));
            }
            let close = self.nodes(&self.pose(victim, 0.))[BONES].w_axis.z < -0.7;
            let gap = if close { 0. } else { APART } - self.travel(clip, 0.).z - self.travel(victim, 0.).z;
            Some(Throw { clip, victim, damage, then: self.then(&t.then), gap, close })
        });
        let window = |c: &RawCancel| Some([c.at.get(0)?.as_f64()? as f32, c.at.get(1)?.as_f64().map_or(f32::MAX, |t| t as f32)]);
        let catch = r.cancels.iter().filter(|c| c.command.is_empty()).find_map(window);
        let mut m = Move {
            name: r.command.clone(),
            from: ["standing", "crouching", "airborne"].map(|s| r.from.iter().any(|f| f == s)),
            running: r.conditions & 0x80_0000 != 0,
            counter: r.conditions & 0x100_0000 != 0 || kind == Kind::Counter,
            levels: r.levels,
            blend: r.blend,
            end,
            lands,
            // (the tick it lands in is the ground's)
            path: path(&r.motion).into_iter().filter(|s| r.lands.is_none_or(|t| s.at < t)).collect(),
            turns: r.turns.clone(),
            blows: vec![],
            things: vec![],
            throw,
            catch,
            cancels: vec![],
            clips,
            kind,
            command,
        };
        m.blows = self.blows(r, &m);
        for t in &r.things {
            let Some(place) = t.place else { continue };
            let blows = t.hits.iter().map(|h| Blow { at: h.at, ticks: t.until + 1. - h.at, held: false, answers: false, hit: h.hit.clone() });
            let blows: Vec<_> = blows.filter(|b| b.hit.damage > 0).collect();
            if !blows.is_empty() {
                m.things.push(Thing { at: t.at, until: t.until, place: metres(place), bones: t.bones.clone(), blows, path: path(&t.motion) });
            }
        }
        let areas = m.blows.iter().flat_map(|b| &b.hit.areas).map(|a| a.bone);
        ensure!(areas.chain(m.things.iter().flat_map(|t| t.bones.iter().flatten().copied())).all(|b| b < 15), "a bone that is not there");
        let nothing = m.blows.is_empty() && m.things.is_empty() && m.throw.is_none();
        match kind {
            Kind::Throw if m.throw.is_none() => return Ok(None),
            Kind::Attack if nothing => return Ok(None),
            Kind::Special | Kind::Counter if nothing => self.guess(&mut m),
            _ => {}
        }
        Ok(Some(m))
    }
    fn then(&self, raw: &[RawThen]) -> Vec<Next> {
        raw.iter().filter_map(|t| Some(Next { clip: *self.names.get(&t.clip)?, start: t.start, at: t.at, blend: t.blend, stays: t.stays })).collect()
    }

    /// The blows of the body and of what it holds, in their order.
    fn blows(&self, r: &RawMove, m: &Move) -> Vec<Blow> {
        // (a hit so late is one that something else strikes with, which has it too)
        let own = r.hit.iter().filter(|h| h.from < 100.).map(|h| (h.from + r.blend - r.start, h));
        let mut own: Vec<_> = own.chain(r.hits.iter().map(|h| (h.at, &h.hit))).collect();
        own.sort_by(|a, b| a.0.total_cmp(&b.0));
        // the next takes the place of the one before
        let until = |i: usize| own.get(i + 1).map_or(m.end, |n| n.0);
        let own = own.iter().enumerate().map(|(i, &(at, h))| Blow { at, ticks: h.ticks.max(1.).min(until(i) - at), held: false, answers: false, hit: h.clone() });
        let mut blows: Vec<_> = own.filter(|b| b.ticks > 0.).collect();
        for t in r.things.iter().filter(|t| t.place.is_none()) {
            for h in &t.hits {
                // (one that would come only after its thing is gone: the thing is held ready for a blow)
                let answers = h.at > t.until;
                let at = if answers { t.at } else { h.at };
                let ticks = if answers { f32::MAX } else { h.hit.ticks.max(1.) };
                // without damage it only catches, for a throw
                if h.hit.damage > 0 || m.throw.is_some() {
                    blows.push(Blow { at, ticks: ticks.min(t.until + 1. - at), held: true, answers, hit: h.hit.clone() });
                }
            }
        }
        blows.sort_by(|a, b| a.at.total_cmp(&b.at));
        if let ([], [], None, Some(h)) = (&blows[..], &r.things[..], &m.throw, &r.hit) {
            // shortcut: when the one with a hit but without a thing strikes is not known
            blows.push(Blow { at: (m.end * 0.4).round(), ticks: 6., held: false, answers: false, hit: Hit { areas: LIMBS.map(limb).to_vec(), ..h.clone() } });
        }
        blows
    }

    /// The blow of a special move without one in the data: the hands and feet strike, with made-up numbers.
    fn guess(&self, m: &mut Move) {
        let hit = Hit {
            from: 0.,
            ticks: 0.,
            damage: if m.levels > 0 { 30 } else { 14 },
            guard: Guard::Any,
            areas: LIMBS.map(limb).to_vec(),
            reaction: 2,
            push: 40.,
            lift: 0.,
            angle: 224.,
            height: 65,
            sound: 2,
            gauge: 132,
            hits: 1,
            interval: 0.,
        };
        m.blows.push(Blow { at: (m.end * 0.2).max(6.).round(), ticks: (m.end * 0.45).round(), held: false, answers: false, hit });
    }

    /// A clip by its bank and number; one the disc does not have: standing.
    pub fn clip(&self, name: &str) -> usize {
        self.names.get(name).or_else(|| self.names.get("own_001")).copied().unwrap_or(0)
    }
    #[cfg(test)]
    pub fn has(&self, name: &str) -> bool {
        self.names.contains_key(name)
    }
    pub fn pose(&self, clip: usize, tick: f32) -> Pose {
        let mut pose: Pose = self.model.nodes.iter().map(|n| (n.t, n.r)).collect();
        for c in &self.clips[clip].tracks.channels {
            let (a, b, f) = glb::sample_index(&c.times, tick / 60.);
            match &c.track {
                Track::T(v) => pose[c.node].0 = v[a].lerp(v[b], f),
                Track::R(v) => pose[c.node].1 = v[a].slerp(v[b], f),
                Track::S(_) => {}
            }
        }
        pose
    }
    /// The extra models shown at a tick of a clip, each with the node whose own it stands for.
    pub fn models(&self, clip: usize, tick: f32) -> &[[usize; 2]] {
        self.clips[clip].models.iter().rev().find(|m| m.0 <= tick).map_or(&[], |m| &m.1)
    }
    /// How far the clip has walked.
    pub fn travel(&self, clip: usize, tick: f32) -> Vec3 {
        for c in &self.clips[clip].tracks.channels {
            if let (TRAVEL, Track::T(v)) = (c.node, &c.track) {
                let (a, b, f) = glb::sample_index(&c.times, tick / 60.);
                return v[a].lerp(v[b], f);
            }
        }
        Vec3::ZERO
    }
    /// The nodes whose own part is not shown while these extra models are worn.
    pub fn hidden(&self, worn: &[[usize; 2]]) -> Vec<usize> {
        let off = self.extras.iter().filter(|e| worn.iter().all(|m| m[0] != **e));
        off.chain(worn.iter().map(|m| &m[1])).copied().collect()
    }
    /// Its hair and clothes at rest, each with the thigh that lifts it.
    pub fn swung(&self) -> Vec<(Swung, Option<usize>)> {
        let named = |name: &str| self.model.nodes.iter().position(|n| n.name == name);
        self.swings.iter().map(|(i, s)| (Swung::new(self.model.nodes[*i].r), s.thigh().and_then(named))).collect()
    }
    /// The turns of what swings, after some ticks.
    pub fn swing(&self, swung: &mut [(Swung, Option<usize>)], at: Mat4, pose: &mut Pose, steps: u32) {
        let mut now = self.nodes(pose);
        for n in 0..swung.len() {
            let (i, swing) = &self.swings[n];
            let held = swing.straight && n > 0 && swung[n - 1].0.lowest;
            let (s, thigh) = &mut swung[n];
            let Some(parent) = self.model.nodes[*i].parent else { continue };
            // (the thigh's turn about its x, the first of its three)
            let leg = thigh.map(|t| Mat3::from_quat(pose[t].1).z_axis).map(|z| (-z.y).atan2(z.z));
            let on = at * now[parent];
            for _ in 0..steps {
                pose[*i].1 = swing.step(s, &on, pose[*i].0, leg, held);
            }
            if steps == 0 {
                pose[*i].1 = Quat::from_rotation_y(s.at.y) * Quat::from_rotation_x(s.at.x);
            }
            now[*i] = now[parent] * Mat4::from_rotation_translation(pose[*i].1, pose[*i].0);
        }
    }
    /// The nodes of a pose, standing at the origin and facing +z.
    pub fn nodes(&self, pose: &Pose) -> Vec<Mat4> {
        let local = |(i, &(t, r)): (usize, &(Vec3, Quat))| {
            let t = if i == TRAVEL { Vec3::new(0., t.y, 0.) } else { t };
            Mat4::from_rotation_translation(r, t)
        };
        let locals: Vec<_> = pose.iter().enumerate().map(local).collect();
        glb::globals_from_locals(&self.model.nodes, &locals)
    }
}

/// A model file with its hidden parts in their full size: they are shown one at a time by [`Kit::models`].
fn grown(mut bytes: Vec<u8>) -> Vec<u8> {
    const SMALL: &[u8] = b"\"scale\":[0,0,0]";
    let length = bytes.get(12..16).and_then(|b| b.try_into().ok()).map_or(0, u32::from_le_bytes) as usize;
    for i in 0..(20 + length).min(bytes.len()).saturating_sub(SMALL.len()) {
        if bytes[i..].starts_with(SMALL) {
            bytes[i..i + SMALL.len()].copy_from_slice(b"\"scale\":[1,1,1]");
        }
    }
    bytes
}

impl Swing {
    /// Goes on by a tick. `on`: the parent, in the arena; `from`: the piece's place in it; `leg`: how far the thigh is
    /// turned forward. The piece's own turn about y and x.
    /// `held`: the piece above is at its lowest.
    pub fn step(&self, s: &mut Swung, on: &Mat4, from: Vec3, leg: Option<f32>, held: bool) -> Quat {
        let turn = |s: &Swung| Quat::from_rotation_y(s.at.y) * Quat::from_rotation_x(s.at.x);
        let place = on.transform_point3(self.place.unwrap_or(from));
        let way = s.place.map_or(Vec3::ZERO, |p| place - p);
        // (one that is put elsewhere, or starts, is not thrown about)
        let push = if way.length() < 0.5 { way - s.way } else { Vec3::ZERO };
        (s.place, s.way) = (Some(place), if way.length() < 0.5 { way } else { Vec3::ZERO });
        let axes = |s: &Swung| [Vec3::X, Vec3::Y].map(|v| on.transform_vector3(turn(s) * v));
        let [x, y] = axes(s);
        let go = |at: &mut f32, speed: &mut f32, push: f32, [low, high]: [f32; 2]| {
            *speed += push - *speed * self.damp;
            *at += *speed;
            if *at <= low || *at >= high {
                (*at, *speed) = (at.clamp(low, high), 0.);
            }
            *speed -= *at * self.spring;
        };
        let low = if self.straight && held { 0. } else { leg.map_or(self.x[0], |l| -(std::f32::consts::FRAC_PI_2 + l)) };
        let low = low.min(self.x[1]);
        go(&mut s.at.x, &mut s.speed.x, -push.dot(y) * self.inertia, [low, self.x[1]]);
        s.lowest = s.at.x <= low;
        if let Some(limits) = self.y {
            go(&mut s.at.y, &mut s.speed.y, push.dot(x) * self.inertia, limits);
        }
        let [x, y] = axes(s);
        s.speed.x -= y.y * self.gravity;
        if self.y.is_some() {
            s.speed.y += x.y * self.gravity;
        }
        turn(s)
    }
    pub fn thigh(&self) -> Option<&str> {
        self.thigh.as_deref()
    }
}
/// Where a swinging piece is: its turn about x and y, how fast that goes, its place in the arena and the last step of it.
#[derive(Clone, Default)]
pub struct Swung {
    pub at: Vec2,
    pub speed: Vec2,
    place: Option<Vec3>,
    way: Vec3,
    pub lowest: bool,
}
impl Swung {
    /// As the model has it at rest.
    pub fn new(r: Quat) -> Self {
        let (y, x, _) = r.to_euler(glam::EulerRot::YXZ);
        Self { at: Vec2::new(x, y), ..Self::default() }
    }
}

impl Move {
    /// A throw that takes hold as it starts: the other one has to be near.
    pub fn takes(&self) -> bool {
        self.throw.is_some() && self.catch.is_none() && self.blows.is_empty()
    }
}

#[cfg(test)]
pub mod mock {
    //! A fighter without a disc: a post with a fist, who walks and has a jab, a throw and a shot.
    use super::*;
    use glb::{Channel, Node};

    pub fn kit() -> Kit {
        let mut nodes = vec![Node { name: "travel".into(), parent: None, t: Vec3::ZERO, r: Quat::IDENTITY, s: Vec3::ONE }];
        for i in 1..17 {
            let t = match i {
                1 => Vec3::Y,
                // (its left hand is always out)
                9 => Vec3::new(0., 0.3, 0.6),
                _ => Vec3::ZERO,
            };
            nodes.push(Node { name: i.to_string(), parent: Some(usize::from(i > 1)), t, r: Quat::IDENTITY, s: Vec3::ONE });
        }
        let model = ModelData { nodes, ..ModelData::empty() };
        let clip = |name: &str, ticks: f32, z: f32| Clip {
            name: name.into(),
            ticks,
            loops: z != 0.,
            sounds: vec![],
            models: vec![],
            tracks: glb::Clip { duration: ticks / 60., channels: vec![Channel { node: TRAVEL, times: vec![0., ticks / 60.], track: Track::T(vec![Vec3::ZERO, Vec3::new(0., 0., z)]) }] },
        };
        let clips = vec![
            clip("own_001", 60., 0.),
            clip("common_101", 30., 2.),
            clip("common_201", 23., 0.),
            clip("own_217", 30., 0.),
            clip("own_201", 40., 0.),
            clip("own_209", 40., 0.),
            clip("own_110", 48., 0.),
        ];
        let hit = |guard: &str, reaction: u8| {
            serde_json::json!({"from": 6, "ticks": 2, "damage": 10, "guard": guard, "reaction": reaction, "push": 20, "lift": 0,
                "angle": 224, "height": 0, "sound": 1, "gauge": 129, "hits": 1, "interval": 0,
                "areas": [{"bone": 7, "radius": 200, "up": 180, "down": 180}]})
        };
        let attack = |command: &str, from: &str, hit: serde_json::Value| {
            serde_json::json!({"command": command, "clip": "common_201", "from": [from], "kind": "attack", "conditions": 1,
                "blend": 3, "hit": hit, "cancels": [{"command": "LP", "clip": "common_201", "at": [12, null]}]})
        };
        let moves = [
            serde_json::json!({"command": "LP+HP", "clip": "own_217", "from": ["standing"], "kind": "throw",
                "conditions": 1, "throw": {"clip": "own_201", "victim": "own_209", "damage": [[10, 20]]},
                "cancels": [{"command": "", "clip": "own_201", "at": [6, 7]}]}),
            serde_json::json!({"command": "236+HP", "clip": "own_110", "from": ["standing", "crouching"],
                "kind": "special", "conditions": 3, "end": 48,
                "things": [{"at": 12, "until": 90, "place": [500, 0, 0], "bones": [[], [7]], "hits": [{"at": 13, "hit": hit("any", 1)}],
                    "motion": [{"at": 13, "step": [130, 0, 0], "pull": [0, 0, 0]}]}]}),
            serde_json::json!({"command": "214+HP", "clip": "own_110", "from": ["standing", "crouching"], "kind": "special",
                "conditions": 3, "blend": 3, "hit": hit("any", 1), "hits": [{"at": 20, "hit": hit("any", 1)}], "lands": 41,
                "then": [{"clip": "common_201", "start": 4, "at": 15, "blend": 0}],
                "motion": [{"at": 11, "step": [0, 100, 0], "pull": [0, -7, 0]}, {"at": 41, "step": [0, -9, 0], "pull": [0, -7, 0]}],
                "cancels": [{"command": "LK", "clip": "common_201", "at": [12, null]}]}),
            attack("LP", "standing", hit("any", 1)),
            attack("LK", "crouching", hit("crouching", 1)),
            attack("HP", "standing", hit("standing", 2)),
            serde_json::json!({"command": "LK", "clip": "common_201", "from": ["airborne"], "kind": "attack", "conditions": 4,
                "blend": 3, "hit": hit("any", 1)}),
            // it goes on by itself when it lands
            serde_json::json!({"command": "236+LK", "clip": "common_201", "from": ["standing", "crouching"], "kind": "special",
                "conditions": 3, "blend": 3, "hit": hit("any", 1),
                "cancels": [{"command": "", "clip": "own_110", "at": [5, 6], "move": {"blend": 3, "hit": hit("any", 1), "end": 30}}]}),
            // it waits for a blow
            serde_json::json!({"command": "214+LK", "clip": "own_110", "from": ["standing", "crouching"], "kind": "special",
                "conditions": 3, "blend": 3, "things": [{"at": 3, "until": 60, "place": null, "bones": [[], []],
                    "hits": [{"at": 90, "hit": hit("any", 1)}], "motion": []}], "end": 70}),
        ];
        let moves = moves.iter().map(|m| RawMove::deserialize(m).unwrap()).collect();
        let hurt = Hurt { bones: vec![0], radius: 300., up: 300., down: 300. };
        Kit::new(model, clips, moves, hurt, 4).unwrap()
    }
}
