//! A fight, 60 ticks a second: the original's moves, blows, throws and falls, by its rules where they are known.
//! Lengths are metres. The same presses give the same fight on every computer.
use crate::command::{direction, Presses, HK, HP, LK, LP};
use crate::data::{moved, Area, Blow, Cancel, Guard, Hit, Hurt, Kind, Kit, Move, Next, Pose, Thing, To, BONES, LIMBS};
use glam::{Mat4, Vec2, Vec3};
use kumite_sdk::{button, Input};
pub mod guest;
use std::sync::Arc;

pub const LIFE: i32 = 200;
pub const SECONDS: u32 = 99;
pub const LEVELS: i32 = 9;
/// The rounds that win, and the last one a draw may lead to.
pub const WINS: u8 = 2;
const LAST_ROUND: u8 = 5;
/// The levels a partner's help takes, and the life a partner without an attack gives back.
pub const TEAM_LEVELS: i32 = 2;
/// What both begin a match with.
const START_LEVELS: i32 = 3;
const HEAL: i32 = 50;
/// How far from the middle the arena ends. shortcut: the original's limit is not known; read it from the program.
const EDGE: f32 = 14.;
/// Between a partner and the one it strikes, and from how far a grab reaches.
const HELD: f32 = 0.85;
const GRAB: f32 = 1.15;
const JUMP: (f32, f32) = (0.192, 0.009);
const FALL: f32 = 0.005;
/// How far a bat or a sword goes on from the hand.
const REACH: f32 = 0.4;
/// shortcut: whether the original measures a blow before or after the two are pushed apart is not known; a rising punch from
/// close by misses by this much without it.
const SLACK: f32 = 0.07;
/// How far a tick of a move that follows the other one turns it.
const TURNS: f32 = std::f32::consts::TAU * 230. / 4096.;
/// The part of the damage taken away by the blows before it in a combo, in 32nds, and by a low life (percent).
const SCALE: [i32; 11] = [0, 1, 2, 4, 6, 10, 14, 18, 20, 22, 22];
const GUTS: [(i32, i32); 6] = [(6, 12), (11, 10), (21, 8), (31, 6), (41, 4), (51, 2)];
/// The gauge a blow gives, when it starts and when it hits, by its number.
const GAUGE: [[i32; 2]; 5] = [[0, 0], [2, 2], [4, 4], [8, 8], [10, 10]];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Arcade,
    Cpu,
    Versus,
    Training,
    Watch,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Intro,
    Play,
    /// The round is won by one, or by nobody.
    Over(Option<usize>),
}
/// A picture of the sheet of sparks, added to what is behind.
pub struct Glow {
    pub at: Vec3,
    pub wide: f32,
    /// Its place in the sheet of 1024×128.
    pub cell: [f32; 4],
    pub tint: [u8; 3],
}
/// What a fighter among those of other games would do with the other one, when the match lets it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ask {
    /// The throw of a move, and how far off a blow found the other one.
    Throw(usize, Option<f32>),
    Team,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Stand,
    Dash,
    Run,
    Step,
    Jump,
    Land,
    Attack(usize),
    /// The partner's call, and what follows when it hits.
    Call,
    Team,
    Throw(usize),
    Held,
    Guard,
    Stagger,
    Fall,
    Bounce,
    Lie,
    Rise,
    Pose,
}

/// What a tick made to hear: a sound of all fighters, or of a side's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Common(u16),
    Own(usize, u16),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    Counter,
    Burning,
    Team,
    First,
}
/// How a round was won.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Win {
    Victory,
    Perfect,
    Team,
    Time,
    Vigor,
}
#[derive(Clone, Copy, Debug)]
pub struct Spark {
    pub at: Vec3,
    pub age: u32,
    pub guard: bool,
    pub big: bool,
}
/// A thing thrown, of a move of a kit.
#[derive(Clone)]
pub struct Bolt {
    pub at: Vec3,
    pub way: Vec3,
    pub owner: usize,
    /// How far around it strikes.
    pub size: f32,
    pub age: u32,
    face: Vec2,
    of: Arc<Kit>,
    from: (usize, usize),
    /// The tick of the move it is from.
    clock: f32,
    struck: Vec<(u8, f32)>,
}
impl Bolt {
    fn thing(&self) -> &Thing {
        &self.of.moves[self.from.0].things[self.from.1]
    }
    /// False when it is over.
    fn goes_on(&mut self) -> bool {
        self.age += 1;
        self.clock += 1.;
        let high = self.at.y;
        self.way = moved(&self.thing().path, self.clock).map_or(Vec3::ZERO, |s| along(self.face, s.0));
        self.at += self.way;
        let down = self.at.y <= 0. && self.at.y < high;
        !down && self.clock < self.thing().until
    }
    /// The blow it can give now.
    fn blow(&self) -> Option<(usize, &Blow)> {
        let now = self.thing().blows.iter().enumerate().rev().find(|(_, w)| w.at <= self.clock);
        now.filter(|&(n, w)| strikes(w, self.struck.get(n), self.clock))
    }
}
/// The partner while it helps.
#[derive(Clone)]
pub struct Helper {
    pub kit: Arc<Kit>,
    pub pos: Vec3,
    pub face: Vec2,
    pub pose: Pose,
    clip: usize,
    tick: f32,
}
impl Helper {
    pub fn models(&self) -> &[[usize; 2]] {
        self.kit.models(self.clip, self.tick)
    }
}

#[derive(Clone)]
pub struct Fighter {
    pub kit: Arc<Kit>,
    pub partner: Arc<Kit>,
    pub pos: Vec3,
    /// Where it looks: x and z, a unit long.
    pub face: Vec2,
    pub pose: Pose,
    pub act: Act,
    pub air: bool,
    pub life: i32,
    /// The gauge, 100 to a level.
    pub gauge: i32,
    /// The blows taken in a row, and their damage.
    pub combo: u8,
    pub taken: i32,
    pub helper: Option<Helper>,
    crouch: bool,
    vel: Vec3,
    gravity: f32,
    /// The slide after a blow, and the ticks left of it.
    slide: (Vec3, f32),
    // the clip: whose it is, its number, its tick, its speed; and what it is blended from
    of: Arc<Kit>,
    clip: usize,
    tick: f32,
    rate: f32,
    blend: (f32, f32),
    /// how far each tick of the blend walks
    first: Vec3,
    /// the way of a straight flight; whether it is turning to the other one
    heading: Option<Vec2>,
    turning: bool,
    /// it has leapt after the other one since it left the ground
    chased: bool,
    before: Pose,
    /// The ticks of the act.
    clock: f32,
    left: f32,
    landing: &'static str,
    bounces: bool,
    /// Of each blow of the attack: how often it may still land, and from when on.
    struck: Vec<(u8, f32)>,
    touched: bool,
    presses: Presses,
}

#[derive(Clone)]
pub struct Fight {
    pub mode: Mode,
    pub level: u32,
    pub fighters: [Fighter; 2],
    pub phase: Phase,
    /// The ticks of the phase, of the fight, and those left of the round.
    pub clock: u32,
    pub ticks: u32,
    pub time: u32,
    pub round: u8,
    pub wins: [u8; 2],
    /// How each side won its rounds.
    pub won: [Vec<Win>; 2],
    /// To the right of the picture: x and z.
    pub right: Vec2,
    pub cues: Vec<Cue>,
    pub sparks: Vec<Spark>,
    pub bolts: Vec<Bolt>,
    /// The last word to show, whose it is and when it came.
    pub word: Option<(Word, usize, u32)>,
    pub first: bool,
    stop: u8,
    seed: u32,
    plans: [Plan; 2],
    held: [u16; 2],
    /// The way from the first to the second when they came to push each other.
    met: Option<Vec2>,
    /// The second one stands for a fighter of another game: whoever would be caught is asked for.
    alone: bool,
    asks: Option<Ask>,
}

/// What a fighter of the computer does for some ticks.
#[derive(Clone, Copy, Default)]
struct Plan {
    dir: u8,
    start: Option<usize>,
    left: u32,
}

/// Of 256 to a turn, in radians.
const TURN: f32 = std::f32::consts::TAU / 256.;

