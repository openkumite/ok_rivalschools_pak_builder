//! The screens over the 3D picture: the disc's own title, portraits, words and sparks, and the engine's letters.
use crate::data::{Catalog, Kind, COUNT};
use crate::fight::{Act, Fight, Mode, Phase, Word, LIFE};
use crate::{Page, Rival, ART, FACES, MENU, PAUSE};
use glam::{Vec2, Vec3};
use kumite_sdk::{scene::Scene, Align, Draw, Row};

const WHITE: [u8; 4] = [255, 255, 255, 255];
const YELLOW: [u8; 4] = [255, 214, 40, 255];
const RED: [u8; 4] = [226, 34, 40, 255];
const BLUE: [u8; 4] = [30, 96, 224, 255];
const SHADE: [u8; 4] = [8, 8, 24, 200];
const GREY: [u8; 4] = [168, 172, 190, 255];
const SIDES: [[u8; 4]; 2] = [RED, BLUE];

/// The words of the disc's sheet, in its pixels.
mod word {
    pub const ROUND: [f32; 4] = [256., 2., 255., 46.];
    pub const FINAL: [f32; 4] = [256., 52., 192., 46.];
    pub const FIGHT: [f32; 4] = [256., 98., 192., 46.];
    pub const NUMBERS: [[f32; 4]; 2] = [[266., 148., 26., 44.], [302., 148., 50., 44.]];
    pub const KO: [f32; 4] = [256., 196., 128., 43.];
    pub const HIT: [f32; 4] = [384., 208., 64., 12.];
    pub const TIME: [f32; 4] = [512., 32., 192., 32.];
    pub const DRAW: [f32; 4] = [640., 64., 128., 32.];
    pub const FIRST: [f32; 4] = [512., 64., 128., 12.];
    pub const COUNTER: [f32; 4] = [512., 80., 128., 12.];
    pub const BURNING: [f32; 4] = [512., 96., 128., 24.];
    pub const TEAM: [f32; 4] = [640., 96., 128., 24.];
}

/// The screen as 1280×720 in its middle.
struct Screen {
    out: Vec<Draw>,
    scale: f32,
    left: f32,
    size: [f32; 2],
}

impl Screen {
    fn at(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let s = self.scale;
        [self.left + x * s, self.top() + y * s, w * s, h * s]
    }
    fn top(&self) -> f32 {
        (self.size[1] - 720. * self.scale) * 0.5
    }
    fn rect(&mut self, at: [f32; 4], color: [u8; 4]) {
        let at = self.at(at);
        self.out.push(Draw::Rect { at, round: 0., color });
    }
    fn frame(&mut self, at: [f32; 4], width: f32, color: [u8; 4]) {
        let at = self.at(at);
        self.out.push(Draw::Frame { at, round: 0., width: width * self.scale, color });
    }
    /// A bar cut aslant, as the original's life bars are.
    fn slant(&mut self, [x, y, w, h]: [f32; 4], lean: f32, color: [u8; 4]) {
        let corner = |x: f32, y: f32| {
            let [x, y, ..] = self.at([x, y, 0., 0.]);
            [x, y]
        };
        let corners = vec![corner(x + lean, y), corner(x + w + lean, y), corner(x + w, y + h), corner(x, y + h)];
        self.out.push(Draw::Polygon { corners, color });
    }
    fn image(&mut self, texture: u32, at: [f32; 4], tint: [u8; 4]) {
        let at = self.at(at);
        self.out.push(Draw::Image { texture, at, from: [0., 0., 1., 1.], tint });
    }
    fn whole(&mut self, texture: u32, tint: [u8; 4]) {
        let [w, h] = self.size;
        // the picture covers the window
        let (iw, ih) = if w / h > 512. / 480. { (1., 512. / 480. * h / w) } else { (480. / 512. * w / h, 1.) };
        let from = [(1. - iw) * 0.5, (1. - ih) * 0.5, iw, ih];
        self.out.push(Draw::Image { texture, at: [0., 0., w, h], from, tint });
    }
    fn text(&mut self, text: &str, x: f32, y: f32, size: f32, align: Align, color: [u8; 4]) {
        let [x, y, ..] = self.at([x, y, 0., 0.]);
        let (size, d) = (size * self.scale, 2. * self.scale);
        for (at, color) in [([x + d, y + d], [0, 0, 0, color[3] / 2]), ([x, y], color)] {
            self.out.push(Draw::Text { text: text.into(), at, size, align, row: Row::Middle, mono: false, color });
        }
    }
    /// A word of the disc, its middle at a place, `zoom` times its pixels.
    fn word(&mut self, [u, v, w, h]: [f32; 4], x: f32, y: f32, zoom: f32) {
        let at = self.at([x - w * zoom * 0.5, y - h * zoom * 0.5, w * zoom, h * zoom]);
        let from = [u / 768., v / 256., w / 768., h / 256.];
        self.out.push(Draw::Image { texture: ART.words, at, from, tint: WHITE });
    }
    fn digits(&mut self, n: u32, x: f32, y: f32, zoom: f32) {
        let text = n.to_string();
        for (i, c) in text.bytes().enumerate() {
            let x = x + (i as f32 - (text.len() - 1) as f32 * 0.5) * 15. * zoom;
            self.word([f32::from(c - b'0') * 16., 112., 16., 24.], x, y, zoom);
        }
    }
}

