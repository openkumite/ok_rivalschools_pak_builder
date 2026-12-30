//! Rival Schools for OpenKumite. Everything it shows and plays is from the player's own disc.
#![cfg_attr(not(feature = "game"), allow(dead_code))]
mod command;
pub mod data;
pub mod fight;
mod ui;
mod view;

use anyhow::{bail, Result};
use data::{Catalog, Kit, Pick, COUNT};
use fight::{Cue, Fight, Mode, LIFE};
use kumite_sdk::{self as sdk, Game, Input, Key, MusicFile, SoundFile, TouchButton, TouchPlace};
use std::sync::Arc;

/// An entry of the main menu: the original's own, or one with words of this game beside the original's picture.
struct Entry {
    mode: Mode,
    look: &'static str,
    own: bool,
    name: &'static str,
    about: [&'static str; 3],
}
const MENU: [Entry; 5] = [
    Entry { mode: Mode::Arcade, look: "game", own: false, name: "", about: [""; 3] },
    Entry { mode: Mode::Versus, look: "versus", own: false, name: "", about: [""; 3] },
    Entry { mode: Mode::Cpu, look: "option", own: true, name: "VS COM", about: ["Choose both teams and", "the stage and fight", "against the computer."] },
    Entry { mode: Mode::Training, look: "training", own: false, name: "", about: [""; 3] },
    Entry { mode: Mode::Watch, look: "extra", own: true, name: "WATCH", about: ["Lean back:", "the computer plays", "both teams."] },
];
const PAUSE: [&str; 3] = ["RESUME", "SELECT", "TITLE"];
/// The matches of the arcade mode; the last two are always Raizo and Hyo.
const LADDER: usize = 8;
const BOSSES: [usize; 2] = [14, 15];
/// The seconds to choose or to go on.
const WAIT: u32 = 20;

/// The numbers of the pictures.
struct Art {
    title: u32,
    menu: u32,
    sparks: u32,
    words: u32,
    pieces: u32,
    select: u32,
    fire: u32,
    go_on: u32,
    /// Each side's fighter and its partner.
    portraits: u32,
    versus: u32,
}
const ART: Art = Art { title: 1, menu: 2, sparks: 3, words: 4, pieces: 5, select: 6, fire: 7, go_on: 8, portraits: 10, versus: 14 };
/// The faces beside the bars, each for the left and for the right.
const FACES: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Title,
    Mode,
    /// Each side's fighter, then its partner.
    Select(usize),
    Arena,
    /// The two teams, before the fight.
    Versus,
    Battle,
    /// After the arcade mode: won, or lost and asked to go on.
    End(bool),
}

struct Rival {
    data: Catalog,
    pieces: ui::Pieces,
    view: view::View,
    page: Page,
    cursor: usize,
    picks: [Pick; 2],
    arena: usize,
    clock: u32,
    game: Option<Fight>,
    kits: Vec<(Pick, Arc<Kit>)>,
    /// The life the bars still show, running after the real one.
    shown: [i32; 2],
    bout: usize,
    ladder: Vec<usize>,
    paused: bool,
    pauser: u8,
    choice: usize,
    /// The portraits that are loaded.
    portraits: [Option<usize>; 4],
    faced: [Option<usize>; 4],
    tune: Option<usize>,
}

fn cycle(n: usize, by: isize, len: usize) -> usize {
    (n as isize + by).rem_euclid(len as isize) as usize
}

/// The buttons on a touch screen: the four attacks, and the pairs that are hard to press with one thumb: a throw, a step
/// aside and a team up.
fn touch_buttons() -> Vec<TouchButton> {
    let (lp, hp, lk, hk) = (4, 8, 1, 2);
    let list = [
        (TouchPlace::Left, "LP", lp),
        (TouchPlace::Top, "HP", hp),
        (TouchPlace::Bottom, "LK", lk),
        (TouchPlace::Right, "HK", hk),
        (TouchPlace::TopLeft, "LP+HP", lp | hp),
        (TouchPlace::TopRight, "LK+HK", lk | hk),
        (TouchPlace::BottomRight, "LP+LK", lp | lk),
    ];
    list.map(|(place, label, buttons)| TouchButton { place, label: label.into(), buttons }).into()
}

