//! The screens over the 3D picture: the disc's own pictures at the places the original has them.
use crate::data::{Catalog, Interface, Kind};
use crate::fight::{Fight, Mode, Phase, Win, Word, LIFE, TEAM_LEVELS, WINS};
use crate::{Page, Rival, ART, FACES, MENU, PAUSE};
use anyhow::{Context, Result};
use glam::{Vec2, Vec3};
use kumite_sdk::{self as sdk, scene::Scene, Draw, Key};

const WHITE: [u8; 4] = [255; 4];
const BLACK: [u8; 4] = [0, 0, 0, 255];
/// The original's colors: 0x50 and 0x40 of 0x80 for what is not chosen, 0x58 for a partner before the fight.
const UNCHOSEN: [u8; 4] = [160, 160, 160, 255];
const HALF: [u8; 4] = [128, 128, 128, 255];
const PARTNER: [u8; 4] = [176, 176, 176, 255];
const BOX: [u8; 4] = [0, 0, 64, 160];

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

/// The select screen's rows of faces: whose they are, how far down and how far from the left the first is. The original
/// scrolls to the hidden fighters; they are a second sheet here.
const ROWS: [(&[usize], bool, f32, f32); 8] = [
    (&[14, 15], false, 48., 206.),
    (&[1, 2, 0], false, 114., 181.),
    (&[3, 4, 5], false, 180., 181.),
    (&[6, 7, 8], false, 246., 181.),
    (&[9, 10, 11], false, 312., 181.),
    (&[12, 13], false, 378., 206.),
    (&[16, 17], true, 180., 206.),
    (&[18, 19], true, 246., 206.),
];
/// Between two faces.
const APART: f32 = 51.;

fn place(id: usize) -> (usize, usize) {
    ROWS.iter().enumerate().find_map(|(r, row)| Some((r, row.0.iter().position(|&i| i == id)?))).unwrap_or_default()
}
/// The face an arrow goes to.
pub fn beside(id: usize, key: Key) -> usize {
    let (r, c) = place(id);
    let by = |n: usize, by: isize, len: usize| (n as isize + by).rem_euclid(len as isize) as usize;
    match key {
        Key::Left => ROWS[r].0[by(c, -1, ROWS[r].0.len())],
        Key::Right => ROWS[r].0[by(c, 1, ROWS[r].0.len())],
        Key::Up | Key::Down => {
            let x = ROWS[r].3 + APART * c as f32;
            let (ids, _, _, left) = ROWS[by(r, if key == Key::Up { -1 } else { 1 }, ROWS.len())];
            // (between two it goes to the left one)
            ids[((x - left) / APART - 0.1).round().clamp(0., ids.len() as f32 - 1.) as usize]
        }
        _ => id,
    }
}

/// The disc's sheet of pieces, and how wide each letter of its font is: where its ink begins, and ends.
pub struct Pieces {
    of: Interface,
    size: [f32; 2],
    letters: Vec<[f32; 2]>,
}
const PER_ROW: usize = 12;
const CELL: usize = 20;
/// The font's letters in its order; two share a cell.
const FONT: &str = "1234567890ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz@#%?&()/+*><$!";