pub fn draw(g: &Rival, size: [f32; 2], camera: Option<&Scene>) -> Vec<Draw> {
    let scale = (size[1] / 720.).min(size[0] / 960.);
    let mut s = Screen { out: vec![], scale, left: (size[0] - 1280. * scale) * 0.5, size };
    match g.page {
        Page::Title => title(&mut s, g),
        Page::Mode => mode(&mut s, g),
        Page::Select(step) => select(&mut s, g, step),
        Page::Arena => arena(&mut s, g),
        Page::Battle => {
            if let Some(f) = &g.game {
                if let Some(camera) = camera {
                    effects(&mut s, f, camera);
                }
                hud(&mut s, g, f);
                if g.paused {
                    pause(&mut s, g, f);
                }
            }
        }
        Page::End(won) => end(&mut s, g, won),
    }
    s.out
}

fn title(s: &mut Screen, g: &Rival) {
    s.rect([-2000., -2000., 6000., 6000.], [0, 0, 0, 255]);
    s.image(ART.title, [256., 0., 768., 720.], WHITE);
    if (g.clock / 30).is_multiple_of(2) {
        s.text("PRESS START", 640., 698., 30., Align::Center, WHITE);
    }
}

fn mode(s: &mut Screen, g: &Rival) {
    s.whole(ART.menu, [150, 150, 170, 255]);
    s.text("SELECT MODE", 640., 130., 52., Align::Center, YELLOW);
    for (i, (name, about)) in MENU.iter().enumerate() {
        let y = 250. + 84. * i as f32;
        let on = i == g.cursor;
        s.slant([360., y - 32., 540., 64.], 20., if on { RED } else { SHADE });
        s.text(name, 410., y, 32., Align::Left, if on { WHITE } else { GREY });
        if on {
            s.text(about, 640., 680., 24., Align::Center, WHITE);
        }
    }
}

fn select(s: &mut Screen, g: &Rival, step: usize) {
    s.whole(ART.menu, [110, 110, 140, 255]);
    let side = step / 2;
    let partner = step % 2 == 1;
    let who = if side == 0 {
        "PLAYER 1"
    } else if g.cursor == 2 {
        "PLAYER 2"
    } else {
        "OPPONENT"
    };
    s.text(&format!("{who}: {}", if partner { "CHOOSE A PARTNER" } else { "CHOOSE A FIGHTER" }), 640., 52., 36., Align::Center, SIDES[side]);
    s.text(&g.left().to_string(), 640., 98., 32., Align::Center, WHITE);
    for i in 0..COUNT {
        let (x, y) = (453. + (i % 5) as f32 * 76., 134. + (i / 5) as f32 * 92.);
        s.rect([x, y, 70., 86.], SHADE);
        s.image(FACES + i as u32, [x + 1., y + 1., 68., 84.], WHITE);
        for (k, p) in g.picks.iter().enumerate().take(side + 1) {
            let (main, helper) = (p.id == i, p.partner == i && (step > 2 * k));
            if main || helper {
                let color = if k == side && partner == helper { YELLOW } else { SIDES[k] };
                s.frame([x - 2. + 3. * k as f32, y - 2. + 3. * k as f32, 74. - 6. * k as f32, 90. - 6. * k as f32], 4., color);
            }
        }
    }
    for (k, p) in g.picks.iter().enumerate().take(side + 1) {
        let x = if k == 0 { 172. } else { 840. };
        s.slant([x, 134., 256., 362.], 12., [SIDES[k][0] / 2, SIDES[k][1] / 2, SIDES[k][2] / 2, 200]);
        s.image(ART.portraits + k as u32, [x + 6., 136., 246., 358.], WHITE);
        let costume = if p.costume > 0 { format!("  {}", p.costume + 1) } else { String::new() };
        s.text(&format!("{}{costume}", g.data.fighters[p.id].name), x + 128., 526., 30., Align::Center, WHITE);
        if step > 2 * k {
            s.image(FACES + p.partner as u32, [x + 20., 552., 60., 75.], WHITE);
            s.text(&format!("with {}", g.data.fighters[p.partner].name), x + 92., 590., 24., Align::Left, GREY);
        }
    }
    s.text("Arrows: choose    1 / 2: costume    4 or Start: confirm    Back: return", 640., 684., 22., Align::Center, GREY);
}

