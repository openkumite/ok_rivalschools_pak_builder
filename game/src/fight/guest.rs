//! A fighter of this game in a match with those of others. The one they face is known here only by what a `View` says
//! of them, which the second fighter of the fight, a shadow on the same skeleton, stands for.
use super::*;
use crate::data::{Catalog, Pick, Swung, TRAVEL};
use anyhow::Result;
use glam::Quat;
use kumite_assets::console::formats::gltf_model::rest_globals;
use ok_pak_common::{
    input::Pad,
    rig::{Joint, Rig},
    versus::{Attack, Contact, Grab, Impulse, Level, Phase as Stage, Sweep, View},
};
use std::collections::HashMap;

/// Who helps each fighter: one of the same school, or a friend, whose help is an attack.
const PARTNERS: [usize; 20] = [1, 0, 1, 5, 3, 3, 8, 6, 6, 11, 9, 9, 14, 12, 15, 14, 18, 1, 9, 0];
const HEAD: usize = BONES + 1;
/// A body as balls: from one bone to another, how far on, and how large.
const BALLS: [(usize, usize, f32, f32); 17] = [
    (0, 1, 0.25, 0.16),
    (0, 1, 0.75, 0.17),
    (8, 8, 0., 0.16),
    (9, 10, 0.5, 0.11),
    (12, 13, 0.5, 0.11),
    (10, 11, 0.5, 0.09),
    (13, 14, 0.5, 0.09),
    (11, 11, 0., 0.08),
    (14, 14, 0., 0.08),
    (2, 3, 0.5, 0.08),
    (5, 6, 0.5, 0.08),
    (3, 4, 0.5, 0.07),
    (6, 7, 0.5, 0.07),
    (4, 4, 0., 0.07),
    (7, 7, 0., 0.07),
    (1, 1, 0., 0.12),
    (1, 1, 0.1, 0.12),
];
/// This game measures blows against balls of 0.3 m about the bones; the bodies of others are thinner by about this.
const THINNER: f32 = 0.15;
/// How long hands that caught somebody wait for them, in ticks.
const PATIENCE: u8 = 24;
/// The defence of most fighters, in 32nds: what a guest's blows are measured by.
const DEFENCE: i32 = 4;

/// A file of the pack to hear, and how loud.
pub type Call = (String, f32);

struct Data {
    rig: Rig,
    voices: HashMap<u16, String>,
    common: HashMap<u16, String>,
    /// The head and all that is on it.
    head: Vec<usize>,
    /// A move that is guarded standing, and one that is guarded crouching: what the shadow does.
    blows: [usize; 2],
}

#[derive(Clone)]
pub struct Guest {
    data: Arc<Data>,
    /// The guest, and the shadow of whom they face.
    fight: Fight,
    health: i32,
    floor: f32,
    cpu: bool,
    /// Ticks until the next blow is no more of the same combo.
    chain: u32,
    wants: Option<(Ask, u8)>,
    /// The blow that answers one they waited for, and how long it still can.
    answer: Option<(usize, u8)>,
    /// Who was in the hands had so much; none: nobody is.
    pair: Option<i32>,
    /// Every node as it is shown: of the guest, of the shadow while they throw it, and of the partner who helps.
    shown: [Vec<Mat4>; 3],
    swung: Vec<(Swung, Option<usize>)>,
    /// How far the head is turned to the other, to the side and up.
    gaze: Vec2,
    calls: Vec<Call>,
}

/// What is out: which of the move's blows, or which thing thrown.
#[derive(Clone, Copy)]
enum Out {
    Limb(usize),
    Bolt(usize),
}

/// Upright, with the arms down as the model has them.
fn rig(kit: &Kit) -> Rig {
    use Joint::*;
    const KINDS: [Joint; 15] = [Chest, Head, ArmL, ElbowL, HandL, ArmR, ElbowR, HandR, Hips, ThighL, KneeL, FootL, ThighR, KneeR, FootR];
    let nodes = &kit.model.nodes;
    let rest = rest_globals(nodes);
    // (the hips are at 0 there)
    let up = Mat4::from_translation(Vec3::Y * (0.08 - rest[BONES + 11].w_axis.y));
    let kinds = (0..nodes.len()).map(|n| n.checked_sub(BONES).and_then(|n| KINDS.get(n)).copied());
    Rig::new(rest.iter().map(|m| up * *m).collect(), nodes.iter().map(|n| n.parent).collect(), kinds.collect(), 1., None)
}
fn flat_of(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}
/// Life in this game's points of what is left of 10000.
fn points(health: i32) -> i32 {
    (health.max(0) * LIFE + 9999) / 10000
}

