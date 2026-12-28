//! The converter's manifest and models, as the fight and the picture need them.
use crate::command::Command;
use anyhow::{anyhow, ensure, Context, Result};
use glam::{Mat4, Quat, Vec3};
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
    pub sounds: Vec<Bank>,
    pub music: Vec<Tune>,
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
        let data = sdk::file("assets/manifest.json").context("no asset index")?;
        let c: Self = serde_json::from_slice(&data)?;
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
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    Move(usize),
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
/// Something thrown at the other one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub tick: f32,
    pub strong: bool,
}
#[derive(Clone, Debug)]
pub struct Move {
    /// The command as the converter writes it.
    pub name: String,
    pub command: Command,
    pub kind: Kind,
    /// Standing, crouching, in the air.
    pub from: [bool; 3],
    /// Only while running.
    pub running: bool,
    pub levels: u8,
    pub blend: f32,
    /// Its clips one after another, and where each starts.
    pub clips: Vec<(usize, f32)>,
    pub ticks: f32,
    pub hit: Option<Hit>,
    pub shot: Option<Shot>,
    pub throw: Option<Throw>,
    /// When a throw catches.
    pub catch: f32,
    pub cancels: Vec<Cancel>,
}

pub struct Clip {
    pub name: String,
    pub ticks: f32,
    pub loops: bool,
    /// The tick and the number of its sounds.
    pub sounds: Vec<(f32, u16)>,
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
}

/// The nodes of the skeleton: the way it travels, the hip, then its bones.
pub const TRAVEL: usize = 0;
pub const BONES: usize = 2;
/// The bones of the hands and the feet, which strike where the disc's data names no bone.
const LIMBS: [usize; 4] = [4, 7, 11, 14];

#[derive(Deserialize)]
struct Extras {
    #[serde(default)]
    sounds: Vec<(f32, u16)>,
}
#[derive(Deserialize)]
struct Animation {
    name: String,
    extras: Extras,
}
#[derive(Deserialize)]
struct Animations {
    animations: Vec<Animation>,
}

#[derive(Deserialize)]
struct RawCancel {
    command: String,
    clip: Option<String>,
    at: serde_json::Value,
}
#[derive(Deserialize)]
struct RawThen {
    clip: String,
    start: f32,
}
#[derive(Deserialize)]
struct RawThrow {
    clip: Option<String>,
    victim: Option<String>,
    damage: Vec<(f32, i32)>,
}
#[derive(Deserialize)]
struct RawMove {
    command: String,
    clip: Option<String>,
    from: Vec<String>,
    kind: String,
    #[serde(default)]
    levels: u8,
    conditions: u32,
    #[serde(default)]
    blend: f32,
    #[serde(default)]
    start: f32,
    hit: Option<Hit>,
    throw: Option<RawThrow>,
    #[serde(default)]
    then: Vec<RawThen>,
    #[serde(default)]
    cancels: Vec<RawCancel>,
}

impl Kit {
    /// `costume`: also the model, in these clothes.
    pub fn load(entry: &Entry, costume: usize) -> Result<Self> {
        let bytes = sdk::file(&format!("assets/{}", entry.file)).with_context(|| format!("no {}", entry.file))?;
        let mut model = ModelData::from_glb_variant(&bytes, Some(costume as u32)).map_err(|e| anyhow!(e))?;
        // (the loader leaves out what the file adds to its clips)
        let length = bytes.get(12..16).and_then(|b| b.try_into().ok()).map_or(0, u32::from_le_bytes) as usize;
        let json = bytes.get(20..20 + length).context("a model cut short")?;
        let extras: Animations = serde_json::from_slice(json)?;
        let mut sounds: HashMap<_, _> = extras.animations.into_iter().map(|a| (a.name, a.extras.sounds)).collect();
        let mut clips = vec![];
        for c in &entry.clips {
            let tracks = model.clips.remove(&c.name).with_context(|| format!("{} has no {}", entry.file, c.name))?;
            let keys = |c: &glb::Channel| match &c.track {
                Track::T(v) | Track::S(v) => v.len(),
                Track::R(v) => v.len(),
            };
            let sound = |c: &glb::Channel| c.node < model.nodes.len() && !c.times.is_empty() && keys(c) >= c.times.len();
            ensure!(tracks.channels.iter().all(sound), "a broken clip {}", c.name);
            clips.push(Clip { name: c.name.clone(), ticks: c.ticks.max(1.), loops: c.loops, sounds: sounds.remove(&c.name).unwrap_or_default(), tracks });
        }
        let raw = entry.moves.iter().map(|m| RawMove::deserialize(m).with_context(|| format!("a move {m}")));
        Self::new(model, clips, raw.collect::<Result<Vec<_>>>()?, entry.hurt.clone(), entry.defence)
    }