impl Pieces {
    pub fn load(of: Interface) -> Result<Self> {
        let path = format!("assets/{}", of.file);
        let png = image::load_from_memory_with_format(&sdk::file(&path).context("no pieces")?, image::ImageFormat::Png)?.into_rgba8();
        let size = [png.width() as f32, png.height() as f32];
        let [x, y, ..] = *of.pieces.get("font").context("no letters")?;
        let ink = |n: usize| {
            let (left, top) = (x as usize + n % PER_ROW * CELL, y as usize + n / PER_ROW * CELL);
            let filled = |c: &usize| (0..CELL).any(|r| png.get_pixel((left + c) as u32, (top + r) as u32)[3] > 0);
            [(0..CELL).find(filled).unwrap_or(0) as f32, (0..CELL).rev().find(filled).unwrap_or(9) as f32 + 1.]
        };
        let letters = (0..96).map(ink).collect();
        crate::view::image(ART.pieces, &path)?;
        Ok(Self { of, size, letters })
    }
    pub fn school(&self, id: usize) -> &str {
        self.of.schools.get(id).map_or("taiyo", String::as_str)
    }
    /// A letter's cell, and its ink in it.
    fn letter(&self, c: char) -> Option<(usize, [f32; 2])> {
        let n = match c {
            '\'' => return Some((78, [0., 9.])),
            '.' => return Some((78, [10., 16.])),
            '-' => 85,
            ':' => 87,
            c => FONT.chars().position(|f| f == c)?,
        };
        Some((n, self.letters[n]))
    }
    fn wide(&self, text: &str) -> f32 {
        text.chars().map(|c| self.letter(c).map_or(9., |(_, [a, b])| b - a + 1.)).sum()
    }
}

/// The original's picture, 4:3 in the middle of the window: 512 by 480 in the menus, by 240 in a fight.
struct Screen<'a> {
    out: Vec<Draw>,
    pieces: &'a Pieces,
    unit: [f32; 2],
    from: [f32; 2],
    size: [f32; 2],
}

impl<'a> Screen<'a> {
    fn new(pieces: &'a Pieces, size: [f32; 2], lines: f32) -> Self {
        let high = size[1].min(size[0] * 0.75);
        let unit = [high / 384., high / lines];
        Self { out: vec![], pieces, unit, from: [(size[0] - 512. * unit[0]) * 0.5, (size[1] - high) * 0.5], size }
    }
    fn at(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let ([u, v], [left, top]) = (self.unit, self.from);
        [left + x * u, top + y * v, w * u, h * v]
    }
    fn rect(&mut self, at: [f32; 4], color: [u8; 4]) {
        let at = self.at(at);
        self.out.push(Draw::Rect { at, round: 0., color });
    }
    /// All of the window, beside the picture too.
    fn fill(&mut self, color: [u8; 4]) {
        self.out.push(Draw::Rect { at: [0., 0., self.size[0], self.size[1]], round: 0., color });
    }
    /// A part of a texture, `from` 0 to 1; one with a width below 0 is mirrored.
    fn image(&mut self, texture: u32, at: [f32; 4], from: [f32; 4], tint: [u8; 4]) {
        let at = self.at(at);
        self.out.push(Draw::Image { texture, at, from, tint });
    }
    fn whole(&mut self, texture: u32) {
        self.image(texture, [0., 0., 512., 480.], [0., 0., 1., 1.], WHITE);
    }
    /// A part of a piece, in its pixels.
    fn part(&mut self, name: &str, [u, v, w, h]: [f32; 4], at: [f32; 4], tint: [u8; 4]) {
        let Some(&[x, y, ..]) = self.pieces.of.pieces.get(name) else { return };
        let [wide, high] = self.pieces.size;
        self.image(ART.pieces, at, [(x + u) / wide, (y + v) / high, w / wide, h / high], tint);
    }
    fn tinted(&mut self, name: &str, x: f32, y: f32, tint: [u8; 4]) {
        let Some(&[.., w, h]) = self.pieces.of.pieces.get(name) else { return };
        self.part(name, [0., 0., w, h], [x, y, w, h], tint);
    }
    fn piece(&mut self, name: &str, x: f32, y: f32) {
        self.tinted(name, x, y, WHITE);
    }
    /// A piece with its middle at `x`.
    fn middle(&mut self, name: &str, x: f32, y: f32) {
        let wide = self.pieces.of.pieces.get(name).map_or(0., |p| p[2]);
        self.piece(name, x - wide * 0.5, y);
    }
    /// A digit of a row of them.
    fn digit(&mut self, name: &str, n: u32, x: f32, y: f32) {
        let high = self.pieces.of.pieces.get(name).map_or(0., |p| p[3]);
        self.part(name, [n as f32 * 16., 0., 16., high], [x, y, 16., high], WHITE);
    }
    /// The disc's letters; `x` is the line's left, `zoom` stretches them.
    fn text(&mut self, font: &str, text: &str, mut x: f32, y: f32, zoom: [f32; 2]) {
        for c in text.chars() {
            let Some((n, [a, b])) = self.pieces.letter(c) else {
                x += 9. * zoom[0];
                continue;
            };
            let (u, v) = ((n % PER_ROW * CELL) as f32, (n / PER_ROW * CELL) as f32);
            self.part(font, [u + a, v, b - a, 20.], [x, y, (b - a) * zoom[0], 20. * zoom[1]], WHITE);
            x += (b - a + 1.) * zoom[0];
        }
    }
    fn centered(&mut self, font: &str, text: &str, x: f32, y: f32, zoom: [f32; 2]) {
        let wide = self.pieces.wide(text) * zoom[0];
        self.text(font, text, x - wide * 0.5, y, zoom);
    }
    /// The small letters, `wide` from one to the next; as high as the original has them.
    fn small(&mut self, font: &str, text: &str, x: f32, y: f32, wide: f32) {
        // (18 of 480 lines)
        let high = 18. * 0.8 * self.unit[0] / self.unit[1];
        for (i, c) in text.bytes().enumerate().filter(|(_, c)| (33..127).contains(c)) {
            let n = f32::from(c - 32);
            self.part(font, [n % 16. * 8., (n / 16.).floor() * 8., 8., 8.], [x + i as f32 * wide, y, wide, high], WHITE);
        }
    }
    /// A word of a fight, its middle at a place, `zoom` times its pixels.
    fn word(&mut self, [u, v, w, h]: [f32; 4], x: f32, y: f32, zoom: f32) {
        let at = [x - w * zoom * 0.5, y - h * zoom * 0.5, w * zoom, h * zoom];
        self.image(ART.words, at, [u / 768., v / 256., w / 768., h / 256.], WHITE);
    }
}