impl Rival {
    fn open() -> Result<Self> {
        let data = Catalog::load()?;
        view::image(ART.title, "assets/textures/images/title.png")?;
        view::image(ART.menu, "assets/textures/images/menu_00.png")?;
        view::image(ART.sparks, "assets/sparks.png")?;
        view::image(ART.words, "assets/words.png")?;
        view::image(ART.fire, "assets/textures/images/vsp_00.png")?;
        view::image(ART.go_on, "assets/textures/images/cont.png")?;
        let [pieces, select] = data.interface.as_slice() else { bail!("this pak needs to be built again") };
        view::image(ART.select, &format!("assets/{}", select.file))?;
        let pieces = ui::Pieces::load(pieces.clone())?;
        for i in 0..COUNT {
            for side in 0..2 {
                view::image(FACES + (2 * i + side) as u32, &ui::face(&data, i, side))?;
            }
        }
        // (the menus are used with the same buttons)
        sdk::touch_pad(touch_buttons());
        sdk::touch_menu(false);
        let pick = |id, partner| Pick { id, costume: 0, partner };
        Ok(Self {
            data,
            pieces,
            view: Default::default(),
            page: Page::Title,
            cursor: 0,
            picks: [pick(1, 0), pick(0, 2)],
            arena: 0,
            clock: 0,
            game: None,
            kits: vec![],
            shown: [LIFE; 2],
            bout: 0,
            ladder: vec![],
            paused: false,
            pauser: 0,
            choice: 0,
            portraits: [None; 4],
            faced: [None; 4],
            tune: None,
        })
    }

    fn sound(&self, bank: &str, id: u16, volume: f32) {
        if let Some(file) = self.data.sound(bank, id) {
            let path = format!("assets/{file}");
            sdk::sound_file(SoundFile { path: &path, volume, speed: 1., voice: None, loop_at: None });
        }
    }
    /// shortcut: which tune belongs to which arena is not known, so they go in the disc's order.
    fn music(&mut self) {
        let tune = match self.page {
            Page::Title => 8,
            Page::Battle => self.arena % 8,
            Page::End(_) => 10,
            _ => 9,
        };
        if self.tune == Some(tune) {
            return;
        }
        self.tune = Some(tune);
        let path = self.data.music.get(tune).map(|t| format!("assets/{}", t.file));
        let file = |p| MusicFile { path: p, gain: 0.45, looped: true, start: 0., loop_at: 0. };
        sdk::music_file(path.as_deref().filter(|p| sdk::file_size(p).is_some()).map(file));
    }
    /// The seconds left on a page that does not wait for ever.
    fn left(&self) -> u32 {
        WAIT.saturating_sub(self.clock / 60)
    }

    fn go(&mut self, page: Page) {
        (self.page, self.clock, self.paused) = (page, 0, false);
        if !matches!(page, Page::Battle | Page::Versus) {
            self.game = None;
            self.kits.clear();
            sdk::share_keyboard(false);
        }
        sdk::duck(false);
        sdk::release_keys();
    }

    /// A model costs a moment to read, and a rematch needs the same ones.
    fn kit(&mut self, pick: Pick) -> Result<Arc<Kit>> {
        if let Some((_, kit)) = self.kits.iter().find(|(p, _)| (p.id, p.costume) == (pick.id, pick.costume)) {
            return Ok(kit.clone());
        }
        let (entry, costume) = self.data.model(pick);
        let kit = Arc::new(Kit::load(entry, costume)?);
        self.kits.push((pick, kit.clone()));
        Ok(kit)
    }