impl Guest {
    /// `read` gives a file of the pack. `id` is one of [`crate::data::COUNT`].
    pub fn load(c: &Catalog, id: usize, costume: usize, read: &dyn Fn(&str) -> Result<Vec<u8>>) -> Result<Self> {
        let kit = |id: usize, costume: usize| {
            let (entry, costume) = c.model(Pick { id, costume, partner: 0 });
            Ok::<_, anyhow::Error>((Arc::new(Kit::read(read(&entry.file)?, entry, costume)?), entry.voice.clone()))
        };
        let (me, voice) = kit(id, costume)?;
        let partner = kit(PARTNERS[id], 0)?.0;
        let bank = |name: &str| c.sounds.iter().find(|b| b.bank == name).map(|b| b.files()).unwrap_or_default();
        let blow = |low: bool| {
            let is = |m: &Move| !m.blows.is_empty() && m.blows.iter().all(|b| (b.hit.guard == Guard::Crouching) == low);
            me.moves.iter().position(is).unwrap_or(0)
        };
        let under = |n: usize| std::iter::successors(Some(n), |n| me.model.nodes[*n].parent).any(|n| n == HEAD);
        let data = Data { rig: rig(&me), voices: bank(&voice), common: bank("common"), head: (0..me.model.nodes.len()).filter(|n| under(*n)).collect(), blows: [blow(false), blow(true)] };
        let mut fight = Fight::new(Mode::Versus, 5, 1, [[me.clone(), partner.clone()], [me.clone(), partner]]);
        fight.alone = true;
        let mut guest = Self {
            data: Arc::new(data),
            fight,
            health: 10000,
            floor: 0.,
            cpu: false,
            chain: 0,
            wants: None,
            answer: None,
            pair: None,
            shown: Default::default(),
            swung: me.swung(),
            gaze: Vec2::ZERO,
            calls: vec![],
        };
        guest.reset(Vec3::ZERO, Vec3::X);
        Ok(guest)
    }

    pub fn rig(&self) -> Rig {
        self.data.rig.clone()
    }
    fn me(&self) -> &Fighter {
        &self.fight.fighters[0]
    }
    /// The fighter, and the partner who may help.
    pub fn kits(&self) -> [&Arc<Kit>; 2] {
        [&self.me().kit, &self.me().partner]
    }
    /// The nodes of each of [`Self::kits`] whose own part is not shown now: extra models that are not worn, and what
    /// those that are stand for.
    pub fn hidden(&self) -> [Vec<usize>; 2] {
        let worn = [self.me().models(), self.me().helper.as_ref().map_or(&[], Helper::models)];
        let mut kits = self.kits().into_iter();
        worn.map(|worn| kits.next().map_or(vec![], |k| k.hidden(worn)))
    }
    pub fn position(&self) -> Vec3 {
        self.stands(0)
    }
    /// A throw's clips carry both along, and the camera and the walls follow.
    fn stands(&self, i: usize) -> Vec3 {
        let f = &self.fight.fighters[i];
        let at = if matches!(f.act, Act::Throw(_) | Act::Team | Act::Held) { f.carried("own_001") } else { f.pos };
        at + Vec3::Y * self.floor
    }
    pub fn motion(&self) -> String {
        format!("rivalschools_{}", self.me().of.clips[self.me().clip].name)
    }
    pub fn checksum(&self) -> u64 {
        let f = &self.fight;
        let places = f.fighters.iter().flat_map(|f| [f.pos.x, f.pos.y, f.pos.z, f.tick, f.clock]);
        let bolts = f.bolts.iter().flat_map(|b| [b.at.x, b.at.y, b.at.z]);
        let own = [self.health as u32, f.seed, f.fighters[0].gauge as u32, f.fighters[0].clip as u32];
        let all = places.chain(bolts).map(f32::to_bits).chain(own);
        all.fold(0xcbf2_9ce4_8422_2325, |h, n| (h ^ u64::from(n)).wrapping_mul(0x100_0000_01b3))
    }
    pub fn set_cpu(&mut self, on: bool) {
        if on && !self.cpu {
            // two of them in one match do not think alike
            self.fight.seed = 9029 ^ (self.me().pos.x * 1000.) as i32 as u32 | 1;
        }
        self.cpu = on;
    }
    /// They stand and may do as they please.
    pub fn free(&self) -> bool {
        self.health > 0 && self.me().free()
    }
    pub fn shift(&mut self, d: Vec3) {
        let by = d.with_y(0.);
        for f in &mut self.fight.fighters {
            f.pos += by;
            f.helper.iter_mut().for_each(|h| h.pos += by);
        }
        self.fight.bolts.iter_mut().for_each(|b| b.at += by);
        self.fight.sparks.iter_mut().for_each(|s| s.at += by);
        self.shown.iter_mut().flatten().for_each(|m| m.w_axis += d.extend(0.));
        self.floor += d.y;
    }
    pub fn set_floor(&mut self, y: f32) {
        self.shift(Vec3::Y * (y - self.floor));
    }

