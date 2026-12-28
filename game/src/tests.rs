use super::*;
use fight::{Act, Phase};
use sdk::{button, Call};
use std::{fs::File, io::BufReader};

fn pads(a: u16, b: u16) -> Input {
    Input { pads: [a, b, 0, 0], ..Default::default() }
}
fn key(k: Key) -> Input {
    Input { keys: vec![(0, k)], ..Default::default() }
}
/// Two mock fighters an arm apart, in a round that has begun.
fn close(mode: Mode) -> Fight {
    let kit = Rc::new(data::mock::kit());
    let mut f = Fight::new(mode, 3, 1, [[kit.clone(), kit.clone()], [kit.clone(), kit]]);
    while f.phase != Phase::Play {
        f.tick(&Input::default());
    }
    f.fighters[0].pos.x = -0.45;
    f.fighters[1].pos.x = 0.45;
    f
}
fn hold(f: &mut Fight, a: u16, b: u16, ticks: usize) {
    (0..ticks).for_each(|_| f.tick(&pads(a, b)));
}
/// Holding each direction for some ticks, then a button.
fn motion(f: &mut Fight, dirs: &[u16], button: u16) {
    dirs.iter().for_each(|&d| hold(f, d, 0, 3));
    hold(f, dirs.last().unwrap_or(&0) | button, 0, 1);
}

#[test]
fn a_blow_hurts_once_and_guard_has_two_heights() {
    let lost = |b: u16, a: u16| {
        let mut f = close(Mode::Versus);
        hold(&mut f, 0, b, 2);
        hold(&mut f, a, b, 25);
        LIFE - f.fighters[1].life
    };
    // ten points at 52/32, less the defence of 4/32
    assert_eq!(lost(0, 1), 15);
    assert_eq!(lost(button::RIGHT, 1), 0);
    assert_eq!(lost(button::RIGHT | button::DOWN, 1), 0);
    assert_eq!(lost(button::RIGHT, 2), 0);
    assert_eq!(lost(button::RIGHT | button::DOWN, 2), 15);
    assert_eq!(lost(button::RIGHT, button::DOWN | 4), 15);
    assert_eq!(lost(button::RIGHT | button::DOWN, button::DOWN | 4), 0);
}

#[test]
fn a_launched_fighter_falls_lies_and_rises() {
    let mut f = close(Mode::Versus);
    hold(&mut f, 2, 0, 20);
    assert_eq!(f.fighters[1].act, Act::Fall);
    let mut seen = vec![];
    for _ in 0..300 {
        f.tick(&Input::default());
        if seen.last() != Some(&f.fighters[1].act) {
            seen.push(f.fighters[1].act);
        }
    }
    assert_eq!(seen, [Act::Fall, Act::Bounce, Act::Lie, Act::Rise, Act::Stand]);
    assert_eq!((f.fighters[1].pos.y, f.fighters[1].combo), (0., 0));
}

#[test]
fn a_throw_takes_and_a_shot_flies() {
    let mut f = close(Mode::Versus);
    hold(&mut f, 1, 0, 2);
    hold(&mut f, 3, 0, 14);
    assert_eq!((f.fighters[0].act, f.fighters[1].act), (Act::Throw(0), Act::Held));
    hold(&mut f, 0, 0, 200);
    assert_eq!(LIFE - f.fighters[1].life, 30);
    assert_eq!(f.fighters[0].act, Act::Stand);

    let mut f = close(Mode::Versus);
    f.fighters[1].pos.x = 4.;
    let (d, r) = (button::DOWN, button::RIGHT);
    motion(&mut f, &[d, d | r, r], 2);
    assert!(matches!(f.fighters[0].act, Act::Attack(1)));
    hold(&mut f, 0, 0, 20);
    assert_eq!(f.bolts.len(), 1);
    hold(&mut f, 0, 0, 40);
    assert!(f.bolts.is_empty() && f.fighters[1].life < LIFE);
}

#[test]
fn two_rounds_win_and_training_heals() {
    let mut f = close(Mode::Versus);
    for round in 1..=2 {
        f.fighters[1].life = 1;
        f.fighters[0].pos = f.fighters[1].pos - glam::Vec3::X * 0.9;
        hold(&mut f, 1, 0, 20);
        assert_eq!((f.phase, f.wins), (Phase::Over(Some(0)), [round, 0]));
        if round == 1 {
            hold(&mut f, 0, 0, 500);
            assert_eq!((f.phase, f.round, f.fighters[1].life), (Phase::Play, 2, LIFE));
        }
    }
    hold(&mut f, 0, 0, 262);
    assert_eq!(f.result(), Some(Some(0)));

    let mut f = close(Mode::Training);
    hold(&mut f, 1, 1, 30);
    assert_eq!(f.fighters[0].life, LIFE);
    assert!(f.fighters[1].life < LIFE);
    hold(&mut f, 0, 0, 120);
    assert_eq!(f.fighters[1].life, LIFE);
}