    fn start(&mut self, mode: Mode) -> Result<()> {
        if mode == Mode::Arcade {
            let id = self.ladder.get(self.bout).copied().unwrap_or(BOSSES[1]);
            self.picks[1] = Pick { id, costume: 0, partner: (id + 1 + self.bout) % COUNT };
            self.arena = (self.bout + self.picks[0].id) % self.data.arenas.len();
        }
        for p in &mut self.picks {
            if p.partner == p.id {
                p.partner = (p.id + 1) % COUNT;
            }
        }
        if (self.picks[0].id, self.picks[0].costume) == (self.picks[1].id, self.picks[1].costume) {
            self.picks[1].costume = (self.picks[0].costume + 1) % data::COSTUMES;
        }
        let picks = self.picks;
        // (only the models of this match stay)
        let used = |id, costume| picks.iter().any(|p| (p.id, p.costume) == (id, costume) || (p.partner, 0) == (id, costume));
        self.kits.retain(|(p, _)| used(p.id, p.costume));
        let mut team = |p: Pick| -> Result<[Arc<Kit>; 2]> { Ok([self.kit(p)?, self.kit(Pick { id: p.partner, costume: 0, partner: 0 })?]) };
        let kits = [team(picks[0])?, team(picks[1])?];
        let level = match mode {
            Mode::Arcade => 1 + self.bout as u32,
            Mode::Watch => 6,
            _ => 4,
        };
        let seed = self.clock.wrapping_mul(0x9e37_79b9) ^ (picks[0].id * 31 + picks[1].id) as u32;
        self.game = Some(Fight::new(mode, level, seed, kits));
        self.shown = [LIFE; 2];
        self.go(Page::Versus);
        sdk::share_keyboard(mode == Mode::Versus);
        Ok(())
    }

    fn battle(&mut self, input: &Input) -> Result<()> {
        let Some(mode) = self.game.as_ref().map(|g| g.mode) else { return Ok(()) };
        if mode == Mode::Watch && input.keys.iter().any(|k| matches!(k.1, Key::Start | Key::Back | Key::Button(_))) {
            self.go(Page::Title);
            return Ok(());
        }
        if self.paused {
            for &(_, key) in &input.keys {
                match key {
                    Key::Up => self.choice = cycle(self.choice, -1, PAUSE.len()),
                    Key::Down => self.choice = cycle(self.choice, 1, PAUSE.len()),
                    Key::Start | Key::Button(3) if self.choice == 1 => {
                        self.go(Page::Select(0));
                        return Ok(());
                    }
                    Key::Start | Key::Button(3) if self.choice == 2 => {
                        self.go(Page::Title);
                        return Ok(());
                    }
                    Key::Start | Key::Back | Key::Button(3) => {
                        self.paused = false;
                        sdk::duck(false);
                        sdk::release_keys();
                        return Ok(());
                    }
                    _ => continue,
                }
                self.sound("select", 0, 0.5);
            }
            return Ok(());
        }
        let pause = input.keys.iter().find(|k| matches!(k.1, Key::Start | Key::Back));
        if pause.is_some() || input.blurred {
            (self.paused, self.choice, self.pauser) = (true, 0, pause.map_or(0, |k| k.0));
            sdk::duck(true);
            return Ok(());
        }
        self.clock = self.clock.wrapping_add(1);
        let Some(g) = &mut self.game else { return Ok(()) };
        g.tick(input);
        for (shown, f) in self.shown.iter_mut().zip(&g.fighters) {
            // the lost part stays until the combo is over
            *shown = if f.combo == 0 { (*shown - 2).max(f.life) } else { (*shown).max(f.life) };
        }
        let (cues, result, picks) = (g.cues.clone(), g.result(), self.picks);
        for cue in cues {
            match cue {
                Cue::Common(n) => self.sound("common", n, 0.8),
                Cue::Own(side, n) => {
                    let voice = &self.data.model(picks[side]).0.voice;
                    self.sound(voice, n, 0.9);
                }
            }
        }
        match (result, mode) {
            (None, _) => {}
            (_, Mode::Watch) => self.go(Page::Title),
            (Some(Some(0)), Mode::Arcade) => {
                self.bout += 1;
                if self.bout == self.ladder.len() {
                    self.go(Page::End(true));
                } else {
                    self.start(mode)?;
                }
            }
            (_, Mode::Arcade) => self.go(Page::End(false)),
            _ => self.go(Page::Select(0)),
        }
        Ok(())
    }