    pub fn pose(&mut self, at: Vec3, forward: Vec3) {
        let face = flat_of(forward).normalize_or(Vec2::X);
        for (i, f) in self.fight.fighters.iter_mut().enumerate() {
            let new = Fighter::new(f.kit.clone(), f.partner.clone(), i);
            let face = if i == 0 { face } else { -face };
            *f = Fighter { life: f.life, gauge: f.gauge, pos: at.with_y(0.) + flat(face) * -2. * i as f32, face, ..new };
        }
        let f = &mut self.fight;
        f.bolts.clear();
        f.sparks.clear();
        f.cues.clear();
        (f.asks, f.plans, f.stop) = (None, Default::default(), 0);
        self.floor = at.y;
        (self.chain, self.wants, self.answer, self.pair, self.gaze) = (0, None, None, None, Vec2::ZERO);
        self.swung = self.me().kit.swung();
        self.calls.clear();
        self.settle(None);
    }
    /// How long it takes, in ticks.
    pub fn win(&mut self, at: Vec3, forward: Vec3) -> u32 {
        self.pose(at, forward);
        let f = &mut self.fight.fighters[0];
        f.play("own_005", 1., 0.);
        f.act(Act::Pose);
        let long = f.of.clips[f.clip].ticks;
        self.settle(None);
        long as u32 + 60
    }
    pub fn reset(&mut self, at: Vec3, other: Vec3) {
        self.health = 10000;
        for f in &mut self.fight.fighters {
            (f.life, f.gauge) = (LIFE, START_LEVELS * 100);
        }
        self.pose(at, other - at);
    }

    /// Takes the picture of this tick. `foe`: the other's head.
    fn settle(&mut self, foe: Option<Vec3>) {
        let up = Vec3::Y * self.floor;
        for i in 0..2 {
            if i == 1 && self.pair.is_none() {
                self.shown[1].clear();
                continue;
            }
            let f = &self.fight.fighters[i];
            let at = place(f.pos + up, f.face);
            let mut pose = f.pose.clone();
            if i == 0 {
                f.kit.swing(&mut self.swung, at, &mut pose, 1);
            }
            self.shown[i] = f.kit.nodes(&pose).iter().map(|m| at * *m).collect();
        }
        let f = &self.fight.fighters[0];
        self.shown[2] = f.helper.as_ref().map_or(vec![], |h| {
            let at = place(h.pos + up, h.face);
            h.kit.nodes(&h.pose).iter().map(|m| at * *m).collect()
        });
        let now = &mut self.shown[0];
        let head = now[HEAD].w_axis.truncate();
        let wish = foe.filter(|_| f.free() && f.act != Act::Run).map_or(Vec2::ZERO, |foe| {
            let way = foe - Vec3::Y * 0.1 - head;
            let side = -f.face.perp_dot(flat_of(way)).atan2(flat_of(way).dot(f.face));
            Vec2::new(side.clamp(-0.7, 0.7), way.y.atan2(flat_of(way).length().max(0.3)).clamp(-0.45, 0.45))
        });
        self.gaze += (wish - self.gaze) * 0.15;
        let across = flat(f.face).cross(Vec3::Y);
        let turn = Quat::from_rotation_y(self.gaze.x) * Quat::from_axis_angle(across, self.gaze.y);
        let turn = Mat4::from_translation(head) * Mat4::from_quat(turn) * Mat4::from_translation(-head);
        self.data.head.iter().for_each(|n| now[*n] = turn * now[*n]);
    }
    pub fn matrices(&self) -> Vec<Mat4> {
        self.shown[0].clone()
    }
    pub fn partner_pose(&self) -> Vec<Mat4> {
        self.shown[1].clone()
    }
    /// The nodes of the partner while they help.
    pub fn helper(&self) -> Option<&[Mat4]> {
        Some(&self.shown[2][..]).filter(|h| !h.is_empty())
    }
    fn head(&self, i: usize) -> Option<Vec3> {
        self.shown[i].get(HEAD).map(|m| m.transform_point3(Vec3::Y * 0.1))
    }
    /// The sparks and the things thrown, in the match's place.
    pub fn lights(&self) -> Vec<Glow> {
        let up = Vec3::Y * self.floor;
        self.fight.lights().into_iter().map(|l| Glow { at: l.at + up, ..l }).collect()
    }

    /// Makes no sound, for whoever does not step now.
    pub fn hush(&mut self) {
        self.calls.clear();
    }
    pub fn calls(&self) -> &[Call] {
        &self.calls
    }
    fn hear(&mut self) {
        let data = Arc::clone(&self.data);
        // (the other one has a voice of its own)
        self.calls.extend(self.fight.cues.drain(..).filter_map(|c| match c {
            Cue::Common(n) => Some((data.common.get(&n)?.clone(), 0.5)),
            Cue::Own(0, n) => Some((data.voices.get(&n)?.clone(), 0.55)),
            Cue::Own(..) => None,
        }));
    }