fn flat(v: Vec2) -> Vec3 {
    Vec3::new(v.x, 0., v.y)
}
/// Turned about the up axis by 256ths of a turn.
fn turned(v: Vec2, by: f32) -> Vec2 {
    let (c, s) = Vec2::from_angle(by * TURN).into();
    Vec2::new(v.x * c + v.y * s, v.y * c - v.x * s)
}
/// To the side, up and ahead of who faces this way, in the arena.
fn along(face: Vec2, v: Vec3) -> Vec3 {
    flat(face) * v.z + Vec3::new(face.y, 0., -face.x) * v.x + Vec3::Y * v.y
}
/// Where a fighter's model stands.
pub fn place(pos: Vec3, face: Vec2) -> Mat4 {
    let (x, z) = (Vec3::new(face.y, 0., -face.x), flat(face));
    Mat4::from_cols(x.extend(0.), Vec3::Y.extend(0.), z.extend(0.), pos.extend(1.))
}

impl Fighter {
    fn new(kit: Arc<Kit>, partner: Arc<Kit>, side: usize) -> Self {
        let clip = kit.clip("own_001");
        let pose = kit.pose(clip, 0.);
        let x = if side == 0 { -1. } else { 1. };
        Self {
            pos: Vec3::new(x, 0., 0.),
            face: Vec2::new(-x, 0.),
            before: pose.clone(),
            pose,
            act: Act::Stand,
            air: false,
            life: LIFE,
            gauge: START_LEVELS * 100,
            combo: 0,
            taken: 0,
            helper: None,
            crouch: false,
            vel: Vec3::ZERO,
            gravity: 0.,
            slide: (Vec3::ZERO, 0.),
            of: kit.clone(),
            clip,
            tick: 0.,
            rate: 1.,
            blend: (0., 0.),
            first: Vec3::ZERO,
            heading: None,
            turning: false,
            chased: false,
            clock: 0.,
            left: 0.,
            landing: "common_017",
            bounces: false,
            struck: vec![],
            touched: false,
            presses: Presses::default(),
            kit,
            partner,
        }
    }
    fn act(&mut self, act: Act) {
        (self.act, self.clock) = (act, 0.);
        (self.heading, self.turning) = (None, false);
    }
    /// Plays a clip of a kit from a tick, blended with the pose before it.
    fn show(&mut self, of: &Arc<Kit>, clip: usize, from: f32, rate: f32, blend: f32) {
        self.before = self.pose.clone();
        (self.clip, self.tick, self.rate, self.blend) = (clip, from, rate, (0., blend));
        self.of = of.clone();
        self.first = Vec3::ZERO;
    }
    fn play(&mut self, name: &str, rate: f32, blend: f32) {
        let kit = self.kit.clone();
        self.show(&kit, kit.clip(name), 0., rate, blend);
    }
    /// Goes on with a clip, or starts it.
    fn keep(&mut self, name: &str, rate: f32, blend: f32) {
        if self.clip != self.kit.clip(name) || !Arc::ptr_eq(&self.of, &self.kit) {
            self.play(name, rate, blend);
        }
        self.rate = rate;
    }
    /// Plays a move's clip: the step of its first pose is walked while it blends.
    fn next(&mut self, kit: &Arc<Kit>, n: &Next) {
        self.show(kit, n.clip, n.start, 1., n.blend);
        if !n.stays {
            self.first = kit.travel(n.clip, n.start) / (n.blend + 1.);
        }
    }
    /// The clip that comes in the next tick, if there is one.
    fn goes_on(&mut self, kit: &Arc<Kit>, list: &[Next]) {
        if let Some(n) = list.iter().find(|n| n.at == self.clock + 1.) {
            self.next(kit, n);
        }
    }
    fn stand(&mut self) {
        self.act(Act::Stand);
        (self.air, self.pos.y, self.vel, self.gravity) = (false, 0., Vec3::ZERO, 0.);
        self.rate = 1.;
    }
    fn hurt(&self) -> bool {
        matches!(self.act, Act::Stagger | Act::Fall | Act::Bounce | Act::Lie | Act::Rise | Act::Held | Act::Guard)
    }
    /// Nothing reaches it.
    fn safe(&self) -> bool {
        matches!(self.act, Act::Bounce | Act::Lie | Act::Rise | Act::Held | Act::Throw(_) | Act::Pose) || self.act == Act::Team && self.helper.is_some()
    }
    fn free(&self) -> bool {
        matches!(self.act, Act::Stand | Act::Dash | Act::Run | Act::Jump)
    }
    fn ended(&self) -> bool {
        self.blend.0 > self.blend.1 && self.tick >= self.of.clips[self.clip].ticks - 0.5
    }
    /// The clip goes on, and carries the fighter as far as it walks.
    fn advance(&mut self) -> Vec<u16> {
        self.clock += 1.;
        if self.slide.1 > 0. {
            self.pos += self.slide.0 * (self.slide.1 / 6.);
            self.slide.1 -= 1.;
        }
        if self.air {
            self.pos += self.vel;
            self.vel.y -= self.gravity;
        }
        // (then its first picture for a tick: a blow's first tick is counted from that one)
        if self.blend.0 <= self.blend.1 {
            self.blend.0 += 1.;
            self.pos += self.way(Vec3::new(self.first.x, 0., self.first.z));
            return vec![];
        }
        let clip = &self.of.clips[self.clip];
        let from = self.tick;
        let to = from + self.rate;
        let sounds = clip.sounds.iter().filter(|s| s.0 > from && s.0 <= to || s.0 == 0. && from == 0.).map(|s| s.1);
        let sounds = sounds.collect();
        let walked = self.of.travel(self.clip, to.min(clip.ticks)) - self.of.travel(self.clip, from);
        self.pos += self.way(Vec3::new(walked.x, 0., walked.z));
        self.tick = if to < clip.ticks {
            to
        } else if clip.loops {
            to - clip.ticks
        } else {
            clip.ticks
        };
        sounds
    }
    fn set_pose(&mut self) {
        // (in a clip of another fighter's file its own hair and clothes hang as they are made)
        let bones = BONES + 15;
        self.pose = self.of.pose(self.clip, self.tick);
        self.pose.truncate(if Arc::ptr_eq(&self.of, &self.kit) { usize::MAX } else { bones });
        self.pose.extend(self.kit.model.nodes.iter().skip(self.pose.len()).map(|n| (n.t, n.r)));
        let (at, all) = self.blend;
        if at < all && self.before.len() == self.pose.len() {
            let f = at / all;
            for (new, old) in self.pose.iter_mut().zip(&self.before) {
                *new = (old.0.lerp(new.0, f), old.1.slerp(new.1, f));
            }
        }
    }
    /// The extra models it wears now.
    pub fn models(&self) -> &[[usize; 2]] {
        if Arc::ptr_eq(&self.of, &self.kit) {
            self.kit.models(self.clip, self.tick)
        } else {
            &[]
        }
    }
    /// The places of its bones in the arena.
    pub fn bones(&self) -> Vec<Vec3> {
        let at = place(self.pos, self.face);
        // (its own bones, also in a clip of the partner's or the thrower's)
        self.kit.nodes(&self.pose).iter().skip(BONES).map(|m| (at * *m).w_axis.truncate()).collect()
    }
    fn gain(&mut self, points: i32) {
        self.gauge = (self.gauge + points).clamp(0, LEVELS * 100);
    }
    /// Out of a move in the air: it falls on as fast as the move flew.
    fn leaves(&mut self) {
        let Act::Attack(n) = self.act else { return };
        if let Some((step, _)) = moved(&self.kit.moves[n].path, self.clock).filter(|_| self.air) {
            (self.vel, self.gravity) = (self.way(step).clamp(Vec3::splat(-0.4), Vec3::new(0.4, JUMP.0, 0.4)), JUMP.1);
        }
    }
    fn stance(&self) -> usize {
        if self.air {
            2
        } else {
            usize::from(self.crouch)
        }
    }
    /// Where a blow strikes, with its bones where they are.
    fn places<'a>(&self, b: &'a Blow, mine: &[Vec3]) -> Vec<(Vec3, &'a Area)> {
        let mut places = vec![];
        for a in &b.hit.areas {
            if !b.held {
                places.push(mine[a.bone]);
                continue;
            }
            // shortcut: how a thing lies in the hand is in the code that draws it. It goes on from the forearm of
            // the hand or foot that is farthest ahead.
            let ahead = |b: usize| (mine[b] - self.pos).dot(flat(self.face));
            let end = LIMBS.into_iter().max_by(|&a, &b| ahead(a).total_cmp(&ahead(b))).unwrap_or(LIMBS[0]);
            places.extend([mine[end], mine[end] + (mine[end] - mine[end - 1]).normalize_or_zero() * REACH]);
        }
        let Some(first) = b.hit.areas.first() else { return vec![] };
        places.into_iter().zip(b.hit.areas.iter().chain(std::iter::repeat(first))).collect()
    }
    /// To the side, up and ahead of it, in the arena.
    fn way(&self, v: Vec3) -> Vec3 {
        along(self.face, v)
    }
    /// Where its body is: a clip may have carried it away from where it stands.
    fn carried(&self, clip: &str) -> Vec3 {
        let hip = |of: &Kit, pose: &Pose| of.nodes(pose)[BONES].w_axis.truncate();
        let was = hip(&self.kit, &self.pose);
        let will = hip(&self.kit, &self.kit.pose(self.kit.clip(clip), 0.));
        self.pos + self.way(Vec3::new(was.x - will.x, 0., was.z - will.z))
    }
    fn settle(&mut self, clip: &str) {
        self.pos = self.carried(clip);
    }
    fn damage(&self, points: i32) -> i32 {
        let percent = self.life * 100 / LIFE;
        let guts = GUTS.iter().find(|g| percent < g.0).map_or(0, |g| g.1);
        let less = SCALE[usize::from(self.combo).min(SCALE.len() - 1)] + self.kit.defence + guts;
        (points * 52 / 32 - points * less / 32).max(1)
    }
}