/// The name the pieces have for a fighter: one of the two Akiras has more to it.
fn short(name: &str) -> String {
    name.split(' ').next().unwrap_or(name).to_lowercase()
}

pub fn draw(g: &Rival, size: [f32; 2], camera: Option<&Scene>) -> Vec<Draw> {
    let mut s = Screen::new(&g.pieces, size, if g.page == Page::Battle { 240. } else { 480. });
    match g.page {
        Page::Title => title(&mut s, g),
        Page::Mode => mode(&mut s, g),
        Page::Select(step) => select(&mut s, g, step),
        Page::Arena => arena(&mut s, g),
        Page::Versus => versus(&mut s, g),
        Page::Battle => {
            if let Some(f) = &g.game {
                if let Some(camera) = camera {
                    effects(&mut s, f, camera);
                }
                hud(&mut s, g, f);
                if g.paused {
                    let mut over = Screen::new(&g.pieces, size, 480.);
                    pause(&mut over, g, f);
                    s.out.append(&mut over.out);
                }
            }
        }
        Page::End(won) => end(&mut s, g, won),
    }
    s.out
}

fn title(s: &mut Screen, g: &Rival) {
    s.fill(BLACK);
    s.whole(ART.title);
    if (g.clock / 30).is_multiple_of(2) {
        s.centered("font_yellow", "PRESS START BUTTON", 256., 389., [0.92, 0.95]);
    }
}