    /// The shadow is where the other is, and about does what the other does.
    fn mirror(&mut self, other: &View) {
        let low = other.windup.as_ref().map(|w| w.0.level).or(other.attack.as_ref().map(|a| a.level)) == Some(Level::Low);
        let s = &mut self.fight.fighters[1];
        let act = match () {
            _ if other.down => Act::Lie,
            _ if other.invulnerable => Act::Rise,
            _ if other.attacking => Act::Attack(self.data.blows[usize::from(low)]),
            // (whom a blow sent up is followed there)
            _ if other.air && s.act == Act::Fall => Act::Fall,
            _ if other.air => Act::Jump,
            _ if other.guard => Act::Guard,
            _ => Act::Stand,
        };
        s.act = act;
        (s.air, s.crouch, s.touched) = (other.air, other.crouch, false);
        s.pos = other.position - Vec3::Y * self.floor;
        s.face = flat_of(other.forward).normalize_or(Vec2::NEG_X);
        s.life = points(other.health).max(1);
    }

    pub fn step(&mut self, pad: Pad, other: &View, axis: Vec3, phase: Stage) {
        self.calls.clear();
        self.pair = None;
        self.mirror(other);
        self.chain = self.chain.saturating_sub(1);
        if self.chain == 0 {
            (self.fight.fighters[1].combo, self.fight.fighters[1].taken) = (0, 0);
        }
        self.wants = self.wants.filter(|w| w.1 > 0).map(|w| (w.0, w.1 - 1));
        self.answer = self.answer.filter(|a| a.1 > 0).map(|a| (a.0, a.1 - 1));
        let fights = phase == Stage::Fight && self.health > 0;
        let f = &mut self.fight;
        f.cues.clear();
        f.ticks += 1;
        f.phase = if fights { Phase::Play } else { Phase::Intro };
        f.right = flat_of(axis).normalize_or(Vec2::X);
        f.sparks.iter_mut().for_each(|s| s.age += 1);
        f.sparks.retain(|s| s.age < 16);
        f.fighters[0].life = points(self.health);
        f.plans[0].start = None;
        let (dir, bits) = match () {
            _ if !fights => (5, 0),
            _ if self.cpu => {
                f.think(0);
                (f.plans[0].dir, 0)
            }
            _ => {
                let ways = [(pad.up, button::UP), (pad.down, button::DOWN), (pad.left, button::LEFT), (pad.right, button::RIGHT)];
                let bits = ways.iter().fold(u16::from(pad.buttons & 15), |all, (on, bit)| if *on { all | bit } else { all });
                (direction(bits, f.fighters[0].face.dot(f.right) >= 0.), bits)
            }
        };
        f.fighters[0].presses.push(dir, (bits & 15) as u8);
        f.held[0] = bits;
        let from = f.fighters[0].pos;
        f.decide(0);
        self.goes_on(0);
        self.stops(from);
        if let Some(ask) = self.fight.asks.take() {
            self.wants.get_or_insert((ask, PATIENCE));
        }
        self.fight.bolts.retain_mut(Bolt::goes_on);
        self.hear();
        self.settle(Some(other.head.unwrap_or(other.position + Vec3::Y * 1.6)));
    }
    /// Nobody runs through the other one, however fast, nor round them: they stay where they came to.
    fn stops(&mut self, from: Vec3) {
        let [a, b] = &mut self.fight.fighters;
        let (was, step) = (flat_of(b.pos - from), flat_of(a.pos - from));
        let nearest = (was - step * (was.dot(step) / step.length_squared().max(1e-9)).clamp(0., 1.)).length();
        if nearest < 0.5 && nearest < was.length() - 1e-4 && (a.pos.y - b.pos.y).abs() < 0.576 && b.act != Act::Lie {
            (a.pos.x, a.pos.z) = (from.x, from.z);
        }
    }
    /// The clip of one of the two goes on, over the floor.
    fn goes_on(&mut self, i: usize) {
        let f = &mut self.fight;
        let sounds = f.fighters[i].advance();
        f.cues.extend(sounds.iter().map(|&n| if n < 32 { Cue::Common(n) } else { Cue::Own(i, n - 32) }));
        f.touch_ground(i);
        f.fighters[i].set_pose();
    }