/// How often each blow may land.
fn fresh(blows: &[Blow]) -> Vec<(u8, f32)> {
    blows.iter().map(|b| (b.hit.hits.max(1), 0.)).collect()
}
/// A blow can land at a tick of its move.
fn strikes(b: &Blow, left: Option<&(u8, f32)>, clock: f32) -> bool {
    !b.answers && clock >= b.at && clock < b.at + b.ticks && left.is_some_and(|&(n, from)| n > 0 && clock >= from)
}
/// Where the area of a blow at a place meets a fighter's body.
fn touches(p: Vec3, a: &Area, h: &Hurt, bones: &[Vec3]) -> Option<Vec3> {
    let meets = |q: &Vec3| {
        let wide = Vec2::new(p.x - q.x, p.z - q.z).length() < (a.radius + h.radius) / 1000. + SLACK;
        wide && p.y - a.down / 1000. < q.y + h.up / 1000. && p.y + a.up / 1000. > q.y - h.down / 1000.
    };
    h.bones.iter().map(|&b| bones[b]).find(meets).map(|q| (p + q) * 0.5)
}

impl Fight {
    pub fn new(mode: Mode, level: u32, seed: u32, kits: [[Arc<Kit>; 2]; 2]) -> Self {
        let [a, b] = kits;
        let mut f = Self {
            mode,
            level,
            fighters: [Fighter::new(a[0].clone(), a[1].clone(), 0), Fighter::new(b[0].clone(), b[1].clone(), 1)],
            phase: Phase::Intro,
            clock: 0,
            ticks: 0,
            time: SECONDS * 60,
            round: 1,
            wins: [0; 2],
            won: Default::default(),
            right: Vec2::X,
            met: None,
            cues: vec![],
            sparks: vec![],
            bolts: vec![],
            word: None,
            first: false,
            stop: 0,
            seed: seed | 1,
            plans: Default::default(),
            held: [0; 2],
            alone: false,
            asks: None,
        };
        f.begin();
        f
    }
    fn begin(&mut self) {
        for i in 0..2 {
            let old = &self.fighters[i];
            let gauge = if self.mode == Mode::Training { LEVELS * 100 } else { old.gauge };
            self.fighters[i] = Fighter { gauge, ..Fighter::new(old.kit.clone(), old.partner.clone(), i) };
            if self.mode != Mode::Training {
                let f = &mut self.fighters[i];
                f.play("own_003", 1., 0.);
                f.act(Act::Pose);
            }
        }
        self.bolts.clear();
        self.sparks.clear();
        (self.right, self.word, self.first, self.stop) = (Vec2::X, None, false, 0);
        (self.phase, self.clock, self.time) = (Phase::Intro, 0, SECONDS * 60);
        self.plans = Default::default();
        if self.mode == Mode::Training {
            self.phase = Phase::Play;
        }
    }
    /// The match's winner, or nobody after a last draw; None while it goes on.
    pub fn result(&self) -> Option<Option<usize>> {
        let Phase::Over(_) = self.phase else { return None };
        let won = self.wins.iter().position(|&w| w >= WINS);
        (self.clock > 260 && (won.is_some() || self.round >= LAST_ROUND)).then_some(won)
    }
    fn how(&self, i: usize) -> Win {
        let f = &self.fighters[i];
        match f.act {
            _ if self.time == 0 => Win::Time,
            _ if f.life >= LIFE => Win::Perfect,
            Act::Call | Act::Team => Win::Team,
            Act::Attack(n) | Act::Throw(n) if f.kit.moves[n].levels > 0 => Win::Vigor,
            _ => Win::Victory,
        }
    }
    fn cpu(&self, side: usize) -> bool {
        self.mode == Mode::Watch || side == 1 && matches!(self.mode, Mode::Arcade | Mode::Cpu)
    }
    fn random(&mut self, below: u32) -> u32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed % below.max(1)
    }

    /// The sparks and the shots.
    pub fn lights(&self) -> Vec<Glow> {
        let mut out = vec![];
        let mut light = |at, wide, cell, tint| out.push(Glow { at, wide, cell, tint });
        for p in &self.sparks {
            let n = (p.age / 4).min(3) as f32;
            let wide = if p.big { 1.1 } else { 0.7 };
            if p.guard {
                light(p.at, wide * 0.8, [512. + 64. * n, 0., 64., 32.], [90, 170, 255]);
            } else {
                light(p.at, wide, [64. * n, 0., 64., 32.], [255; 3]);
            }
        }
        for b in &self.bolts {
            let wide = 0.6 + 2.3 * b.size;
            let tint = if b.owner == 0 { [255, 190, 120] } else { [120, 190, 255] };
            light(b.at, wide, [832., 0., 64., 32.], tint);
            light(b.at, wide * 1.4, [512. + 64. * (b.age / 3 % 4) as f32, 0., 64., 32.], tint);
            for k in 1..4 {
                light(b.at - b.way * 2. * k as f32, wide * (1. - 0.2 * k as f32), [832., 0., 64., 32.], tint.map(|c| c / 3));
            }
        }
        out
    }

    pub fn tick(&mut self, input: &Input) {
        self.cues.clear();
        self.ticks += 1;
        self.sparks.iter_mut().for_each(|s| s.age += 1);
        self.sparks.retain(|s| s.age < 16);
        for i in 0..2 {
            let mut pad = input.pads[i];
            if self.phase != Phase::Play || self.cpu(i) {
                pad = 0;
            }
            if self.mode == Mode::Training && i == 1 {
                pad = 0;
            }
            self.plans[i].start = None;
            let dir = if self.cpu(i) && self.phase == Phase::Play {
                self.think(i);
                self.plans[i].dir
            } else {
                direction(pad, self.fighters[i].face.dot(self.right) >= 0.)
            };
            self.fighters[i].presses.push(dir, (pad & 15) as u8);
            self.held[i] = pad;
        }
        self.phase();
        if self.stop > 0 {
            self.stop -= 1;
            return;
        }
        // a blow is measured by the picture before: that is the one its first tick meets
        let seen = [0, 1].map(|i| self.fighters[i].bones());
        for i in 0..2 {
            self.decide(i);
            let sounds = self.fighters[i].advance();
            self.cues.extend(sounds.iter().map(|&n| if n < 32 { Cue::Common(n) } else { Cue::Own(i, n - 32) }));
        }
        self.apart();
        for i in 0..2 {
            self.touch_ground(i);
            self.fighters[i].set_pose();
        }
        if self.phase == Phase::Play || matches!(self.phase, Phase::Over(_)) {
            self.blows(&seen);
            self.fly();
        }
        let axis = self.fighters[1].pos - self.fighters[0].pos;
        if let Some(axis) = Vec2::new(axis.x, axis.z).try_normalize() {
            self.right = if axis.dot(self.right) < 0. { -axis } else { axis };
        }
    }

    fn phase(&mut self) {
        self.clock += 1;
        match self.phase {
            Phase::Intro if self.clock >= 170 => {
                (self.phase, self.clock) = (Phase::Play, 0);
                for f in &mut self.fighters {
                    f.stand();
                }
            }
            Phase::Play => {
                if self.mode == Mode::Training {
                    for f in &mut self.fighters {
                        f.gauge = LEVELS * 100;
                        if !f.hurt() && f.clock > 60. || f.life < 20 && f.act == Act::Lie {
                            f.life = LIFE;
                        }
                    }
                    return;
                }
                self.time = self.time.saturating_sub(1);
                let life = [0, 1].map(|i| self.fighters[i].life);
                if life[0] <= 0 || life[1] <= 0 || self.time == 0 {
                    let won = match life[0].cmp(&life[1]) {
                        std::cmp::Ordering::Equal => None,
                        o => Some(usize::from(o.is_lt())),
                    };
                    if let Some(i) = won {
                        self.wins[i] += 1;
                        let how = self.how(i);
                        self.won[i].push(how);
                    }
                    (self.phase, self.clock) = (Phase::Over(won), 0);
                }
            }
            Phase::Over(won) => {
                if self.clock > 260 && self.result().is_none() {
                    self.round += 1;
                    self.begin();
                } else if let Some(i) = won
                    && self.clock > 90
                    && self.fighters[i].act == Act::Stand
                {
                    self.fighters[i].play("own_005", 1., 8.);
                    self.fighters[i].act(Act::Pose);
                }
            }
            Phase::Intro => {}
        }
    }

    /// The move the presses, or the computer, start now: in the list's order, which is the original's.
    fn wanted(&self, i: usize, counter: bool) -> Option<usize> {
        let f = &self.fighters[i];
        let fits = |m: &Move| m.counter == counter && m.from[f.stance()] && (!m.running || f.act == Act::Run) && f.gauge >= i32::from(m.levels) * 100 && (!m.takes() || self.near(i, m.from[2]));
        if let Some(n) = self.plans[i].start {
            return Some(n).filter(|&n| fits(&f.kit.moves[n]));
        }
        f.kit.moves.iter().position(|m| fits(m) && f.presses.found(&m.command))
    }
    /// The other one can be caught.
    fn near(&self, i: usize, air: bool) -> bool {
        let (f, o) = (&self.fighters[i], &self.fighters[1 - i]);
        let gap = o.pos - f.pos;
        // (bodies of other games keep farther off, and none is taken out of the air)
        let reach = if self.alone { GRAB + 0.3 } else { GRAB };
        !(self.alone && air) && o.air == air && !o.safe() && (air || !o.hurt() || o.act == Act::Guard) && Vec2::new(gap.x, gap.z).length() < reach && gap.y.abs() < if f.air == air { 0.8 } else { 1.3 }
    }

    fn start(&mut self, i: usize, n: usize) {
        let f = &mut self.fighters[i];
        let kit = f.kit.clone();
        let m = &kit.moves[n];
        f.leaves();
        f.next(&kit, &m.clips[0]);
        f.act(Act::Attack(n));
        f.presses.take();
        f.gain(-100 * i32::from(m.levels));
        if !f.air {
            // (a strong move keeps its fighter where the clip says)
            f.slide.1 = 0.;
        }
        let gauge = m.blows.first().map_or(0, |b| b.hit.gauge);
        f.gain(GAUGE.get(usize::from(gauge & 127)).map_or(0, |g| g[0]));
        (f.struck, f.touched) = (fresh(&m.blows), false);
        let word = match m.kind {
            _ if m.counter => Some(Word::Counter),
            _ if m.levels > 0 => Some(Word::Burning),
            _ => None,
        };
        if let Some(word) = word {
            self.word = Some((word, i, self.ticks));
        }
        self.perform(i, n);
    }

    /// What a move does in the tick that comes: its next clip, what it throws, its flight.
    fn perform(&mut self, i: usize, n: usize) {
        let other = self.fighters[1 - i].pos;
        let f = &mut self.fighters[i];
        let kit = f.kit.clone();
        let m = &kit.moves[n];
        let now = f.clock + 1.;
        f.goes_on(&kit, &m.clips[1..]);
        for (k, t) in m.things.iter().enumerate().filter(|t| t.1.at == now) {
            let bones = f.bones();
            let middle = |list: &[usize]| (!list.is_empty()).then(|| list.iter().map(|&b| bones[b]).sum::<Vec3>() / list.len() as f32);
            let ahead = middle(&t.bones[0]).map_or(0., |p| (p - f.pos).dot(flat(f.face)));
            let mut at = f.pos + f.way(t.place + Vec3::Z * ahead);
            if let Some(p) = middle(&t.bones[1]) {
                at.y = p.y + t.place.y;
            }
            let size = t.blows.iter().flat_map(|b| &b.hit.areas).map(|a| a.radius).fold(100., f32::max) / 1000.;
            let struck = fresh(&t.blows);
            self.bolts.push(Bolt { at, way: Vec3::ZERO, owner: i, size, age: 0, face: f.face, of: kit.clone(), from: (n, k), clock: now - 1., struck });
            self.cues.push(Cue::Common(36));
        }
        f.turning |= m.turns.iter().any(|t| (t[0]..=t[1]).contains(&now));
        if f.turning {
            let to = Vec2::new(other.x - f.pos.x, other.z - f.pos.z);
            let by = f.face.angle_to(to);
            // (not a number when they stand in one place)
            let step = if by.is_finite() { by.clamp(-TURNS, TURNS) } else { 0. };
            f.face = Vec2::from_angle(step).rotate(f.face).normalize();
            f.turning = by.abs() > TURNS;
        }
        if let Some((step, straight)) = moved(&m.path, now) {
            (f.vel, f.gravity) = (Vec3::ZERO, 0.);
            let face = f.face;
            let heading = if straight { *f.heading.get_or_insert(face) } else { face };
            f.heading = straight.then_some(heading);
            f.pos += along(heading, step);
            f.air |= step.y > 0.;
        }
    }

    fn call_partner(&mut self, i: usize) -> bool {
        let o = &self.fighters[1 - i];
        let ready = !o.air && !o.safe();
        let f = &mut self.fighters[i];
        let pressed = f.presses.pressed(LP | LK) || f.presses.pressed(HP | HK);
        let partner = f.partner.clone();
        let Some(m) = partner.team.as_ref().filter(|_| pressed && ready && !f.air) else { return false };
        if f.gauge < TEAM_LEVELS * 100 {
            return false;
        }
        f.next(&partner, &m.clips[0]);
        f.act(Act::Call);
        f.presses.take();
        f.gain(-100 * TEAM_LEVELS);
        (f.struck, f.touched) = (fresh(&m.blows), false);
        self.word = Some((Word::Team, i, self.ticks));
        true
    }

    fn turn(&mut self, i: usize) {
        let to = self.fighters[1 - i].pos - self.fighters[i].pos;
        if let Some(face) = Vec2::new(to.x, to.z).try_normalize() {
            self.fighters[i].face = face;
        }
    }

    fn decide(&mut self, i: usize) {
        let f = &self.fighters[i];
        let (act, dir) = (f.act, f.presses.dir());
        let f = &mut self.fighters[i];
        match act {
            Act::Stand | Act::Dash | Act::Run | Act::Jump => {
                if act != Act::Jump {
                    (f.combo, f.taken) = (0, 0);
                    f.crouch = matches!(dir, 1..=3) && act == Act::Stand;
                    self.turn(i);
                }
                if self.phase == Phase::Play {
                    if self.call_partner(i) {
                        return;
                    }
                    if let Some(n) = self.wanted(i, false) {
                        self.start(i, n);
                        return;
                    }
                }
                self.walk(i, dir);
            }
            Act::Step | Act::Land | Act::Guard | Act::Rise | Act::Stagger => {
                if act == Act::Guard
                    && let Some(n) = self.wanted(i, true)
                {
                    self.start(i, n);
                    return;
                }
                let f = &mut self.fighters[i];
                if act == Act::Step {
                    f.vel = Vec3::ZERO;
                }
                if f.clock >= f.left || act == Act::Rise && f.ended() {
                    if f.air {
                        f.act(Act::Jump);
                        f.keep("common_109", 1., 4.);
                    } else {
                        f.stand();
                        self.turn(i);
                    }
                }
            }
            Act::Attack(n) => self.attack(i, n),
            Act::Call => {
                let partner = f.partner.clone();
                f.goes_on(&partner, partner.team.as_ref().map_or(&[], |m| &m.clips[1..]));
                if f.ended() {
                    if f.partner.team.as_ref().is_some_and(|m| m.blows.is_empty()) {
                        self.team(i, false);
                    } else {
                        f.stand();
                    }
                }
            }
            Act::Team => self.team_goes_on(i),
            Act::Throw(n) => {
                let kit = f.kit.clone();
                let Some(t) = &kit.moves[n].throw else { return };
                f.goes_on(&kit, &t.then);
                if let Some(&(_, points)) = t.damage.iter().find(|d| d.0 == f.clock) {
                    self.wound(1 - i, points);
                }
                let last = t.damage.iter().map(|d| d.0).fold(0., f32::max);
                let o = &mut self.fighters[1 - i];
                if o.act == Act::Held && o.ended() && self.fighters[i].clock >= last {
                    self.drop(1 - i);
                }
                let f = &mut self.fighters[i];
                let (clock, next) = (f.clock, t.then.last().map_or(0., |n| n.at));
                if f.ended() && clock >= next.max(last) {
                    if f.air {
                        f.act(Act::Jump);
                        f.keep("common_109", 1., 4.);
                    } else {
                        f.settle("own_001");
                        f.stand();
                    }
                    if self.fighters[1 - i].act == Act::Held {
                        self.drop(1 - i);
                    }
                }
            }
            Act::Lie => {
                if f.life > 0 && f.clock >= f.left {
                    let clip = match dir {
                        3 | 6 | 9 => "common_023",
                        1 | 4 | 7 => "common_024",
                        2 => "common_025",
                        8 => "common_022",
                        _ if f.clock >= f.left + 45. || self.held[i] & 15 != 0 => "common_022",
                        _ => return,
                    };
                    f.play(clip, 1., 3.);
                    f.act(Act::Rise);
                    f.left = f.kit.clips[f.clip].ticks;
                }
            }
            Act::Fall | Act::Bounce | Act::Held | Act::Pose => {}
        }
    }

    fn walk(&mut self, i: usize, dir: u8) {
        let threat = matches!(dir, 1 | 4) && self.threat(i);
        let f = &mut self.fighters[i];
        if f.act == Act::Jump {
            if f.vel.y < 0. {
                f.keep("common_109", 1., 6.);
            }
            return;
        }
        if dir > 6 {
            let speed = [-1.2, 0., 2.4][usize::from(dir) - 7] / 42.;
            f.vel = flat(f.face) * speed + Vec3::Y * JUMP.0;
            f.chased = false;
            (f.air, f.gravity, f.crouch) = (true, JUMP.1, false);
            f.play("common_108", 1., 2.);
            f.act(Act::Jump);
            self.cues.push(Cue::Own(i, 22));
        } else if f.presses.pressed(LK | HK) {
            // (away from the picture, or towards it with down)
            let near = self.held[i] & button::DOWN != 0;
            let ahead = f.face.dot(self.right) >= 0.;
            f.play(if near == ahead { "common_026" } else { "common_029" }, 1., 2.);
            f.presses.take();
            let side = Vec2::new(self.right.y, -self.right.x) * if near { -1. } else { 1. };
            (f.slide, f.left) = ((flat(side) * 0.3, 8.), 20.);
            f.act(Act::Step);
        } else if f.act == Act::Dash {
            if f.ended() || f.clip == f.kit.clip("common_104") && f.clock >= 18. {
                let on = dir == 6 && f.clip == f.kit.clip("common_103");
                f.act(if on { Act::Run } else { Act::Stand });
            }
        } else if f.act == Act::Run {
            f.keep("common_107", 1.4, 4.);
            if dir != 6 {
                f.act(Act::Stand);
            }
        } else if f.presses.tapped(6) || f.presses.tapped(4) {
            f.play(if dir == 6 { "common_103" } else { "common_104" }, 1., 2.);
            f.act(Act::Dash);
        } else if f.crouch {
            f.keep(if threat { "common_118" } else { "own_002" }, 1., 5.);
        } else if threat {
            f.keep("common_121", 1., 4.);
        } else {
            let (clip, rate) = WALK[usize::from(dir).clamp(4, 6) - 4];
            f.keep(clip, rate, 5.);
        }
    }
    /// The other one strikes close by: walking back is standing in guard.
    fn threat(&self, i: usize) -> bool {
        let o = &self.fighters[1 - i];
        let busy = matches!(o.act, Act::Attack(_) | Act::Call) && !o.touched;
        busy && o.pos.distance(self.fighters[i].pos) < 2.6 || self.bolts.iter().any(|b| b.owner != i)
    }

    fn attack(&mut self, i: usize, n: usize) {
        let kit = self.fighters[i].kit.clone();
        let m = &kit.moves[n];
        let f = &mut self.fighters[i];
        // (the ticks of its first clip, which its cancels are counted in)
        let tick = f.clock - m.blend + m.clips[0].start;
        // two buttons pressed not quite together
        if f.clock <= 4. {
            let two = |m: &Move| m.command.buttons.count_ones() > 1 && !m.counter;
            if self.call_partner(i) {
                return;
            }
            let f = &mut self.fighters[i];
            if !f.air && f.presses.pressed(LK | HK) {
                f.stand();
                self.walk(i, 5);
                return;
            }
            if m.command.buttons.count_ones() == 1
                && let Some(n) = self.wanted(i, false).filter(|&n| two(&kit.moves[n]))
            {
                self.start(i, n);
                return;
            }
        }
        let holds = m.takes() || m.blows.is_empty() && m.catch.is_some_and(|[from, to]| (from..=to).contains(&tick));
        if m.throw.is_some() && holds && self.near(i, m.takes() && m.from[2]) {
            self.catch(i, n, None);
            return;
        }
        for c in &m.cancels {
            let f = &self.fighters[i];
            let landed = f.touched || m.blows.is_empty();
            // a cancel from the first tick waits until the blow could land
            let from = if c.at[0] < 1. { m.blows.first().map_or(m.end * 0.5, |b| b.at + 1. - m.blend + m.clips[0].start) } else { c.at[0] };
            if tick < from || tick > c.at[1] {
                continue;
            }
            match c.to {
                To::Chase { auto } => {
                    let o = &self.fighters[1 - i];
                    // shortcut: once a flight; what stops the original from going on so for ever is not known
                    let first = !(f.air && f.chased);
                    if landed && first && o.act == Act::Fall && (auto || matches!(f.presses.dir(), 7..=9)) {
                        self.chase(i);
                        return;
                    }
                }
                To::Follow(to) => {
                    if landed {
                        self.start(i, to);
                        return;
                    }
                }
                To::Move(to) => {
                    let t = &kit.moves[to];
                    let paid = f.gauge >= i32::from(t.levels) * 100;
                    let asked = match self.plans[i].start {
                        Some(n) => n == to,
                        None => f.presses.found(&t.command),
                    };
                    if paid && asked && t.from[f.stance()] && (!t.takes() || self.near(i, t.from[2])) {
                        self.start(i, to);
                        return;
                    }
                }
            }
        }
        let f = &mut self.fighters[i];
        if f.clock < m.end {
            self.perform(i, n);
        } else if f.air {
            f.leaves();
            f.act(Act::Jump);
            f.play("common_109", 1., 5.);
        } else {
            f.settle("own_001");
            f.stand();
        }
    }

    fn chase(&mut self, i: usize) {
        self.turn(i);
        let gap = self.fighters[1 - i].pos - self.fighters[i].pos;
        let f = &mut self.fighters[i];
        let speed = ((Vec2::new(gap.x, gap.z).length() - 0.256) / 20.).clamp(0., 0.192);
        f.vel = flat(f.face) * speed + Vec3::Y * 0.384;
        (f.air, f.gravity, f.crouch, f.chased) = (true, 0.011, false, true);
        f.play("common_108", 1., 2.);
        f.act(Act::Jump);
        self.cues.push(Cue::Own(i, 22));
    }

    /// The grab holds: both play the throw's clips, the caught one its thrower's. `gap`: they are where a blow found them.
    fn catch(&mut self, i: usize, n: usize, gap: Option<f32>) {
        if self.alone {
            self.asks = Some(Ask::Throw(n, gap));
            return;
        }
        let kit = self.fighters[i].kit.clone();
        let Some(t) = &kit.moves[n].throw else { return };
        self.turn(i);
        let f = &mut self.fighters[i];
        f.show(&kit, t.clip, 0., 1., 0.);
        f.act(Act::Throw(n));
        // (in the air both fall on, the throw ends on the ground)
        (f.vel, f.gravity) = (Vec3::ZERO, if f.air { FALL } else { 0. });
        if f.air && !t.close && !kit.moves[n].takes() {
            (f.air, f.pos.y) = (false, 0.);
        }
        let (pos, face, air, gravity) = (f.pos, f.face, f.air, f.gravity);
        let more = gap.filter(|_| !t.close).map_or(0., |g| g.clamp(0.7, 1.3) - 1.);
        self.hold(1 - i, &kit, t.victim, pos + flat(face) * (t.gap + more), -face);
        (self.fighters[1 - i].air, self.fighters[1 - i].gravity) = (air, gravity);
    }
    fn hold(&mut self, i: usize, kit: &Arc<Kit>, clip: usize, pos: Vec3, face: Vec2) {
        let o = &mut self.fighters[i];
        o.show(kit, clip, 0., 1., 0.);
        o.act(Act::Held);
        o.helper = None;
        (o.pos, o.face, o.air, o.vel, o.slide.1) = (pos, face, false, Vec3::ZERO, 0.);
    }
    /// The thrown one is let go: it falls the rest of the way.
    fn drop(&mut self, i: usize) {
        let f = &mut self.fighters[i];
        let hip = f.bones()[0].y;
        // (where it falls next: neither clip begins where the throw left the body)
        f.settle(if hip < 0.55 { "common_020" } else { "common_012" });
        // the ground where the clip left the body
        if hip < 0.55 {
            f.air = false;
            f.pos.y = 0.;
            f.play("common_020", 1., 6.);
            f.act(Act::Lie);
            f.left = 10.;
        } else {
            f.pos.y = (hip - 0.95).max(0.1);
            f.vel = flat(f.face) * -0.04 + Vec3::Y * 0.05;
            (f.air, f.gravity, f.landing) = (true, FALL, "common_016");
            f.play("common_012", 1., 6.);
            f.act(Act::Fall);
        }
    }

    /// The partner joins. `hit`: with the other one held, else to give life back.
    fn team(&mut self, i: usize, hit: bool) {
        if hit && self.alone {
            self.asks = Some(Ask::Team);
            return;
        }
        let kit = self.fighters[i].partner.clone();
        let f = &mut self.fighters[i];
        f.show(&kit, kit.clip("team_001"), 0., 1., 2.);
        f.act(Act::Team);
        let (pos, face) = (f.pos, f.face);
        let clip = kit.clip("team_008");
        f.helper = Some(Helper { pose: kit.pose(clip, 0.), clip, tick: 0., pos, face, kit: kit.clone() });
        if hit {
            let victim = kit.team.as_ref().and_then(|m| m.throw.as_ref()).map_or(kit.clip("common_009"), |t| t.victim);
            self.hold(1 - i, &kit, victim, pos + flat(face) * HELD, -face);
        }
    }
    fn team_goes_on(&mut self, i: usize) {
        let f = &mut self.fighters[i];
        let clock = f.clock;
        let Some(h) = &mut f.helper else {
            f.stand();
            return;
        };
        let clip = &h.kit.clips[h.clip];
        h.tick = clock.min(clip.ticks);
        h.pose = h.kit.pose(h.clip, h.tick);
        let walked = h.kit.travel(h.clip, clock.min(clip.ticks)) - h.kit.travel(h.clip, (clock - 1.).clamp(0., clip.ticks));
        h.pos += flat(h.face) * walked.z + Vec3::new(h.face.y, 0., -h.face.x) * walked.x;
        let sounds = clip.sounds.iter().filter(|s| s.0 == clock && s.1 < 32).map(|s| Cue::Common(s.1));
        self.cues.extend(sounds);
        let kit = h.kit.clone();
        let over = clock >= clip.ticks;
        let done = over && self.fighters[i].ended();
        if self.fighters[1 - i].act == Act::Held {
            let throw = kit.team.as_ref().and_then(|m| m.throw.as_ref());
            // shortcut: a partner whose damage is in the program's code does 60 at once.
            let all = [(kit.clips[kit.clip("team_001")].ticks * 0.7, 60)].map(|(t, d): (f32, i32)| (t.round(), d));
            let damage = throw.map_or(&all[..], |t| &t.damage);
            if let Some(&(_, points)) = damage.iter().find(|d| d.0 == clock) {
                self.wound(1 - i, points);
            }
            let last = damage.iter().map(|d| d.0).fold(0., f32::max);
            if self.fighters[1 - i].ended() && clock >= last || done {
                self.drop(1 - i);
            }
        }
        if done {
            let f = &mut self.fighters[i];
            if kit.team.as_ref().is_some_and(|m| m.blows.is_empty()) {
                f.life = (f.life + HEAL).min(LIFE);
            }
            f.helper = None;
            f.stand();
        }
    }

    /// Damage without a blow: a throw's.
    fn wound(&mut self, i: usize, points: i32) {
        let f = &mut self.fighters[i];
        let points = f.damage(points);
        f.life = (f.life - points).max(0);
        f.combo = f.combo.saturating_add(1);
        f.taken += points;
        let at = f.bones()[0];
        self.sparks.push(Spark { at, age: 0, guard: false, big: true });
        self.cues.extend([Cue::Common(36), Cue::Own(i, 2)]);
        self.stop = 4;
    }

    /// Nobody stands in the other one or outside the arena.
    fn apart(&mut self) {
        let [a, b] = &mut self.fighters;
        let through = |f: &Fighter| matches!(f.act, Act::Throw(_) | Act::Held | Act::Team | Act::Lie | Act::Bounce);
        // who strikes comes closer
        let wide = |f: &Fighter| match f.act {
            Act::Attack(n) if !f.kit.moves[n].blows.is_empty() => 0.24,
            _ => 0.384,
        };
        let gap = b.pos - a.pos;
        let flat_gap = Vec2::new(gap.x, gap.z);
        let least = wide(a) + wide(b);
        let lower = if gap.y > 0. { &*a } else { &*b };
        let tall = if lower.crouch && !lower.air { 0.384 } else { 0.576 };
        if !through(a) && !through(b) && gap.y.abs() < tall && flat_gap.length() < least {
            // (the way they had when they met: nobody slides round the other one)
            let way = *self.met.get_or_insert(flat_gap.try_normalize().unwrap_or(a.face));
            let push = flat(way) * (least - flat_gap.length()) * if a.air || b.air { 0.375 } else { 0.75 };
            a.pos -= push;
            b.pos += push;
        } else {
            self.met = None;
        }
        for f in &mut self.fighters {
            let at = Vec2::new(f.pos.x, f.pos.z).clamp_length_max(EDGE);
            (f.pos.x, f.pos.z) = (at.x, at.y);
        }
    }

    fn touch_ground(&mut self, i: usize) {
        let f = &mut self.fighters[i];
        if !f.air || f.pos.y > 0. || f.vel.y > 0. {
            return;
        }
        f.pos.y = 0.;
        match f.act {
            Act::Fall if f.bounces => {
                f.bounces = false;
                f.vel = Vec3::new(f.vel.x * 0.5, 0.128, f.vel.z * 0.5);
                f.play("common_036", 1., 2.);
                self.cues.push(Cue::Common(64));
            }
            Act::Fall => {
                f.vel = Vec3::new(f.vel.x * 0.5, 0.05, f.vel.z * 0.5);
                f.gravity = FALL;
                let landing = f.landing;
                f.play(landing, 1., 2.);
                f.act(Act::Bounce);
                self.cues.push(Cue::Common(64));
            }
            Act::Held => f.vel = Vec3::ZERO,
            Act::Throw(n) => {
                // what the throw still had to do, it does as they come down
                let kit = f.kit.clone();
                let clock = f.clock;
                let left = kit.moves[n].throw.iter().flat_map(|t| &t.damage).filter(|d| d.0 > clock).map(|d| d.1).sum();
                f.stand();
                f.play("common_110", 1., 2.);
                f.act(Act::Land);
                f.left = 12.;
                if left > 0 {
                    self.wound(1 - i, left);
                }
                if self.fighters[1 - i].act == Act::Held {
                    self.drop(1 - i);
                }
            }
            // a hop: the move goes on
            Act::Attack(n) if !f.kit.moves[n].lands && !f.kit.moves[n].from[2] => f.air = false,
            Act::Bounce => {
                (f.air, f.vel, f.left) = (false, Vec3::ZERO, 10.);
                f.act(Act::Lie);
            }
            act => {
                f.stand();
                f.play("common_110", 1., 2.);
                f.act(Act::Land);
                f.left = if matches!(act, Act::Attack(n) if f.kit.moves[n].lands) { 12. } else { 6. };
            }
        }
    }

    fn blows(&mut self, seen: &[Vec<Vec3>; 2]) {
        // both are measured before either is hurt
        let hits = [0, 1].map(|i| self.reaches(i, &seen[i], &seen[1 - i]));
        for (i, hit) in hits.into_iter().enumerate() {
            if let Some((n, hit, at)) = hit {
                self.land(i, &hit, at, Some(n));
            }
        }
    }
    /// The blow of a fighter's attack that touches the other one now: its number, itself, and where.
    fn reaches(&self, i: usize, mine: &[Vec3], other: &[Vec3]) -> Option<(usize, Hit, Vec3)> {
        let (f, o) = (&self.fighters[i], &self.fighters[1 - i]);
        let m = match f.act {
            Act::Attack(n) => &f.kit.moves[n],
            Act::Call => f.partner.team.as_ref()?,
            _ => return None,
        };
        if o.safe() {
            return None;
        }
        m.blows
            .iter()
            .enumerate()
            .rev()
            .filter(|&(n, b)| strikes(b, f.struck.get(n), f.clock))
            .find_map(|(n, b)| f.places(b, mine).into_iter().find_map(|(p, a)| touches(p, a, &o.kit.hurt, other)).map(|at| (n, b.hit.clone(), at)))
    }

    fn guards(&self, i: usize, hit: &Hit) -> bool {
        let f = &self.fighters[i];
        let back = matches!(f.presses.dir(), 1 | 4) || f.air && f.presses.dir() == 7;
        let able = matches!(f.act, Act::Stand | Act::Jump | Act::Guard | Act::Land);
        let low = matches!(f.presses.dir(), 1..=3);
        back && able
            && match hit.guard {
                Guard::Any => true,
                Guard::Standing => f.air || !low,
                Guard::Crouching => !f.air && low,
                Guard::None => false,
            }
    }

    /// A blow lands on the other one: the body's of this number, or a thing's.
    fn land(&mut self, i: usize, hit: &Hit, at: Vec3, blow: Option<usize>) {
        let v = 1 - i;
        let shot = blow.is_none();
        // struck while it waited for that: it strikes back
        if let (false, Act::Attack(n)) = (shot, self.fighters[v].act) {
            let (kit, f) = (self.fighters[v].kit.clone(), &self.fighters[v]);
            let waits = |&(k, b): &(usize, &Blow)| b.answers && (b.at..b.at + b.ticks).contains(&f.clock) && f.struck[k].0 > 0;
            if let Some((k, b)) = kit.moves[n].blows.iter().enumerate().find(waits) {
                self.land(v, &b.hit, at, Some(k));
                return;
            }
        }
        let guard = self.guards(v, hit);
        self.land_as(i, hit, at, blow, guard);
    }
    /// How long a blow that lands now stuns.
    fn stuns(&self, i: usize) -> f32 {
        let f = &self.fighters[i];
        (f.of.clips[f.clip].ticks - f.tick + if f.air { 10. } else { 0. }).clamp(5., 35.)
    }
    fn land_as(&mut self, i: usize, hit: &Hit, at: Vec3, blow: Option<usize>, guard: bool) {
        let v = 1 - i;
        let shot = blow.is_none();
        let left = self.stuns(i);
        let special = match self.fighters[i].act {
            Act::Attack(n) => shot || self.fighters[i].kit.moves[n].kind != Kind::Attack,
            _ => shot,
        };
        let f = &mut self.fighters[i];
        let (face, high, calls) = (f.face, f.air, f.act == Act::Call && !shot);
        if let Some(left) = blow.and_then(|n| f.struck.get_mut(n)) {
            *left = (left.0.saturating_sub(1), f.clock + hit.interval.clamp(6., 12.));
            f.touched = true;
        }
        let row = GAUGE[usize::from(hit.gauge & 127).min(GAUGE.len() - 1)];
        f.gain(if guard { 0 } else { row[1] });
        self.fighters[v].gain(if guard { 1 } else { 10 });
        let heavy = hit.damage >= 6;
        self.stop = if guard || !heavy { 5 } else { 9 };
        self.sparks.push(Spark { at, age: 0, guard, big: heavy });
        if guard {
            self.guarded(v, hit, face, special);
            return;
        }
        if calls {
            self.team(i, true);
            self.cues.push(Cue::Common(42));
            return;
        }
        if !self.first {
            self.first = true;
            self.word = Some((Word::First, i, self.ticks));
        }
        // the throw such a blow is for
        let holds = match self.fighters[i].act {
            Act::Attack(n) if !shot && self.fighters[i].kit.moves[n].throw.is_some() => Some(n),
            _ => None,
        };
        let sound = match hit.sound {
            s @ 0..=8 => Cue::Common(32 + 2 * u16::from(s)),
            s @ 16..=25 => Cue::Own(i, u16::from(s)),
            _ => Cue::Common(34),
        };
        self.cues.push(sound);
        self.cues.push(Cue::Own(v, if heavy { 2 } else { 1 }));
        let f = &mut self.fighters[v];
        if hit.damage > 0 {
            let points = f.damage(hit.damage);
            f.life = (f.life - points).max(0);
            f.taken += points;
            f.combo = f.combo.saturating_add(1);
        }
        f.helper = None;
        if let Some(n) = holds {
            let gap = self.fighters[1 - i].pos - self.fighters[i].pos;
            self.catch(i, n, Some(Vec2::new(gap.x, gap.z).length()));
            return;
        }
        self.react(v, hit, face, left, high);
    }

    fn guarded(&mut self, v: usize, hit: &Hit, face: Vec2, special: bool) {
        self.cues.push(Cue::Common(52));
        self.turn(v);
        let f = &mut self.fighters[v];
        if special {
            f.life = (f.life - (f.damage(hit.damage) / 8).max(1)).max(0);
        }
        let speed = f32::from(hit.height >> 4) * 0.075 + hit.push * 0.00375;
        f.slide = (flat(face) * speed * 0.5, 6.);
        if f.air {
            f.play("common_119", 1.7, 2.);
            f.vel.y = 0.048;
        } else {
            f.crouch = matches!(f.presses.dir(), 1..=3);
            f.play(if f.crouch { "common_118" } else { "common_121" }, 1.7, 2.);
        }
        f.act(Act::Guard);
        f.left = 22.;
        if f.life == 0 {
            self.react(v, &Hit { reaction: 2, ..hit.clone() }, face, 10., false);
        }
    }

    /// What a blow does to the body: the original's table of reactions.
    fn react(&mut self, v: usize, hit: &Hit, face: Vec2, left: f32, high: bool) {
        let f = &mut self.fighters[v];
        let behind = f.face.dot(face) > 0.;
        let dead = f.life == 0;
        let kind = match hit.reaction {
            1 | 7 | 8 | 21 | 22 | 25 if f.air => 2,
            1 | 21 | 22 | 25 if dead => 2,
            r => r,
        };
        let level = hit.height & 3;
        let stagger = |f: &mut Fighter, clip: &str, ticks: f32| {
            f.play(clip, 1., 2.);
            f.rate = (f.kit.clips[f.clip].ticks / ticks).clamp(0.4, 4.);
            f.act(Act::Stagger);
            f.left = ticks;
            f.slide = (flat(face) * hit.push * 0.00525, 6.);
        };
        let height = |list: [&'static str; 3]| list[usize::from(level.min(2))];
        match kind {
            1 | 25 => {
                let clip = match (behind, f.crouch) {
                    (true, _) => "common_005",
                    (_, true) if level == 2 => "common_034",
                    (_, true) => "common_004",
                    _ => height(["common_001", "common_002", "common_003"]),
                };
                stagger(f, clip, left);
            }
            21 => {
                let clip = if f.crouch { "common_032" } else { height(["common_031", "common_031", "common_033"]) };
                stagger(f, clip, left);
            }
            22 => stagger(f, "common_009", 59.),
            _ => {
                let grounded = !f.air;
                let (raise, clip, landing) = match kind {
                    3 => (0.6, "common_014", "common_017"),
                    5 | 6 => (0.5, "common_011", if kind == 5 { "common_017" } else { "common_019" }),
                    7 | 14 | 15 => (0.5, "common_013", "common_016"),
                    8 | 16 => (0.3, "common_012", "common_016"),
                    17 => (0.4, "common_018", "common_017"),
                    _ => (0.4, if f.act == Act::Fall { "common_018" } else { "common_010" }, "common_017"),
                };
                let speed = hit.push * if grounded { 0.0039375 } else { 0.003 };
                let angle = Vec2::from_angle(hit.angle * TURN);
                // (the angle is the original's, whose y is down)
                let mut up = -angle.y * speed;
                if up < 0. && grounded {
                    up = -up;
                }
                up = match kind {
                    3 => 0.048,
                    7 => 0.144,
                    8 | 16 => 0.032,
                    14 => 0.064,
                    15 => 0.104,
                    _ if high => up,
                    _ if grounded => up,
                    _ => up * 0.75,
                };
                if dead {
                    up = up.max(0.06);
                }
                f.vel = flat(turned(face, hit.lift)) * angle.x.abs() * speed + Vec3::Y * up;
                if grounded {
                    f.pos.y += raise * 0.5;
                }
                (f.air, f.gravity, f.landing) = (true, FALL, landing);
                f.bounces = matches!(kind, 11 | 19);
                f.slide.1 = 0.;
                f.crouch = false;
                if !behind {
                    f.face = -face;
                }
                f.play(clip, 1., 3.);
                f.act(Act::Fall);
            }
        }
    }

    fn fly(&mut self) {
        let mut bolts = std::mem::take(&mut self.bolts);
        bolts.retain_mut(|b| {
            let flies = b.goes_on();
            let o = &self.fighters[1 - b.owner];
            let touch = b.blow().filter(|_| !o.safe());
            let touch = touch.and_then(|(n, w)| Some((n, w.hit.clone(), w.hit.areas.iter().find_map(|a| touches(b.at, a, &o.kit.hurt, &o.bones()))?)));
            if let Some((n, hit, at)) = touch {
                b.struck[n] = (b.struck[n].0 - 1, b.clock + hit.interval.clamp(6., 12.));
                self.land(b.owner, &hit, at, None);
                if b.struck[n].0 == 0 {
                    return false;
                }
            }
            flies && Vec2::new(b.at.x, b.at.z).length() < EDGE + 4.
        });
        // two shots end each other
        let met = |a: &Bolt| bolts.iter().find(|b| a.owner != b.owner && a.at.distance(b.at) < a.size + b.size + 0.2).map(|b| (a.at + b.at) * 0.5);
        let met: Vec<_> = bolts.iter().map(met).collect();
        self.sparks.extend(met.iter().flatten().step_by(2).map(|&at| Spark { at, age: 0, guard: true, big: true }));
        let mut met = met.iter();
        bolts.retain(|_| met.next().is_some_and(Option::is_none));
        self.bolts = bolts;
    }

    /// The computer's player: guards what it sees, walks up, and strikes with the moves of the list.
    fn think(&mut self, i: usize) {
        let (f, o) = (&self.fighters[i], &self.fighters[1 - i]);
        let gap = f.pos.distance(o.pos);
        let (act, kit, level) = (f.act, f.kit.clone(), self.level);
        let (their, down) = (o.act, matches!(o.act, Act::Lie | Act::Rise | Act::Bounce));
        let threat = self.threat(i);
        let low = match their {
            Act::Attack(n) => o.kit.moves[n].blows.iter().any(|b| b.hit.guard == Guard::Crouching),
            _ => false,
        };
        if let Act::Attack(n) = act {
            // goes on when it has landed
            if self.fighters[i].touched && self.random(100) < 10 + 5 * level {
                let stance = self.fighters[i].stance();
                let can = |c: &&Cancel| !matches!(c.to, To::Move(n) if !kit.moves[n].from[stance]);
                let list: Vec<_> = kit.moves[n].cancels.iter().filter(can).collect();
                let pick = self.random(list.len() as u32) as usize;
                self.plans[i].start = list.get(pick).and_then(|c| match c.to {
                    To::Move(n) => Some(n),
                    To::Chase { .. } | To::Follow(_) => None,
                });
                if list.iter().any(|c| matches!(c.to, To::Chase { .. })) && self.random(3) > 0 {
                    self.plans[i].dir = 8;
                }
            }
            return;
        }
        let plan = &mut self.plans[i];
        plan.left = plan.left.saturating_sub(1);
        if plan.left > 0 {
            return;
        }
        if threat && self.random(100) < 25 + 8 * level {
            self.plans[i] = Plan { dir: if low { 1 } else { 4 }, start: None, left: 14 };
            return;
        }
        let fighter = &self.fighters[i];
        if !fighter.free() {
            self.plans[i] = Plan { dir: 5, start: None, left: 2 };
            return;
        }
        let stance = fighter.stance();
        let can = |m: &Move| m.from[stance] && !m.running && !m.counter && fighter.gauge >= i32::from(m.levels) * 100;
        let of = |want: &dyn Fn(&Move) -> bool| -> Vec<usize> { (0..kit.moves.len()).filter(|&n| can(&kit.moves[n]) && want(&kit.moves[n])).collect() };
        let list = if gap < 1.15 && !down {
            of(&|m| m.things.is_empty())
        } else if gap < 1.9 && !down {
            of(&|m| m.things.is_empty() && m.kind != Kind::Throw)
        } else {
            of(&|m| !m.things.is_empty())
        };
        let roll = self.random(100);
        let eager = if gap < 1.9 { 30 + 6 * level } else { 6 + level };
        if roll < eager && !list.is_empty() && !down {
            let n = list[self.random(list.len() as u32) as usize];
            self.plans[i] = Plan { dir: 5, start: Some(n), left: 8 + self.random(24 - 2 * level.min(9)) };
            return;
        }
        let (dir, left) = match roll % 20 {
            _ if stance == 2 => (5, 4),
            0..=1 if gap < 3. => (4, 14),
            2 => (9, 2),
            3 => (2, 10),
            _ if gap > 1.2 && !down => (6, 12),
            4..=9 => (4, 10),
            _ => (5, 8),
        };
        self.plans[i] = Plan { dir, start: None, left };
    }
}

/// How fast the walking clips are played: back, standing, ahead. The clips go twice as far as the original's walk.
const WALK: [(&str, f32); 3] = [("common_102", 0.8), ("own_001", 1.), ("common_101", 0.55)];