fn mode(s: &mut Screen, g: &Rival) {
    s.fill(BLACK);
    s.whole(ART.menu);
    s.piece("logo", 16., 8.);
    s.piece("arcade", 144., 24.);
    s.piece("disc", 287., 24.);
    for (i, m) in MENU.iter().enumerate() {
        let (x, y) = (72. + 208. * (i / 3) as f32, 104. + 80. * (i % 3) as f32);
        s.piece(if i == g.cursor { "panel_on" } else { "panel" }, x, y);
        s.piece(&format!("icon_{}", m.look), x + 106., y + 10.);
        if m.own {
            s.centered("font_yellow", m.name, x + 55., y + 19., [0.8, 0.9]);
        } else {
            s.middle(&format!("menu_{}", m.look), x + 55., y + 18.);
        }
    }
    s.rect([24., 360., 464., 96.], BOX);
    let m = &MENU[g.cursor];
    if m.own {
        for (i, line) in m.about.iter().enumerate() {
            s.text("font", line, 32., 374. + 25. * i as f32, [1., 1.]);
        }
    } else {
        s.piece(&format!("text_{}", m.look), 32., 374.);
    }
    s.piece(&format!("picture_{}", m.look), 376., 366.);
}

/// A portrait of the select screen; its last lines fade.
fn portrait(s: &mut Screen, side: usize, texture: u32, y: f32, lines: f32, tint: [u8; 4]) {
    let (x, from, wide) = if side == 0 { (0., 0., 1.) } else { (336., 1., -1.) };
    s.image(texture, [x, y, 176., lines.min(240.)], [from, 0., wide, lines.min(240.) / 256.], tint);
    for i in 0..((lines - 240.).max(0.) / 3.) as usize {
        let t = 240. + 3. * i as f32;
        let tint = [tint[0], tint[1], tint[2], 220 - 48 * i as u8];
        s.image(texture, [x, y + t, 176., 3.], [from, t / 256., wide, 3. / 256.], tint);
    }
}

fn select(s: &mut Screen, g: &Rival, step: usize) {
    s.fill(BLACK);
    s.whole(ART.select);
    let (side, partner) = (step / 2, step % 2 == 1);
    for (k, p) in g.picks.iter().enumerate().take(side + 1) {
        let helper = partner || k < side;
        let middle = if k == 0 { 96. } else { 416. };
        if helper {
            portrait(s, k, ART.portraits + 2 * k as u32, 32., 208., HALF);
            portrait(s, k, ART.portraits + 2 * k as u32 + 1, 192., 240., WHITE);
        } else {
            portrait(s, k, ART.portraits + 2 * k as u32, 104., 255., WHITE);
        }
        // (the names' first picture is there: the original's words shimmer)
        s.middle(if helper { "partner_select" } else { "main_select" }, middle, 32.);
        let id = if helper { p.partner } else { p.id };
        s.middle(&format!("name_{:02}", id + 1), middle, 360.);
        let school = s.pieces.school(id).to_owned();
        let x = if k == 0 { 0. } else { 336. };
        s.piece(&format!("banner_{school}"), x + 8., 432.);
        s.piece(&format!("word_{school}"), x + 56., 440.);
        s.piece(&format!("school_{school}"), x + 8., 416.);
        if !helper && p.costume > 0 {
            s.small("small", &format!("COLOR {}", p.costume + 1), x + 100., 340., 10.);
        }
    }
    let now = if partner { g.picks[side].partner } else { g.picks[side].id };
    let sheet = ROWS[place(now).0].1;
    for (ids, _, y, left) in ROWS.iter().filter(|r| r.1 == sheet) {
        for (i, id) in ids.iter().enumerate() {
            let x = left + APART * i as f32;
            s.tinted(&format!("face_{:02}", id + 1), x, *y, if *id == now { WHITE } else { UNCHOSEN });
            if *id == now {
                s.piece(if side == 0 { "frame_1p" } else { "frame_2p" }, x, *y);
            }
        }
    }
    if (g.clock / 16).is_multiple_of(2) {
        for x in [221., 273.] {
            s.piece("arrow_up", x - 2., 34.);
            s.piece("arrow_down", x - 2., 443.);
        }
    }
    let who = match (side, MENU[g.cursor].mode) {
        (0, _) => "1P",
        (_, Mode::Versus) => "2P",
        _ => "COM",
    };
    s.small("small_pink", &format!("{who}  TIME {:02}", g.left()), if side == 0 { 336. } else { 196. }, if side == 0 { 22. } else { 8. }, 10.);
}