    fn balls(&self) -> impl Iterator<Item = Sweep> + '_ {
        BALLS.iter().map(|&(a, b, on, radius)| {
            let at = |n: usize| self.shown[0][BONES + n];
            // (the head is over its bone)
            let from = if a == 1 { at(a).transform_point3(Vec3::Y * (0.05 + on)) } else { at(a).w_axis.truncate() };
            let at = if a == b { from } else { from.lerp(at(b).w_axis.truncate(), on) };
            Sweep { from: at, to: at, radius }
        })
    }
    /// What others bump into: a column, thinner when they strike, which nobody slides under ([`Fight::apart`]).
    pub fn body(&self) -> Vec<Sweep> {
        let f = self.me();
        let radius = match f.act {
            Act::Lie | Act::Bounce | Act::Fall => return vec![],
            Act::Attack(n) if !f.kit.moves[n].blows.is_empty() => 0.24,
            _ => 0.384,
        };
        let at = |y: f32| self.position() + Vec3::Y * y;
        let tall: &[f32] = if f.crouch { &[0.4, 0.7] } else { &[0.4, 0.8, 1.2] };
        tall.iter().map(|&y| Sweep { from: at(y), to: at(y), radius }).collect()
    }

    /// The blow that is out, and where: of several the one that is nearest to the other.
    fn out(&self) -> Option<(Out, &Blow, Vec<Sweep>)> {
        let f = self.me();
        let up = Vec3::Y * self.floor;
        // (as tall as it says, over the one tick)
        let ball = |(at, a): (Vec3, &Area)| {
            let taller = |y: f32| Vec3::Y * ((y - a.radius) / 1000.).max(0.);
            Sweep { from: at + up + taller(a.up), to: at + up - taller(a.down), radius: a.radius / 1000. + SLACK + THINNER }
        };
        let foe = &self.fight.fighters[1];
        if let (Some((k, _)), Act::Attack(n)) = (self.answer, f.act) {
            // whoever struck them is in reach
            let at = foe.pos + up + Vec3::Y * 1.1;
            return Some((Out::Limb(k), f.kit.moves[n].blows.get(k)?, vec![Sweep { from: at, to: at, radius: 0.5 }]));
        }
        let m = match f.act {
            Act::Attack(n) => Some(&f.kit.moves[n]),
            Act::Call => f.partner.team.as_ref(),
            _ => None,
        };
        let bones = f.bones();
        let limbs = m.iter().flat_map(|m| m.blows.iter().enumerate().rev()).filter(|(n, b)| self.wants.is_none() && strikes(b, f.struck.get(*n), f.clock));
        let limbs = limbs.map(|(n, b)| (Out::Limb(n), b, f.places(b, &bones).into_iter().map(ball).collect::<Vec<_>>()));
        let bolts = self.fight.bolts.iter().enumerate().filter_map(|(k, t)| {
            let (_, b) = t.blow()?;
            let sweep = |a: &Area| Sweep { from: t.at - t.way + up, ..ball((t.at, a)) };
            Some((Out::Bolt(k), b, b.hit.areas.iter().map(sweep).collect()))
        });
        let gap = |o: &[Sweep]| o.iter().map(|s| flat_of(s.to - foe.pos).length() - s.radius).fold(f32::MAX, f32::min);
        limbs.chain(bolts).min_by(|a, b| gap(&a.2).total_cmp(&gap(&b.2)))
    }
    /// What this blow does, by this game's own reactions ([`Fight::react`]).
    fn strike(&self, hit: &Hit, volumes: Vec<Sweep>) -> Attack {
        let combo = usize::from(self.fight.fighters[1].combo).min(SCALE.len() - 1);
        let own = (hit.damage * 52 / 32 - hit.damage * (SCALE[combo] + DEFENCE) / 32).max(i32::from(hit.damage > 0));
        let damage = own * 10000 / LIFE;
        let falls = !matches!(hit.reaction, 1 | 21 | 22 | 25);
        let angle = Vec2::from_angle(hit.angle * TURN);
        let speed = hit.push * 0.0039375;
        let up = match hit.reaction {
            3 => 0.048,
            7 => 0.144,
            8 | 16 => 0.032,
            14 => 0.064,
            15 => 0.104,
            _ => (angle.y * speed).abs(),
        };
        // (a slide goes three and a half times as far as in its first tick)
        let slide = |speed: f32| Impulse { speed, travel: speed * 3.5 };
        let struck = if falls { Impulse { speed: angle.x.abs() * speed, travel: angle.x.abs() * speed * 2. * up.max(0.05) / FALL } } else { slide(hit.push * 0.00525) };
        let guard = slide((f32::from(hit.height >> 4) * 0.075 + hit.push * 0.00375) * 0.5);
        let stun = if hit.reaction == 22 { 59 } else { self.fight.stuns(0) as u32 };
        let areas = hit.areas.iter().fold(0, |all, a| all | 1 << a.bone);
        Attack {
            name: self.motion(),
            level: match hit.guard {
                Guard::Standing => Level::Mid,
                Guard::Crouching => Level::Low,
                Guard::Any | Guard::None => Level::SpecialLow,
            },
            damage,
            native_damage: own,
            impulses: Some([struck, struck, guard]),
            turn: None,
            limb: hit.areas.first().map_or(0, |a| a.bone as u32),
            kick: Some(areas & 0x7e00 != 0),
            stun,
            knockdown: falls,
            counter_knockdown: falls,
            // over hips at 0.95 m
            rise: falls.then_some((up * up / (2. * FALL) / 0.95).min(2.2)),
            counter_stun: stun,
            guard_stun: 22,
            counter_damage: damage,
            unblockable: hit.guard == Guard::None,
            volumes,
        }
    }

    pub fn view(&self) -> View {
        let f = self.me();
        let out = self.out();
        let next = match f.act {
            Act::Attack(n) => f.kit.moves[n].blows.iter().filter(|b| b.at > f.clock && !b.answers).min_by(|a, b| a.at.total_cmp(&b.at)),
            _ => None,
        };
        let able = matches!(f.act, Act::Stand | Act::Guard | Act::Land);
        View {
            position: self.position(),
            forward: flat(f.face),
            health: self.health,
            crouch: f.crouch && !f.air,
            guard: able && matches!(f.presses.dir(), 1 | 4),
            down: self.health == 0 || f.act == Act::Lie,
            air: f.air,
            attacking: matches!(f.act, Act::Attack(_) | Act::Call),
            invulnerable: f.act != Act::Lie && f.safe(),
            head: self.head(0),
            hurt: self.balls().collect(),
            attack: out.map(|(_, b, volumes)| self.strike(&b.hit, volumes)),
            windup: next.map(|b| (self.strike(&b.hit, vec![]), (b.at - f.clock) as u32)),
        }
    }

    pub fn connected(&mut self, h: &Contact) {
        let Some((out, blow, _)) = self.out() else { return };
        let hit = blow.hit.clone();
        let at = h.point - Vec3::Y * self.floor;
        self.answer = None;
        match out {
            Out::Limb(k) => self.fight.land_as(0, &hit, at, Some(k), h.blocked),
            Out::Bolt(k) => {
                self.fight.land_as(0, &hit, at, None, h.blocked);
                let b = &mut self.fight.bolts[k];
                if let Some((n, _)) = b.blow() {
                    b.struck[n] = (b.struck[n].0 - 1, b.clock + hit.interval.clamp(6., 12.));
                    if b.struck[n].0 == 0 {
                        self.fight.bolts.remove(k);
                    }
                }
            }
        }
        if !h.blocked {
            self.chain = h.attack.stun + 12;
        }
        if let Some(ask) = self.fight.asks.take() {
            self.wants = Some((ask, PATIENCE));
        }
        self.hear();
    }

    pub fn hit(&mut self, h: &Contact, source: &View) {
        let f = &mut self.fight.fighters[0];
        if let Act::Attack(n) = f.act {
            // struck while they waited for that: they strike back
            let waits = |(k, b): &(usize, &Blow)| b.answers && (b.at..b.at + b.ticks).contains(&f.clock) && f.struck[*k].0 > 0;
            if let Some((k, _)) = f.kit.moves[n].blows.iter().enumerate().find(waits) {
                self.answer = Some((k, 3));
                return;
            }
        }
        if !h.blocked {
            self.health = (self.health - h.attack.damage).max(0);
        }
        f.life = points(self.health);
        f.gain(if h.blocked { 1 } else { 10 });
        if f.act == Act::Lie && self.health > 0 {
            return;
        }
        (self.wants, self.answer) = (None, None);
        f.helper = None;
        let way = flat_of(f.pos - source.position).normalize_or(-f.face);
        let which = if h.blocked { 2 } else { usize::from(h.counter) };
        let travel = h.attack.impulses.map_or(0.25, |i| i[which].travel).clamp(0., 2.5);
        let falls = h.attack.knockdown || h.counter && h.attack.counter_knockdown;
        let blow = Hit {
            from: 0.,
            ticks: 1.,
            damage: 0,
            guard: Guard::Any,
            areas: vec![],
            reaction: if falls { 2 } else { 1 },
            push: 10.,
            lift: 0.,
            angle: 224.,
            height: match h.attack.level {
                Level::High => 0,
                Level::Mid => 1,
                Level::Low | Level::SpecialLow | Level::Ground => 2,
            },
            sound: 0,
            gauge: 0,
            hits: 1,
            interval: 0.,
        };
        let slide = (flat(way) * travel / 3.5, 6.);
        if h.blocked {
            self.fight.guarded(0, &blow, way, false);
            let f = &mut self.fight.fighters[0];
            (f.slide, f.left) = (slide, (h.attack.guard_stun as f32).clamp(6., 40.));
        } else {
            self.fight.cues.push(Cue::Own(0, if h.attack.damage >= 500 { 2 } else { 1 }));
            self.fight.react(0, &blow, way, (h.attack.stun as f32).clamp(5., 60.), false);
            let f = &mut self.fight.fighters[0];
            if f.act == Act::Fall {
                let up = h.attack.rise.map_or(0.064, |r| (2. * FALL * r * 0.95).max(0.).sqrt()).clamp(0.045, 0.16);
                f.vel = flat(way) * (travel * FALL / (2. * up)).min(0.09) + Vec3::Y * up;
            } else {
                f.slide = slide;
            }
        }
        self.hear();
    }

    /// Goes on by themselves, after another game had them.
    pub fn release(&mut self, v: &View) {
        self.health = v.health;
        self.fight.fighters[0].life = points(v.health);
        self.pose(v.position, v.forward);
        if v.health <= 0 || v.down {
            let f = &mut self.fight.fighters[0];
            f.play("common_020", 1., 0.);
            f.tick = f.of.clips[f.clip].ticks;
            f.act(Act::Lie);
            f.left = 10.;
            f.set_pose();
            self.settle(None);
        }
    }

    pub fn grab(&self, other: &View) -> Option<Grab> {
        let (ask, _) = self.wants?;
        let at = other.hurt.first()?.to;
        let near = flat_of(self.position() - other.position).length() < if ask == Ask::Team { 2.2 } else { 1.8 };
        near.then(|| Grab {
            name: format!("rivalschools_{ask:?}"),
            // who was hit first, or crouches before the hands, is caught in any stance
            low: other.crouch,
            volumes: vec![Sweep { from: at, to: at, radius: 0.3 }],
        })
    }
    pub fn begin_grab(&mut self, other: &View) {
        let Some((ask, _)) = self.wants.take() else { return };
        self.calls.clear();
        self.mirror(other);
        self.pair = Some(other.health);
        let f = &mut self.fight;
        // what this throw takes is counted from here
        f.fighters[1].life = LIFE;
        f.alone = false;
        match ask {
            Ask::Throw(n, gap) => f.catch(0, n, gap),
            Ask::Team => f.team(0, true),
        }
        f.alone = true;
        f.phase = Phase::Intro;
        self.hear();
        self.settle(None);
    }
    /// `escape`: the other presses what breaks a throw, which nothing does in this game. True when it is over.
    pub fn step_grab(&mut self, _escape: bool) -> bool {
        self.calls.clear();
        let f = &mut self.fight;
        f.ticks += 1;
        f.sparks.iter_mut().for_each(|s| s.age += 1);
        f.sparks.retain(|s| s.age < 16);
        f.fighters[0].presses.push(5, 0);
        for i in 0..2 {
            self.fight.decide(i);
            self.goes_on(i);
        }
        self.hear();
        self.settle(None);
        !matches!(self.fight.fighters[1].act, Act::Held | Act::Fall | Act::Bounce)
    }
    pub fn victim(&self) -> View {
        let f = &self.fight.fighters[1];
        let taken = (LIFE - f.life) * 10000 / LIFE;
        View { health: self.pair.map_or(0, |had| (had - taken).max(0)), position: self.stands(1), forward: flat(f.face), down: f.act == Act::Lie, head: self.head(1), ..View::default() }
    }
}

