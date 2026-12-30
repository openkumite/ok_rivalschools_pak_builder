//! An OpenKumite pak of Rival Schools from the player's own disc: the converter's models, moves, arenas, sounds and
//! music with this project's game logic.
use anyhow::{ensure, Context, Result};
use image::{imageops, ImageFormat, RgbaImage};
use ok_converter_common::disc::Disc;
use ok_pak_common::builder::{Game, Input, InputKind, Job, Out, Pak, PakBuilder, Part, Renamed, Sources, Vfs};
use ok_rival_schools_converter::pack;
use std::io::Cursor;

const LOGIC: &[u8] = include_bytes!("../logic/rivalschools.wasm");
const MUSIC: &str = "music";
/// The converter's sheets with the sparks and the words of a fight, a tile for each palette.
const SPARKS: &str = "textures/effects/ceft1_00.png";
const WORDS: &str = "textures/effects/ceft1_01.png";
/// Of [`WORDS`]: its tiles in a row, their size, and the one whose colors the game's words are shown in.
const TILES: u32 = 7;
const TILE: [u32; 2] = [768, 256];
const GOLD: u32 = 104;
/// The fighters who throw something, and in which of the palettes of their own sheet of effects it is shown.
// shortcut: the palettes are chosen by eye, until the moves' own choice is read
const SHOTS: [(&str, u32); 16] = [
    ("pl01", 1),
    ("pl02", 0),
    ("pl03", 18),
    ("pl04", 8),
    ("pl05", 3),
    ("pl06", 1),
    ("pl07", 4),
    ("pl10", 0),
    ("pl11", 5),
    ("pl12", 0),
    ("pl13", 0),
    ("pl16", 1),
    ("pl17", 5),
    ("pl18", 20),
    ("pl19", 3),
    ("pl20", 0),
];
/// Each palette has a square of this size on those sheets.
const SQUARE: u32 = 256;
fn own_sheet(id: &str) -> String {
    format!("textures/effects/{id}0_01.png")
}

pub const GAME: Game = Game {
    id: "rivalschools",
    name: "Rival Schools: United by Fate",
    version: env!("CARGO_PKG_VERSION"),
    data: 0,
    stage: Some("ALPHA"),
    inputs: &[Input {
        id: "rivalschools",
        name: "Rival Schools",
        about: "PlayStation, USA (SLUS-00681), disc 1, the Arcade Disc.",
        choose: "Choose the .cue with its .bin beside it, a .chd, or a .zip or .7z of the disc.",
        required: true,
        kind: InputKind::Image,
        types: &[],
        bytes: 336_000_000,
        optional: &[Part { id: MUSIC, name: "Music", bytes: 220_000_000 }],
    }],
};

pub struct RivalSchools;

/// Whether the game uses a file of the converter's pack. The story, its voices and the movies stay on the disc.
fn used(path: &str, music: bool) -> bool {
    let pictures = ["images/title", "images/menu_00", "images/selp2_", "images/vs", "images/cont", "interface/"].map(|p| format!("textures/{p}"));
    path.starts_with("models/")
        || path.starts_with("sounds/")
        || path.starts_with("music/comn") && music
        || path.starts_with("textures/fighters/") && path.contains("_face")
        || pictures.iter().any(|p| path.starts_with(p))
}

/// A part of a sheet as a picture of its own.
fn cut(files: &dyn Vfs, sheet: &str, [x, y, w, h]: [u32; 4]) -> Result<Vec<u8>> {
    let sheet = files.read(sheet).with_context(|| format!("the conversion has no {sheet}"))?;
    let sheet: RgbaImage = image::load_from_memory_with_format(&sheet, ImageFormat::Png)?.into_rgba8();
    ensure!(x + w <= sheet.width() && y + h <= sheet.height(), "a sheet of another size");
    let mut out = Cursor::new(vec![]);
    imageops::crop_imm(&sheet, x, y, w, h).to_image().write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}

impl PakBuilder for RivalSchools {
    fn games(&self) -> &'static [Game] {
        &[GAME]
    }

    fn logic(&self) -> &'static [u8] {
        LOGIC
    }

    fn build(&self, game: &str, from: &Sources, job: &Job, out: &mut dyn Out) -> Result<()> {
        ensure!(game == GAME.id, "no game {game}");
        job.go()?;
        let disc = job.disc(from, game)?;
        let music = !from.get(game).is_some_and(|source| source.skip.iter().any(|s| s == MUSIC));
        // (the converter writes from several threads: the pak takes its files from a folder, in a fixed order)
        let files = job.folder(game);
        convert(&disc, job, &files, music)?;
        (job.log)("[rivalschools] Writing the pak");
        let pak = Pak::new(&GAME, LOGIC, job, out)?;
        pak.take(&files)?;
        pak.finish()
    }
}

/// What the game uses of the disc, into an empty folder: its pak's `assets/`, or a part of another pak.
pub fn convert(disc: &Disc, job: &Job, files: &dyn Vfs, music: bool) -> Result<()> {
    let sheet = |path: &str| [SPARKS, WORDS].contains(&path) || SHOTS.iter().any(|s| own_sheet(s.0) == path);
    let dest = Renamed { to: files, name: &|path| (path.is_empty() || sheet(path) || used(path, music)).then(|| path.to_owned()) };
    let mut index = pack::convert(&job.ctx(&dest), disc)?;
    files.write("sparks.png", &cut(files, SPARKS, [0, 0, 1024, 128])?)?;
    let [w, h] = TILE;
    files.write("words.png", &cut(files, WORDS, [GOLD % TILES * w, GOLD / TILES * h, w, h])?)?;
    for (id, palette) in SHOTS {
        let from = own_sheet(id);
        let data = files.read(&from).with_context(|| format!("the conversion has no {from}"))?;
        let columns = image::ImageReader::with_format(Cursor::new(data), ImageFormat::Png).into_dimensions()?.0 / SQUARE;
        let place = [palette % columns * SQUARE, palette / columns * SQUARE, SQUARE, SQUARE];
        files.write(&format!("effects/{id}.png"), &cut(files, &from, place)?)?;
    }
    files.remove_all("textures/effects")?;
    let lists = index.as_object_mut().context("a manifest that is no object")?;
    for unused in ["effects", "images", "tunes", "voices", "movies", "story"] {
        lists.remove(unused);
    }
    // (their textures are in the models)
    for list in ["fighters", "arenas"] {
        for item in index[list].as_array_mut().into_iter().flatten().filter_map(|v| v.as_object_mut()) {
            for file in ["textures", "texture", "backdrop"] {
                item.remove(file);
            }
        }
    }
    if !music {
        index["music"] = serde_json::json!([]);
    }
    files.write("manifest.json", &serde_json::to_vec(&index)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_game_uses_is_kept() {
        assert!(used("models/fighters/pl01.glb", false) && used("sounds/common/000.wav", false));
        assert!(used("music/comn00_00.flac", true) && !used("music/comn00_00.flac", false));
        assert!(!used("music/tunes/001.flac", true) && !used("movies/op.avi", true) && !used("voices/a.flac", true));
        assert!(used("textures/images/selp2_03.png", true) && !used("textures/images/font.png", true));
    }
}