fn arena(s: &mut Screen, g: &Rival) {
    s.rect([24., 360., 464., 72.], BOX);
    s.centered("font_yellow", "STAGE SELECT", 256., 370., [1.25, 1.]);
    // (the font has no comma)
    let name = format!("< {} >", g.data.arenas[g.arena].name.replace(',', ""));
    s.centered("font", &name, 256., 400., [1., 1.]);
}

/// The two teams before a fight.
fn versus(s: &mut Screen, g: &Rival) {
    s.fill([216, 8, 8, 255]);
    // the fire turns: it is 24 pieces of 24 by 32 in the original, a square of 427 lines
    let turn = Vec2::from_angle(-(g.clock as f32) * 0.05);
    let [x, y, ..] = s.at([256., 240., 0., 0.]);
    let half = 213. * s.unit[1];
    let corners = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]].map(|c| {
        let p = turn.rotate(Vec2::from(c)) * half;
        [x + p.x, y + p.y]
    });
    s.out.push(Draw::Quad { texture: ART.fire, corners, from: [0., 0., 0.75, 1.], tint: WHITE });
    // they come in from the sides
    let away = (1. - g.clock as f32 / 14.).max(0.).powi(2) * 512.;
    let (dark, bright) = (PARTNER, WHITE);
    for (n, x, y, tint) in [(1, 24. - away, 136., dark), (3, 278. + away, 216., dark), (0, 186. - away, 34., bright), (2, 116. + away, 318., bright)] {
        let from = if n < 2 { [1., 0., -1., 127. / 128.] } else { [0., 0., 1., 127. / 128.] };
        s.image(ART.versus + n, [x, y, 210., 127.], from, tint);
        s.tinted("vs_frame", x - 10., y - 10., tint);
    }
    if g.clock > 14 {
        s.piece("vs", 188., 200.);
    }
    let name = |id: usize| format!("vs_{}", short(&g.data.fighters[id].name));
    let [a, b] = g.picks;
    s.piece(&name(a.id), 20., 48.);
    s.piece(&name(a.partner), 20., 83.);
    s.piece(&name(b.partner), 347., 374.);
    s.piece(&name(b.id), 347., 407.);
}

fn end(s: &mut Screen, g: &Rival, won: bool) {
    s.fill(BLACK);
    s.whole(ART.menu);
    s.image(ART.portraits, [168., 96., 176., 240.], [0., 0., 1., 240. / 256.], WHITE);
    if won {
        s.centered("font_yellow", "CONGRATULATIONS!", 256., 40., [1.5, 1.5]);
        s.middle(&format!("name_{:02}", g.picks[0].id + 1), 256., 340.);
        s.centered("font", "has beaten every school", 256., 410., [1., 1.]);
    } else {
        // `continue?`, and below it the digits from 1, eight in a row
        s.image(ART.go_on, [128., 340., 256., 34.], [0., 0., 1., 34. / 128.], WHITE);
        let n = (g.left().min(9) + 9) % 10;
        let from = [(n % 8) as f32 / 8., (34. + 36. * (n / 8) as f32) / 128., 1. / 8., 36. / 128.];
        s.image(ART.go_on, [240., 384., 32., 36.], from, WHITE);
    }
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
        let wide = 0.6 + 2.3 * b.size;
        let tint = if b.owner == 0 { [255, 190, 120] } else { [120, 190, 255] };
        light(b.at, wide, [832., 0., 64., 32.], tint);
        light(b.at, wide * 1.4, [704. - 192. + 64. * (b.age / 3 % 4) as f32, 0., 64., 32.], tint);
        for k in 1..4 {
            light(b.at - b.way * 2. * k as f32, wide * (1. - 0.2 * k as f32), [832., 0., 64., 32.], tint.map(|c| c / 3));
        }
    }
}