fn arena(s: &mut Screen, g: &Rival) {
    s.rect([-2000., 0., 6000., 96.], SHADE);
    s.text("SELECT ARENA", 640., 48., 44., Align::Center, YELLOW);
    s.rect([-2000., 590., 6000., 130.], SHADE);
    s.text(&g.data.arenas[g.arena].name, 640., 634., 38., Align::Center, WHITE);
    let names = g.picks.map(|p| g.data.fighters[p.id].name.as_str());
    s.text(&format!("<    {} VS {}    >", names[0], names[1]), 640., 684., 24., Align::Center, GREY);
}

fn end(s: &mut Screen, g: &Rival, won: bool) {
    s.whole(ART.menu, [120, 120, 150, 255]);
    s.image(ART.portraits, [465., 100., 350., 509.], WHITE);
    let name = &g.data.fighters[g.picks[0].id].name;
    let (line, color) = if won { ("CONGRATULATIONS", YELLOW) } else { ("CONTINUE?", RED) };
    s.text(line, 640., 60., 52., Align::Center, color);
    let line = if won { format!("{name} has beaten every school") } else { g.left().to_string() };
    s.text(&line, 640., 644., 36., Align::Center, WHITE);
    let keys = if won { "Press Start" } else { "Start: fight again    Back: title" };
    s.text(keys, 640., 692., 22., Align::Center, GREY);
}

/// The sparks and shots, where the camera sees them.
fn effects(s: &mut Screen, f: &Fight, camera: &Scene) {
    let [w, h] = s.size;
    let eye = Vec3::from(camera.eye);
    let ahead = (Vec3::from(camera.target) - eye).normalize_or_zero();
    let side = ahead.cross(Vec3::Y).normalize_or_zero();
    let up = side.cross(ahead);
    let zoom = h * 0.5 / (camera.fov * 0.5).tan();
    // `cell`: the picture's place in the sheet of 1024×128
    let mut light = |at: Vec3, wide: f32, cell: [f32; 4], tint: [u8; 3]| {
        let v = at - eye;
        let z = v.dot(ahead);
        if z < 0.2 {
            return;
        }
        let (x, y) = (w * 0.5 + v.dot(side) * zoom / z, h * 0.5 - v.dot(up) * zoom / z);
        let r = wide * 0.5 * zoom / z;
        let tall = r * cell[3] / cell[2] * 2.;
        let from = [cell[0] / 1024., cell[1] / 128., cell[2] / 1024., cell[3] / 128.];
        s.out.push(Draw::Light { texture: ART.sparks, at: [x - r, y - tall, 2. * r, 2. * tall], from, tint });
    };
    for p in &f.sparks {
        let n = (p.age / 4).min(3) as f32;
        let wide = if p.big { 1.1 } else { 0.7 };
        if p.guard {
            light(p.at, wide * 0.8, [512. + 64. * n, 0., 64., 32.], [90, 170, 255]);
        } else {
            light(p.at, wide, [64. * n, 0., 64., 32.], [255, 255, 255]);
        }
    }
    for b in &f.bolts {
        let wide = if b.strong { 1.3 } else { 0.85 };
        let tint = if b.owner == 0 { [255, 190, 120] } else { [120, 190, 255] };
        light(b.at, wide, [832., 0., 64., 32.], tint);
        light(b.at, wide * 1.4, [704. - 192. + 64. * (b.age / 3 % 4) as f32, 0., 64., 32.], tint);
        for k in 1..4 {
            light(b.at - b.way * 2. * k as f32, wide * (1. - 0.2 * k as f32), [832., 0., 64., 32.], tint.map(|c| c / 3));
        }
    }
}