    fn new(model: ModelData, clips: Vec<Clip>, raw: Vec<RawMove>, hurt: Hurt, defence: i32) -> Result<Self> {
        ensure!(!clips.is_empty() && model.nodes.len() > BONES + 14, "a model without a fighter's skeleton");
        let names = clips.iter().enumerate().map(|(i, c)| (c.name.clone(), i)).collect();
        let mut kit = Self { model, clips, names, moves: vec![], team: None, hurt, defence };
        ensure!(kit.names.contains_key("own_001"), "a fighter that cannot stand");
        let last = kit.model.nodes.len() - BONES;
        ensure!(kit.hurt.bones.iter().all(|&b| b < last), "a bone that is not there");
        let mut found = vec![];
        for r in raw {
            if let Some(m) = kit.read(&r)? {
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
            let list = r.cancels.iter().filter_map(|c| kit.cancel(c, &found, kit.moves[i].ticks)).collect();
            kit.moves[i].cancels = list;
        }
        Ok(kit)
    }

    fn cancel(&self, c: &RawCancel, all: &[RawMove], end: f32) -> Option<Cancel> {
        let at = match &c.at {
            serde_json::Value::Array(l) => {
                let tick = |i: usize| l.get(i).and_then(serde_json::Value::as_f64).map(|t| t as f32);
                [tick(0)?, tick(1).unwrap_or(f32::MAX)]
            }
            _ => [end - 1., f32::MAX],
        };
        let to = if matches!(c.command.as_str(), "8" | "") && c.clip.as_deref() == Some("own_002") {
            To::Chase { auto: c.command.is_empty() }
        } else {
            let same = |r: &&RawMove| r.command == c.command && r.clip == c.clip && r.kind != "guard cancel";
            let r = all.iter().find(same)?;
            To::Move(all.iter().position(|o| std::ptr::eq(o, r))?)
        };
        Some(Cancel { to, at })
    }

    /// None: a step, a jump or a turn, which the fight does itself, or a move from the back.
    fn read(&self, r: &RawMove) -> Result<Option<Move>> {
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
        let mut clips = vec![(first, r.start)];
        clips.extend(r.then.iter().filter_map(|t| Some((*self.names.get(&t.clip)?, t.start))));
        let ticks: f32 = clips.iter().map(|&(c, from)| (self.clips[c].ticks - from).max(1.)).sum();
        let named = |name: &Option<String>| name.as_ref().and_then(|n| self.names.get(n)).copied();
        let throw = r.throw.as_ref().and_then(|t| {
            let (clip, victim) = (named(&t.clip)?, named(&t.victim)?);
            let mut damage = t.damage.clone();
            if damage.is_empty() {
                // (one whose damage is in the program's code)
                damage.push((self.clips[clip].ticks * 0.6, 20));
            }
            Some(Throw { clip, victim, damage })
        });
        let catch = r.cancels.iter().filter(|c| c.command.is_empty()).find_map(|c| c.at.get(0)?.as_f64()).unwrap_or(0.);
        let mut m = Move {
            name: r.command.clone(),
            from: ["standing", "crouching", "airborne"].map(|s| r.from.iter().any(|f| f == s)),
            running: r.conditions & 0x80_0000 != 0,
            levels: r.levels,
            blend: r.blend,
            ticks,
            hit: r.hit.clone(),
            shot: None,
            throw,
            catch: catch as f32,
            cancels: vec![],
            clips,
            kind,
            command,
        };
        ensure!(m.hit.iter().flat_map(|h| &h.areas).all(|a| a.bone < 15), "a bone that is not there");
        match (kind, m.hit.is_some(), m.throw.is_some()) {
            (Kind::Throw, _, false) => return Ok(None),
            (Kind::Special | Kind::Counter, false, false) => self.guess(&mut m),
            (Kind::Attack, false, _) => return Ok(None),
            _ => {}
        }
        Ok(Some(m))
    }

    /// The blow of a special move whose own code makes it. shortcut: a shot for the motions that end ahead, else the
    /// hands and feet strike, both with made-up numbers; read them from the program's code when that is decoded.
    fn guess(&self, m: &mut Move) {
        if m.command.motion.starts_with(&[2, 3]) {
            let reach = |&(tick, ref at): &(f32, (usize, f32))| {
                let pose = self.nodes(&self.pose(at.0, at.1));
                let z = |bone: usize| pose[BONES + bone].w_axis.z;
                (tick, z(LIMBS[0]).max(z(LIMBS[1])))
            };
            let ticks: Vec<_> = (0..m.ticks as usize).map(|t| (t as f32, m.at(t as f32, self))).collect();
            let far = ticks.iter().rev().map(reach).max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0., |b| b.0);
            m.shot = Some(Shot { tick: far.clamp(8., (m.ticks - 1.).max(8.)), strong: m.levels > 0 });
        } else {
            let area = |bone| Area { bone, radius: 260., up: 260., down: 260. };
            m.hit = Some(Hit {
                from: (m.ticks * 0.2).max(6.),
                ticks: m.ticks * 0.45,
                damage: if m.levels > 0 { 30 } else { 14 },
                guard: Guard::Any,
                areas: LIMBS.map(area).to_vec(),
                reaction: 2,
                push: 40.,
                lift: 0.,
                angle: 224.,
                height: 65,
                sound: 2,
                gauge: 132,
                hits: 1,
                interval: 0.,
            });
        }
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

impl Move {
    /// The clip at a tick of the move, and the clip's tick.
    pub fn at(&self, tick: f32, kit: &Kit) -> (usize, f32) {
        let mut left = tick;
        let mut at = (0, 0.);
        for &(clip, from) in &self.clips {
            let length = (kit.clips[clip].ticks - from).max(1.);
            at = (clip, from + left.min(length));
            if left < length {
                break;
            }
            left -= length;
        }
        at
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
                "kind": "special", "conditions": 3}),
            attack("LP", "standing", hit("any", 1)),
            attack("LK", "crouching", hit("crouching", 1)),
            attack("HP", "standing", hit("standing", 2)),
        ];
        let moves = moves.iter().map(|m| RawMove::deserialize(m).unwrap()).collect();
        let hurt = Hurt { bones: vec![0], radius: 300., up: 300., down: 300. };
        Kit::new(model, clips, moves, hurt, 4).unwrap()
    }
}