/// The bars and the gauges, each where the original's list has it, in its order.
fn hud(s: &mut Screen, g: &Rival, f: &Fight) {
    let whole = [0., 0., 1., 38. / 40.];
    for (i, p) in f.fighters.iter().enumerate() {
        let left = i == 0;
        let pick = g.picks[i];
        let face = |id: usize| FACES + 2 * id as u32 + i as u32;
        s.image(face(pick.id), [if left { 7. } else { 469. }, 8., 32., 38.], whole, WHITE);
        // the life runs out towards the middle; what was just lost is red
        let wide = |life: i32| (168. * life.clamp(0, LIFE) as f32 / LIFE as f32).ceil();
        let start = |w: f32| if left { 231. - w } else { 279. };
        let lost = wide(g.shown[i]);
        s.rect([start(lost), 34., lost, 8.], [248, 0, 0, 255]);
        let w = wide(p.life);
        let shimmer = (f.ticks / 4 % 4 * 8) as f32;
        s.part(if left { "life_left" } else { "life_right" }, [if left { 168. - w } else { 0. }, shimmer, w, 8.], [start(w), 34., w, 8.], WHITE);
    }
    for (name, x, y) in [
        ("clock_right", 262., 8.),
        ("clock_left", 215., 18.),
        ("badge_right", 448., 24.),
        ("bar_right", 446., 32.),
        ("bar_right_bottom", 294., 42.),
        ("bar_right_top", 294., 32.),
        ("bar_middle_bottom", 279., 42.),
        ("bar_middle_top", 279., 32.),
        ("badge_left", 39., 24.),
        ("bar_middle", 231., 32.),
        ("bar_left_bottom", 63., 42.),
        ("bar_left_top", 63., 32.),
        ("bar_left", 39., 32.),
        ("vigor_right_bottom", 400., 224.),
        ("vigor_right_top", 400., 214.),
        ("vigor_right_end", 384., 214.),
        ("vigor_left_end", 112., 214.),
        ("vigor_left_bottom", 40., 224.),
        ("vigor_left_top", 40., 214.),
    ] {
        s.piece(name, x, y);
    }
    for (i, p) in f.fighters.iter().enumerate() {
        let left = i == 0;
        let pick = g.picks[i];
        for k in 0..WINS {
            let k = usize::from(k);
            let (x, y) = (if left { 188. - 24. * k as f32 } else { 308. + 24. * k as f32 }, 48.);
            match f.won[i].get(k) {
                None => s.piece("round", x, y),
                Some(how) => {
                    let name = match how {
                        Win::Victory => "won",
                        Win::Perfect => "won_perfect",
                        Win::Team => "won_team",
                        Win::Time => "won_time",
                        Win::Vigor => "won_vigor",
                    };
                    s.piece(name, x - 4., y);
                }
            }
        }
        let school = format!("badge_{}", s.pieces.school(pick.id));
        s.piece(&school, if left { 36. } else { 448. }, 28.);
        s.piece(&format!("down_{}", short(&g.data.fighters[pick.id].name)), if left { 8. } else { 478. }, 48.);
        let face = FACES + 2 * pick.partner as u32 + i as u32;
        let x = if left { 8. } else { 471. };
        if p.gauge >= TEAM_LEVELS * 100 {
            s.image(face, [x, 194., 32., 38.], whole, WHITE);
        } else {
            s.piece(&format!("static_{}", f.ticks / 2 % 4), x, 194.);
        }
        // the vigor gauge: its level, and the part of the next one
        let (level, full) = (p.gauge / 100, p.gauge >= 900);
        let w = if full { 72. } else { (72. * (p.gauge % 100) as f32 / 100.).round() };
        let x = if left { 40. } else { 472. - w };
        // (each level has five pictures of its color)
        let shimmer = ((level.clamp(0, 9) as u32 * 5 + f.ticks / 4 % 5) * 8) as f32;
        s.part(if left { "vigor_left" } else { "vigor_right" }, [if left { 0. } else { 72. - w }, shimmer, w, 8.], [x, 216., w, 8.], WHITE);
        s.digit("levels", level.clamp(0, 9) as u32, if left { 116. } else { 380. }, 213.);
        if full {
            s.piece("max", if left { 41. } else { 423. }, 202.);
        } else if level >= TEAM_LEVELS {
            s.piece(&format!("ready_{}", f.ticks / 2 % 5), if left { 41. } else { 391. }, 202.);
        }
        let other = &f.fighters[1 - i];
        if other.combo > 1 {
            let x = if left { 60. } else { 376. };
            let n = u32::from(other.combo);
            if n > 9 {
                s.digit("digits", n / 10 % 10, x - 16., 74.);
            }
            s.digit("digits", n % 10, x, 74.);
            s.word(word::HIT, x + 50., 88., 1.);
            // the damage, below the bar of who took it
            let damage = other.taken.to_string();
            let from = if left { 432. - 15. * damage.len() as f32 } else { 80. };
            for (k, c) in damage.bytes().enumerate() {
                s.part("score", [f32::from(c - b'0') * 16., 0., 15., 15.], [from + 15. * k as f32, 48., 15., 10.], WHITE);
            }
        }
    }
    if f.mode == Mode::Training {
        s.small("small_pink", "TRAINING", 336., 12., 10.);
    } else {
        let n = f.time.div_ceil(60).min(99);
        s.digit("digits", n / 10, 240., 16.);
        s.digit("digits", n % 10, 256., 16.);
    }
    if f.mode == Mode::Watch && (f.clock / 30).is_multiple_of(2) {
        s.small("small_pink", "PRESS START", 336., 12., 10.);
    }
    if let Some((w, side, at)) = f.word
        && f.ticks - at < 60
    {
        let word = match w {
            Word::First => word::FIRST,
            Word::Counter => word::COUNTER,
            Word::Burning => word::BURNING,
            Word::Team => word::TEAM,
        };
        let slide = (1. - (f.ticks - at) as f32 / 8.).max(0.) * 150.;
        s.word(word, if side == 0 { 104. - slide } else { 408. + slide }, 112., 1.);
    }
    match f.phase {
        Phase::Intro if f.clock < 110 => {
            // the last round that can be: nobody is ahead
            if f.wins == [1, 1] || f.round > 2 {
                s.word(word::FINAL, 256., 84., 1.);
                s.word(word::ROUND, 256., 134., 1.);
            } else {
                s.word(word::ROUND, 226., 110., 1.);
                s.word(word::NUMBERS[usize::from(f.round.clamp(1, 2)) - 1], 392., 110., 1.);
            }
        }
        Phase::Intro => s.word(word::FIGHT, 256., 110., 1. + (118. - f.clock.min(118) as f32) * 0.1),
        Phase::Over(won) if f.clock < 130 => match won {
            None => s.word(word::DRAW, 256., 110., 1.5),
            Some(i) if f.fighters[1 - i].life > 0 => s.word(word::TIME, 256., 110., 1.4),
            _ => s.word(word::KO, 256., 110., 1.5),
        },
        Phase::Over(Some(i)) => {
            let name = short(&g.data.fighters[g.picks[i].id].name).to_uppercase();
            s.centered("font_yellow", &format!("{name} WINS!"), 256., 100., [1.75, 0.9]);
        }
        _ => {}
    }
}

