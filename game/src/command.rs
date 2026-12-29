//! What a move is pressed with, as the converter writes it (numbers as on a keypad, facing right: `236+HP`), and the
//! presses it is found in.
use kumite_sdk::button;

pub const LP: u8 = 1;
pub const HP: u8 = 2;
pub const LK: u8 = 4;
pub const HK: u8 = 8;
/// The ticks a press waits for the move before it to end.
pub const BUFFER: u8 = 9;
/// The ticks between two buttons pressed together.
const TOGETHER: u8 = 4;
/// The ticks a motion may take for each of its directions, and that its last one stays.
const STEP: usize = 11;
const REST: usize = 10;
const PAST: usize = 64;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Command {
    pub motion: Vec<u8>,
    pub buttons: u8,
}

impl Command {
    /// None: written in a way the game has no use for (any button, any direction).
    pub fn parse(text: &str) -> Option<Self> {
        let mut c = Self::default();
        for part in text.split('+').filter(|p| !p.is_empty()) {
            match part {
                "LP" => c.buttons |= LP,
                "HP" => c.buttons |= HP,
                "LK" => c.buttons |= LK,
                "HK" => c.buttons |= HK,
                _ if part.bytes().all(|b| (b'1'..=b'9').contains(&b)) => {
                    c.motion = part.bytes().map(|b| b - b'0').collect();
                }
                _ => return None,
            }
        }
        Some(c)
    }
}

/// A player's recent directions, and how long ago each button went down.
#[derive(Clone, Debug)]
pub struct Presses {
    /// The newest last.
    dirs: Vec<u8>,
    age: [u8; 4],
    used: [bool; 4],
    held: u8,
}

impl Default for Presses {
    fn default() -> Self {
        Self { dirs: vec![5; PAST], age: [u8::MAX; 4], used: [true; 4], held: 0 }
    }
}

/// A pad's direction: `right`, the fighter faces the right of the picture.
pub fn direction(pad: u16, right: bool) -> u8 {
    let on = |b: u16| i32::from(pad & b != 0);
    let x = (on(button::RIGHT) - on(button::LEFT)) * if right { 1 } else { -1 };
    let y = on(button::UP) - on(button::DOWN);
    (5 + x + 3 * y).unsigned_abs() as u8
}

impl Presses {
    pub fn push(&mut self, dir: u8, buttons: u8) {
        self.dirs.remove(0);
        self.dirs.push(dir);
        for i in 0..4 {
            if buttons & !self.held & 1 << i != 0 {
                (self.age[i], self.used[i]) = (0, false);
            } else {
                self.age[i] = self.age[i].saturating_add(1);
            }
        }
        self.held = buttons;
    }
    pub fn dir(&self) -> u8 {
        self.dirs[PAST - 1]
    }
    /// The buttons, if they went down and have started nothing yet. Two together may take back the first one's move.
    pub fn pressed(&self, buttons: u8) -> bool {
        let of = |i: &usize| buttons & 1 << i != 0;
        let ages = || (0..4).filter(of).map(|i| self.age[i]);
        let (Some(new), Some(old)) = (ages().min(), ages().max()) else { return false };
        let fresh = (0..4).filter(of).any(|i| !self.used[i]);
        fresh && new <= BUFFER && old - new <= TOGETHER
    }
    /// The motion, ended just now. A single direction: held.
    pub fn moved(&self, motion: &[u8]) -> bool {
        let Some((&last, before)) = motion.split_last() else { return true };
        if before.is_empty() {
            return self.dir() == last;
        }
        let Some(mut at) = (PAST - REST..PAST).rev().find(|&i| self.dirs[i] == last) else { return false };
        let first = PAST.saturating_sub(REST + STEP * motion.len());
        // (one that goes the same way twice: a shorter one would be taken for it)
        let twice = (1..motion.len()).any(|i| motion[..i].contains(&motion[i]));
        for (i, &want) in before.iter().enumerate().rev() {
            match (first..at).rev().find(|&k| self.dirs[k] == want) {
                Some(k) => at = k,
                // (a diagonal in the middle is easily missed on a keyboard)
                None if i > 0 && want % 2 == 1 && !twice => {}
                None => return false,
            }
        }
        true
    }
    /// The same direction twice, just now.
    pub fn tapped(&self, dir: u8) -> bool {
        let mut runs = self.dirs[PAST - 16..].iter().rev().copied().collect::<Vec<_>>();
        runs.dedup();
        self.dirs[PAST - 1] == dir && self.dirs[PAST - 2] != dir && matches!(runs[..], [_, 5, d, ..] if d == dir)
    }
    pub fn found(&self, c: &Command) -> bool {
        c.buttons != 0 && self.pressed(c.buttons) && self.moved(&c.motion)
    }
    pub fn take(&mut self) {
        self.used = [true; 4];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(dirs: &[u8], buttons: u8) -> Presses {
        let mut p = Presses::default();
        for &d in dirs {
            (0..3).for_each(|_| p.push(d, 0));
        }
        p.push(*dirs.last().unwrap(), buttons);
        p
    }

    #[test]
    fn motions_are_found_in_the_presses() {
        let c = |s| Command::parse(s).unwrap();
        assert!(after(&[5, 2, 3, 6], HP).found(&c("236+HP")));
        assert!(after(&[5, 2, 6], HP).found(&c("236+HP")));
        assert!(!after(&[5, 3, 6], HP).found(&c("236+HP")));
        assert!(!after(&[5, 2, 3, 6], LP).found(&c("236+HP")));
        assert!(after(&[6, 2, 3], LP).found(&c("623+LP")) && !after(&[2, 3], LP).found(&c("623+LP")));
        assert!(after(&[2, 3, 6, 2, 3], LK).found(&c("23623+LK")));
        // (an uppercut out of a crouch is no super attack)
        assert!(!after(&[2, 6, 2, 3], LK).found(&c("23623+LK")));
        assert!(after(&[5], LP | HP).found(&c("LP+HP")) && !after(&[5], LP).found(&c("LP+HP")));
        assert!(Command::parse("N+LP/HP/LK/HK").is_none());
    }

    #[test]
    fn a_press_starts_one_move_and_two_may_replace_it() {
        let mut p = after(&[5], LP);
        p.take();
        assert!(!p.pressed(LP));
        p.push(5, LP | HP);
        assert!(p.pressed(LP | HP));
        p.take();
        (0..30).for_each(|_| p.push(5, 0));
        p.push(6, 0);
        p.push(5, 0);
        p.push(6, 0);
        assert!(p.tapped(6) && !p.pressed(LP | HP));
        assert_eq!((direction(button::LEFT | button::DOWN, true), direction(button::LEFT, false)), (1, 6));
    }
}