    /// The others in an order of this game, then the two bosses.
    fn new_ladder(&mut self) {
        let hero = self.picks[0].id;
        let mut all: Vec<_> = (0..COUNT).filter(|i| *i != hero && !BOSSES.contains(i)).collect();
        let mut seed = self.clock as usize + 7 * hero;
        self.ladder.clear();
        while self.ladder.len() < LADDER - BOSSES.len() {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) & 0x7fff_ffff;
            self.ladder.push(all.remove((seed >> 8) % all.len()));
        }
        self.ladder.extend(BOSSES);
        self.bout = 0;
    }

    fn menu(&mut self, key: Key) -> Result<()> {
        let by = if matches!(key, Key::Left | Key::Up) { -1 } else { 1 };
        let confirm = matches!(key, Key::Start | Key::Button(3));
        let back = key == Key::Back;
        self.sound("select", u16::from(confirm), 0.6);
        let arrow = matches!(key, Key::Left | Key::Right | Key::Up | Key::Down);
        match self.page {
            Page::Title if back => sdk::exit(""),
            Page::Title if !arrow => self.go(Page::Mode),
            Page::Mode if matches!(key, Key::Left | Key::Right) => {
                // (three on the left, two on the right)
                self.cursor = if self.cursor < 3 { (self.cursor + 3).min(MENU.len() - 1) } else { self.cursor - 3 };
            }
            Page::Mode if arrow => self.cursor = cycle(self.cursor, by, MENU.len()),
            Page::Mode if back => self.go(Page::Title),
            Page::Mode if confirm => {
                if MENU[self.cursor].mode == Mode::Watch {
                    self.watch()?;
                } else {
                    self.go(Page::Select(0));
                }
            }
            Page::Select(step) => {
                let pick = &mut self.picks[step / 2];
                let of = if step % 2 == 0 { &mut pick.id } else { &mut pick.partner };
                match key {
                    _ if arrow => {
                        *of = ui::beside(*of, key);
                        // (a partner is another one)
                        if step % 2 == 1 && pick.partner == pick.id {
                            pick.partner = ui::beside(pick.id, key);
                        }
                    }
                    Key::Button(n @ (0 | 1)) if step % 2 == 0 => {
                        pick.costume = cycle(pick.costume, if n == 0 { -1 } else { 1 }, Catalog::costumes(pick.id));
                    }
                    Key::Back => self.go(step.checked_sub(1).map_or(Page::Mode, Page::Select)),
                    _ if confirm => {
                        if step % 2 == 1 && pick.partner == pick.id {
                            return Ok(());
                        }
                        match (step, MENU[self.cursor].mode) {
                            (1, Mode::Arcade) => {
                                self.new_ladder();
                                self.start(Mode::Arcade)?;
                            }
                            (3, _) => self.go(Page::Arena),
                            _ => {
                                if step % 2 == 0 && pick.partner == pick.id {
                                    pick.partner = ui::beside(pick.id, Key::Right);
                                }
                                self.go(Page::Select(step + 1));
                            }
                        }
                    }
                    _ => {}
                }
                if arrow && step % 2 == 0 {
                    let pick = &mut self.picks[step / 2];
                    pick.costume = 0;
                }
            }
            Page::Arena if arrow => self.arena = cycle(self.arena, by, self.data.arenas.len()),
            Page::Arena if back => self.go(Page::Select(3)),
            Page::Arena if confirm => self.start(MENU[self.cursor].mode)?,
            Page::Versus if confirm || back => self.go(Page::Battle),
            Page::End(won) if confirm && !won => self.start(Mode::Arcade)?,
            Page::End(_) if confirm || back => self.go(Page::Title),
            _ => {}
        }
        Ok(())
    }

    fn watch(&mut self) -> Result<()> {
        let n = self.clock as usize + self.arena;
        let pick = |id: usize| Pick { id: id % COUNT, costume: 0, partner: (id + 3) % COUNT };
        self.picks = [pick(n), pick(n + 1 + n / 7 % (COUNT - 1))];
        self.arena = cycle(self.arena, 1, self.data.arenas.len());
        self.start(Mode::Watch)
    }

    fn tick(&mut self, input: &Input) -> Result<()> {
        if self.page == Page::Battle {
            self.battle(input)?;
        } else {
            self.clock = self.clock.wrapping_add(1);
            for &(_, key) in &input.keys {
                let page = self.page;
                self.menu(key)?;
                if self.page != page {
                    break;
                }
            }
            match self.page {
                Page::Title if self.clock > 60 * 20 => self.watch()?,
                Page::Select(_) if self.left() == 0 => {
                    // (a partner who is the fighter cannot be confirmed)
                    if let Page::Select(step @ (1 | 3)) = self.page {
                        let p = &mut self.picks[step / 2];
                        if p.partner == p.id {
                            p.partner = cycle(p.id, 1, COUNT);
                        }
                    }
                    self.menu(Key::Start)?;
                }
                Page::Versus if self.clock > 150 => self.go(Page::Battle),
                Page::End(false) if self.left() == 0 => self.go(Page::Title),
                _ => {}
            }
        }
        self.music();
        Ok(())
    }

    fn draw(&mut self, size: [f32; 2]) -> Result<()> {
        let mut camera = None;
        match (self.page, &self.game) {
            (Page::Battle, Some(f)) => {
                camera = Some(self.view.battle(&self.data, self.arena, f, size[0] / size[1].max(1.))?);
            }
            (Page::Arena, _) => self.view.preview(&self.data, self.arena, self.clock)?,
            _ => {
                sdk::scene::show(None);
                let picks = self.picks;
                let ids = [picks[0].id, picks[0].partner, picks[1].id, picks[1].partner];
                let (files, base, loaded): (fn(usize) -> String, _, _) = match self.page {
                    Page::Select(_) | Page::End(_) => (ui::portrait_file, ART.portraits, &mut self.portraits),
                    Page::Versus => (ui::versus_file, ART.versus, &mut self.faced),
                    _ => (ui::portrait_file, 0, &mut [None; 4]),
                };
                for (i, (id, now)) in ids.into_iter().zip(loaded).enumerate() {
                    if base > 0 && now.replace(id) != Some(id) {
                        view::image(base + i as u32, &files(id))?;
                    }
                }
            }
        }
        sdk::draw(ui::draw(self, size, camera.as_ref()));
        Ok(())
    }
}

/// A pak that cannot be read ends in the engine's message.
struct App(Option<Rival>);
impl App {
    fn try_to(&mut self, what: impl FnOnce(&mut Rival) -> Result<()>) {
        if let Some(g) = &mut self.0
            && let Err(e) = what(g)
        {
            sdk::exit(&format!("Rival Schools: {e:#}"));
            self.0 = None;
        }
    }
}
impl Game for App {
    fn new() -> Self {
        Self(Rival::open().map_err(|e| sdk::exit(&format!("Rival Schools: {e:#}"))).ok())
    }
    fn tick(&mut self, input: &Input) {
        self.try_to(|g| g.tick(input));
    }
    fn draw(&mut self, size: [f32; 2]) {
        self.try_to(|g| g.draw(size));
    }
}
#[cfg(feature = "game")]
sdk::game!(App);

#[cfg(test)]
mod tests;