fn hud(s: &mut Screen, g: &Rival, f: &Fight) {
    for (i, p) in f.fighters.iter().enumerate() {
        let pick = g.picks[i];
        let left = i == 0;
        // the life runs out towards the middle of the screen's edge
        let (x, lean) = if left { (232., -10.) } else { (712., 10.) };
        let wide = 336.;
        s.slant([x - 4., 38., wide + 8., 30.], lean, [0, 0, 0, 220]);
        s.slant([x, 42., wide, 22.], lean, [120, 16, 20, 255]);
        let mut bar = |life: i32, color: [u8; 4]| {
            let part = wide * life.clamp(0, LIFE) as f32 / LIFE as f32;
            s.slant([if left { x + wide - part } else { x }, 42., part, 22.], lean, color);
        };
        bar(g.shown[i], [255, 255, 255, 220]);
        bar(p.life, if p.life * 4 < LIFE { [255, 120, 30, 255] } else { YELLOW });
        let (face, helper) = if left { (168., 172.) } else { (1056., 1076.) };
        s.rect([face - 2., 26., 60., 74.], SIDES[i]);
        s.image(FACES + pick.id as u32, [face, 28., 56., 70.], WHITE);
        s.image(FACES + pick.partner as u32, [helper, 104., 32., 40.], [200, 200, 200, 255]);
        let (at, align) = if left { (236., Align::Left) } else { (1044., Align::Right) };
        s.text(&g.data.fighters[pick.id].name, at, 86., 24., align, WHITE);
        for k in 0..crate::fight::WINS {
            let x = if left { 548. - 24. * f32::from(k) } else { 716. + 24. * f32::from(k) };
            s.slant([x, 78., 16., 16.], 0., [0, 0, 0, 220]);
            if f.wins[i] > k {
                s.slant([x + 2., 80., 12., 12.], 0., YELLOW);
            }
        }
        // the vigor gauge: its levels, and the part of the next one
        let (x, number) = if left { (212., 186.) } else { (868., 1094.) };
        s.slant([x - 3., 669., 206., 20.], lean, [0, 0, 0, 220]);
        let (level, part) = (p.gauge / 100, if p.gauge >= 900 { 1. } else { (p.gauge % 100) as f32 / 100. });
        let part = 200. * part;
        s.slant([if left { x } else { x + 200. - part }, 672., part, 14.], lean, [60, 200, 255, 255]);
        s.digits(level as u32, number, 676., 1.8);
        s.text("VIGOR", if left { x } else { x + 200. }, 652., 20., align, WHITE);
        let other = &f.fighters[1 - i];
        if other.combo > 1 {
            let x = if left { 250. } else { 1030. };
            s.digits(u32::from(other.combo), x - 30., 220., 2.4);
            s.word(word::HIT, x + 60., 226., 1.8);
            s.text(&format!("{} damage", other.taken), x + 10., 266., 22., Align::Center, WHITE);
        }
    }
    if f.mode == Mode::Training {
        s.text("TRAINING", 640., 56., 26., Align::Center, YELLOW);
    } else {
        s.digits(f.time.div_ceil(60), 640., 58., 2.6);
    }
    if let Some((w, side, at)) = f.word
        && f.ticks - at < 60
    {
        let (word, y) = match w {
            Word::First => (word::FIRST, 180.),
            Word::Counter => (word::COUNTER, 180.),
            Word::Burning => (word::BURNING, 180.),
            Word::Team => (word::TEAM, 180.),
        };
        let slide = (1. - (f.ticks - at) as f32 / 8.).max(0.) * 300.;
        s.word(word, if side == 0 { 330. - slide } else { 950. + slide }, y, 2.);
    }
    match f.phase {
        Phase::Intro if f.clock < 110 => {
            // the last round that can be: nobody is ahead
            if f.wins == [1, 1] || f.round > 2 {
                s.word(word::FINAL, 640., 270., 2.2);
                s.word(word::ROUND, 640., 380., 2.2);
            } else {
                s.word(word::ROUND, 570., 330., 2.4);
                s.word(word::NUMBERS[usize::from(f.round.clamp(1, 2)) - 1], 960., 330., 2.4);
            }
        }
        Phase::Intro => s.word(word::FIGHT, 640., 330., 2.6 + (118. - f.clock.min(118) as f32) * 0.3),
        Phase::Over(won) if f.clock < 130 => match won {
            None => s.word(word::DRAW, 640., 330., 3.),
            Some(i) if f.fighters[1 - i].life > 0 => s.word(word::TIME, 640., 330., 3.),
            _ => s.word(word::KO, 640., 330., 3.4),
        },
        Phase::Over(Some(i)) => {
            let name = g.data.fighters[g.picks[i].id].name.to_uppercase();
            s.text(&format!("{name} WINS"), 640., 330., 64., Align::Center, YELLOW);
        }
        _ => {}
    }
    if f.mode == Mode::Watch && (f.clock / 30).is_multiple_of(2) {
        s.text("PRESS START", 640., 610., 30., Align::Center, WHITE);
    }
    if f.fighters.iter().any(|p| p.act == Act::Team) {
        s.rect([-2000., 0., 6000., 14.], [0, 0, 0, 255]);
        s.rect([-2000., 706., 6000., 14.], [0, 0, 0, 255]);
    }
}