/// Plays a match of the computer against itself; everything stays in bounds, and somebody wins.
fn watch(mut f: Fight) -> Vec<i32> {
    let mut trail = vec![];
    for _ in 0..60 * 400 {
        f.tick(&Input::default());
        for p in &f.fighters {
            assert!(p.pos.is_finite() && p.pos.length() < 30., "{:?} at {}", p.act, p.pos);
            assert!((0..=LIFE).contains(&p.life) && (0..=900).contains(&p.gauge));
        }
        if f.ticks.is_multiple_of(60) {
            trail.extend(f.fighters.each_ref().map(|p| p.life));
        }
        if f.result().is_some() {
            return trail;
        }
    }
    panic!("a match without an end: {:?}", f.fighters.each_ref().map(|p| (p.act, p.life)));
}

#[test]
fn the_computer_finishes_a_match_the_same_way_twice() {
    let kit = Rc::new(data::mock::kit());
    let new = || Fight::new(Mode::Watch, 5, 77, [[kit.clone(), kit.clone()], [kit.clone(), kit.clone()]]);
    assert_eq!(watch(new()), watch(new()));
}

/// Every fighter, costume, move and screen of a pak made from the disc: OK_RIVALSCHOOLS_PAK names it.
#[test]
fn all_fighters_of_a_pak_fight() -> Result<()> {
    let Some(path) = std::env::var_os("OK_RIVALSCHOOLS_PAK") else { return Ok(()) };
    let mut pak = kumite_pak::Pak::open(BufReader::new(File::open(path)?))?;
    sdk::set_handler(move |call| match call {
        Call::FileSize(name) => postcard::to_allocvec(&pak.size(name)?).ok(),
        Call::FileRead { path, .. } => pak.read(path).ok(),
        _ => Some(vec![]),
    });
    let mut g = Rival::open()?;
    let size = [960., 720.];
    for k in [Key::Start, Key::Start, Key::Right, Key::Start, Key::Right, Key::Start] {
        g.tick(&key(k))?;
        g.draw(size)?;
    }
    assert_eq!(g.page, Page::Battle);
    for id in 0..COUNT {
        for costume in 0..Catalog::costumes(id) {
            let (entry, n) = g.data.model(Pick { id, costume, partner: 0 });
            let kit = Kit::load(entry, n)?;
            for need in ["common_101", "common_108", "common_020", "common_022", "own_003", "own_005", "team_001"] {
                assert!(kit.has(need), "{} has no {need}", entry.name);
            }
            assert!(kit.team.is_some() && kit.moves.len() > 30, "{}: {} moves", entry.name, kit.moves.len());
        }
        let partner = (id + 1) % COUNT;
        g.picks = [Pick { id, costume: 0, partner }, Pick { id: partner, costume: 1, partner: id }];
        g.arena = id % g.data.arenas.len();
        // the partner's help: it reaches from one of these places
        let mut helped = false;
        for gap in [0.9, 1.4, 1.9] {
            g.start(Mode::Versus)?;
            let f = g.game.as_mut().unwrap();
            while f.phase != Phase::Play {
                f.tick(&Input::default());
            }
            f.fighters[0].gauge = 200;
            f.fighters[0].life = 100;
            f.fighters[1].pos = f.fighters[0].pos + glam::Vec3::X * gap;
            for t in 0..900 {
                let f = g.game.as_mut().unwrap();
                f.tick(&pads(if t < 2 { 5 } else { 0 }, 0));
                if t % 60 == 0 {
                    g.draw(size)?;
                }
            }
            let [a, b] = g.game.as_ref().unwrap().fighters.each_ref().map(|p| p.life);
            helped |= a > 100 || b < LIFE;
        }
        assert!(helped, "no help from {}", g.data.fighters[partner].name);
        g.start(Mode::Watch)?;
        watch(g.game.take().unwrap());
    }
    for arena in 0..g.data.arenas.len() {
        g.arena = arena;
        g.go(Page::Arena);
        g.draw(size)?;
    }
    Ok(())
}