/// A command, its directions drawn: the disc's letters have only two of the arrows.
fn command(s: &mut Screen, name: &str, x: f32, y: f32) {
    let end = name.find(|c: char| !c.is_ascii_digit()).unwrap_or(name.len());
    let unit = s.unit[1];
    for (i, c) in name.bytes().take(end).enumerate() {
        // as on the number keys: 5 is the middle
        let [mx, my, ..] = s.at([x + 6. + 12. * i as f32, y + 9., 0., 0.]);
        let (n, mid) = (f32::from(c - b'1'), Vec2::new(mx, my));
        let Some(to) = Vec2::new(n % 3. - 1., 1. - (n / 3.).floor()).try_normalize() else { continue };
        let side = to.perp();
        let mut shape = |points: &[(f32, f32)]| {
            let corners = points.iter().map(|&(a, b)| (mid + (to * a + side * b) * unit).into()).collect();
            s.out.push(Draw::Polygon { corners, color: WHITE });
        };
        shape(&[(-6., -1.4), (1., -1.4), (1., 1.4), (-6., 1.4)]);
        shape(&[(0., -4.8), (6.5, 0.), (0., 4.8)]);
    }
    s.small("small", &name[end..], x + 12. * end as f32 + 2., y, 8.);
}

fn pause(s: &mut Screen, g: &Rival, f: &Fight) {
    s.fill([0, 0, 0, 150]);
    s.centered("font_yellow", "PAUSE", 80., 100., [1.5, 1.5]);
    for (i, name) in PAUSE.iter().enumerate() {
        let y = 160. + 44. * i as f32;
        s.part(if i == g.choice { "panel_on" } else { "panel" }, [0., 0., 100., 64.], [4., y, 152., 40.], WHITE);
        s.centered(if i == g.choice { "font_yellow" } else { "font" }, name, 80., y + 10., [0.9, 1.]);
    }
    // the moves of the one who paused
    let who = usize::from(g.pauser == 1 && f.mode == Mode::Versus);
    let kit = &f.fighters[who].kit;
    s.rect([164., 24., 340., 432.], BOX);
    s.text("font_yellow", &g.data.fighters[g.picks[who].id].name, 176., 30., [1., 1.]);
    for (i, (name, about)) in moves(kit).iter().take(22).enumerate() {
        let y = 56. + 18. * i as f32;
        command(s, name, 176., y);
        s.small("small_pink", about, 496. - 8. * about.len() as f32, y, 8.);
    }
}