const _: () = assert!(TRAVEL < BONES);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::COUNT;
    use ok_pak_common::versus::{body_overlap, contacts};

    fn step(g: &mut [Guest; 2], pads: [Pad; 2]) {
        let seen = [g[0].view(), g[1].view()];
        let axis = (seen[1].position - seen[0].position).with_y(0.).normalize_or(Vec3::X);
        for i in 0..2 {
            g[i].step(pads[i], &seen[1 - i], axis, Stage::Fight);
        }
        let seen = [g[0].view(), g[1].view()];
        for h in contacts([&seen[0], &seen[1]]) {
            g[h.attacker].connected(&h);
            g[1 - h.attacker].hit(&h, &seen[h.attacker]);
        }
        let by = axis * body_overlap(&g[0].body(), &g[1].body(), axis) / 2.;
        g[0].shift(-by);
        g[1].shift(by);
    }
    fn place(g: &mut [Guest; 2], apart: f32) {
        let at = [Vec3::X * -apart / 2., Vec3::X * apart / 2.];
        (0..2).for_each(|i| g[i].reset(at[i], at[1 - i]));
        g[0].fight.fighters[0].gauge = LEVELS * 100;
        step(g, [pad(0); 2]);
    }
    fn pad(buttons: u8) -> Pad {
        Pad { buttons, ..Pad::default() }
    }
    /// If one has the other in reach: a throw to its end, and how it left the other.
    fn throws(g: &mut [Guest; 2], who: &str) -> Option<View> {
        let other = g[1].view();
        g[0].grab(&other).filter(|x| x.touches(&other))?;
        g[0].begin_grab(&other);
        let long = (0..900).find(|_| {
            let over = g[0].step_grab(false);
            assert!(g[0].partner_pose().iter().chain(&g[0].matrices()).all(|m| m.is_finite()), "{who}");
            over
        });
        assert!(long.is_some(), "{who}: a throw without an end");
        let v = g[0].victim();
        g[1].release(&v);
        Some(v)
    }

    /// `RIVALSCHOOLS_ASSETS`: the pack's folder. Everybody stands, strikes, throws, calls the partner, falls and wins.
    #[test]
    fn everybody_fights() {
        let Some(root) = std::env::var_os("RIVALSCHOOLS_ASSETS") else { return };
        let root = &std::path::PathBuf::from(root);
        let c = &Catalog::parse(&std::fs::read(root.join("manifest.json")).unwrap()).unwrap();
        let bad: Vec<String> = std::thread::scope(|s| {
            let all: Vec<_> = (0..COUNT).map(|id| s.spawn(move || fights(root, c, id))).collect();
            all.into_iter().flat_map(|t| t.join().unwrap()).collect()
        });
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
    fn fights(root: &std::path::Path, c: &Catalog, id: usize) -> Vec<String> {
        let mut bad = vec![];
        let who = &c.fighters[id].name;
        let load = |costume| Guest::load(c, id, costume, &|f| Ok(std::fs::read(root.join(f))?)).unwrap_or_else(|e| panic!("{who}: {e:#}"));
        (1..Catalog::costumes(id)).step_by(4).for_each(|n| drop(load(n)));
        let me = load(0);
        let rig = me.rig();
        let bone = |j| rig.bind[rig.slot(j).unwrap()].w_axis.truncate();
        assert!(bone(Joint::HandL).x < -0.1 && bone(Joint::HandR).x > 0.1 && bone(Joint::Head).y > 1.);
        let mut g = [me.clone(), me];
        place(&mut g, 2.4);
        (0..40).for_each(|_| step(&mut g, [pad(0); 2]));
        let feet = [Joint::FootL, Joint::FootR].map(|j| g[0].matrices()[rig.slot(j).unwrap()].w_axis.y);
        if !feet.iter().all(|y| (0. ..0.35).contains(y)) {
            bad.push(format!("{who}: feet at {feet:?}"));
        }
        assert!(g[0].view().forward.x > 0.99 && g[1].view().forward.x < -0.99);
        // each move hurts somebody near or a little farther off, and ends
        let kit = g[0].me().kit.clone();
        for (n, m) in kit.moves.iter().enumerate() {
            let (mut most, mut told) = (0, String::new());
            for (gap, jumps) in [(0.8, 0), (1.3, 0), (2., 0), (3., 0), (1., 1), (0.8, 12)] {
                // (some only reach who is in the air, and some wait for a blow)
                place(&mut g, gap);
                let f = &mut g[0].fight.fighters[0];
                if m.from[2] && !m.from[0] {
                    let high = 0.7 + gap * 0.2;
                    (f.air, f.act, f.pos.y, f.vel, f.gravity) = (true, Act::Jump, high, Vec3::new(0.03, 0.05, 0.), JUMP.1);
                }
                f.crouch = m.from[1] && !m.from[0];
                g[0].fight.start(0, n);
                let waits = m.blows.iter().any(|b| b.answers);
                let mut thrown = false;
                let long = (0..500).find(|t| {
                    if t + 1 == jumps {
                        let o = &mut g[1].fight.fighters[0];
                        (o.act, o.air, o.vel.y, o.gravity, o.pos.y) = (Act::Jump, true, 0.12, JUMP.1, 0.2);
                    }
                    step(&mut g, [pad(0), pad(if waits && t % 8 == 0 { 1 } else { 0 })]);
                    if let Some(v) = throws(&mut g, who) {
                        thrown = true;
                        if !v.down || v.position.distance(g[0].position()) > 9. {
                            bad.push(format!("{who}: {} {n} throws them {:?}", m.name, v.position - g[0].position()));
                        }
                    }
                    g[0].free() && g[0].fight.bolts.is_empty()
                });
                let lost = 10000 - g[1].health;
                told += &format!(" {gap}m:{lost}{}/{}t", if thrown { "T" } else { "" }, long.unwrap_or(999));
                most = most.max(lost);
                if long.is_none() {
                    bad.push(format!("{who}: {} {n} does not end, {}", m.name, g[0].motion()));
                }
            }
            println!("{who} {n} {} {:?} {:?}:{told}", m.name, m.kind, m.from);
            if (most == 0 && m.kind != Kind::Throw || most > 6500) && !(m.kind == Kind::Throw && m.from[2]) {
                bad.push(format!("{who}: {} {n} {:?} takes {most}:{told}", m.name, m.from));
            }
        }
        // guarded blows, a throw and the partner, all with the pad
        for guard in [false, true] {
            place(&mut g, 0.9);
            (0..50).for_each(|t| step(&mut g, [pad(u8::from(t == 2)), Pad { right: guard, ..pad(0) }]));
            if (g[1].health < 10000) == guard {
                bad.push(format!("{who}: a light punch, guarded {guard}: {}", g[1].health));
            }
        }
        for buttons in [3, 5] {
            place(&mut g, 0.8);
            let held = (0..90).find_map(|t| {
                step(&mut g, [pad(if t == 2 { buttons } else { 0 }), pad(0)]);
                throws(&mut g, who)
            });
            if held.as_ref().is_none_or(|v| v.health > 9900 || !v.down) {
                bad.push(format!("{who}: buttons {buttons} hold {held:?}"));
            }
            (0..300).for_each(|_| step(&mut g, [pad(0); 2]));
            assert!(g[0].free() && g[0].helper().is_none() && g[1].free(), "{who} {buttons} {} {}", g[0].motion(), g[1].motion());
        }
        assert!(g[0].win(Vec3::ZERO, Vec3::Z) > 60);
        (0..200).for_each(|_| step(&mut g, [pad(0); 2]));
        // two who play by themselves hit each other
        place(&mut g, 2.4);
        g.iter_mut().for_each(|g| g.set_cpu(true));
        for _ in 0..3600 {
            step(&mut g, [pad(0); 2]);
            throws(&mut g, who);
        }
        println!("{who}: by themselves {} {}", g[0].health, g[1].health);
        if g.iter().all(|g| g.health == 10000) {
            bad.push(format!("{who}: nobody hits by themselves"));
        }
        bad
    }
}