/// A command, its directions drawn: the engine's letters have no arrows.
fn command(s: &mut Screen, name: &str, x: f32, y: f32) {
    let end = name.find(|c: char| !c.is_ascii_digit()).unwrap_or(name.len());
    for (i, c) in name.bytes().take(end).enumerate() {
        // as on the number keys: 5 is the middle
        let (n, mid) = (f32::from(c - b'1'), Vec2::new(x + 10. + 22. * i as f32, y));
        let Some(to) = Vec2::new(n % 3. - 1., 1. - (n / 3.).floor()).try_normalize() else { continue };
        let side = to.perp();
        let mut shape = |points: &[(f32, f32)]| {
            let corners = points.iter().map(|&(a, b)| mid + to * a + side * b).map(|p| s.at([p.x, p.y, 0., 0.])).map(|[x, y, ..]| [x, y]).collect();
            s.out.push(Draw::Polygon { corners, color: WHITE });
        };
        shape(&[(-8., -1.8), (1., -1.8), (1., 1.8), (-8., 1.8)]);
        shape(&[(0., -6.), (8., 0.), (0., 6.)]);
    }
    let x = x + 22. * end as f32;
    s.text(&name[end..].replace('+', " + "), x, y, 20., Align::Left, WHITE);
}

fn pause(s: &mut Screen, g: &Rival, f: &Fight) {
    s.rect([-2000., -2000., 6000., 6000.], [0, 0, 0, 150]);
    s.text("PAUSE", 330., 170., 56., Align::Center, YELLOW);
    for (i, name) in PAUSE.iter().enumerate() {
        let y = 280. + 70. * i as f32;
        let on = i == g.choice;
        s.slant([176., y - 26., 300., 52.], 14., if on { RED } else { SHADE });
        s.text(name, 330., y, 28., Align::Center, if on { WHITE } else { GREY });
    }
    // the moves of the one who paused
    let who = usize::from(g.pauser == 1 && f.mode == Mode::Versus);
    let kit = &f.fighters[who].kit;
    s.rect([510., 110., 600., 540.], SHADE);
    s.text(&g.data.fighters[g.picks[who].id].name, 810., 140., 30., Align::Center, SIDES[who]);
    for (i, (name, about)) in moves(kit).iter().take(20).enumerate() {
        let y = 190. + 22. * i as f32;
        command(s, name, 530., y);
        s.text(about, 1094., y, 18., Align::Right, GREY);
    }
}

/// The commands to show, each once, those of two strengths together.
fn moves(kit: &crate::data::Kit) -> Vec<(String, &'static str)> {
    let mut out: Vec<(String, &str)> = vec![];
    for m in &kit.moves {
        let about = match (m.kind, m.levels, m.from[2] && !m.from[0]) {
            (Kind::Throw, _, true) => "throw in the air",
            (Kind::Throw, ..) if m.from[1] && !m.from[0] => "throw while crouching",
            (Kind::Throw, ..) => "throw",
            (Kind::Special, 1.., true) => "burning vigor, in the air",
            (Kind::Special, 1.., _) => "burning vigor attack",
            (Kind::Special, _, true) => "special, in the air",
            (Kind::Special, ..) => "special",
            _ => continue,
        };
        let name = m.name.replace("+LP", "+P").replace("+HP", "+P").replace("+LK", "+K").replace("+HK", "+K");
        let name = if m.kind == Kind::Throw && m.command.motion.is_empty() { m.name.clone() } else { name };
        if !out.contains(&(name.clone(), about)) {
            out.push((name, about));
        }
    }
    out.push(("LP+LK / HP+HK".into(), "call the partner, two levels"));
    out.push(("LK+HK".into(), "step aside"));
    out
}

/// The files of a fighter's big portrait.
pub fn portrait(id: usize) -> String {
    format!("assets/textures/images/selp2_{:02}.png", id * 3)
}
pub fn face(data: &Catalog, id: usize) -> String {
    format!("assets/{}", data.fighters[id].faces[0])
}