/// The commands to show, each once, those of two strengths together.
fn moves(kit: &crate::data::Kit) -> Vec<(String, &'static str)> {
    let mut out: Vec<(String, &str)> = vec![];
    // (one that follows another by itself has no name)
    for m in kit.moves.iter().filter(|m| !m.name.is_empty()) {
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
    out.push(("LP+LK / HP+HK".into(), "call the partner"));
    out.push(("LK+HK".into(), "step aside"));
    out
}

/// The files of a fighter's big portrait, and of the one before a fight.
pub fn portrait_file(id: usize) -> String {
    format!("assets/textures/images/selp2_{:02}.png", id * 3)
}
pub fn versus_file(id: usize) -> String {
    format!("assets/textures/images/vs{:02}.png", id + 1)
}
pub fn face(data: &Catalog, id: usize, side: usize) -> String {
    format!("assets/{}", data.fighters[id].faces[side])
}

#[test]
fn every_fighter_has_one_face_to_choose() {
    let mut ids: Vec<_> = ROWS.iter().flat_map(|r| r.0).copied().collect();
    ids.sort_unstable();
    assert!(ids.into_iter().eq(0..crate::data::COUNT));
    // every one is reached with the arrows, and none leads out
    let mut seen = vec![0];
    let mut next = 0;
    while let Some(&id) = seen.get(next) {
        next += 1;
        for key in [Key::Left, Key::Right, Key::Up, Key::Down] {
            let to = beside(id, key);
            if !seen.contains(&to) {
                seen.push(to);
            }
        }
    }
    assert_eq!(seen.len(), crate::data::COUNT);
}
