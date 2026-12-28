//! The builder as the command line and the module use it. With RIVALSCHOOLS_DISC (the .cue) also on the real disc, with
//! OPENKUMITE (the engine's program) and OK_RIVALSCHOOLS_PAK also the finished pak's screens.
use anyhow::Result;
use kumite_pak::Pak;
use ok_pak_common::builder::{Files, InputKind, PakBuilder, Source, Sources};
use ok_pak_common::cli::build_file;
use ok_rivalschools_pak_builder::{RivalSchools, GAME};
use serde_json::Value;
use std::{env, fs, fs::File, io::BufReader, path::Path, process::Command, sync::atomic::AtomicU64};

fn build(disc: Option<&Path>, out: &Path, stop: bool, skip: &[&str]) -> Result<()> {
    let mut from = Sources::new();
    if let Some(image) = disc {
        let skip = skip.iter().map(|s| s.to_string()).collect();
        from.insert(GAME.id.into(), Source { files: Files::at(image, InputKind::Image)?, skip });
    }
    build_file(&RivalSchools, GAME.id, &from, out, &|_| {}, &|| stop, &AtomicU64::default())
}

#[test]
fn a_failure_keeps_the_finished_pak() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (out, image) = (dir.path().join("game.pak"), dir.path().join("one.cue"));
    fs::write(&out, b"previous pak")?;
    fs::write(dir.path().join("disk.bin"), vec![0; 2352 * 20])?;
    fs::write(&image, "FILE \"disk.bin\" BINARY\n TRACK 01 MODE2/2352\n INDEX 01 00:00:00\n")?;
    for (disc, stop) in [(None, false), (Some(image.as_path()), true), (Some(image.as_path()), false)] {
        assert!(build(disc, &out, stop, &[]).is_err());
        assert_eq!(fs::read(&out)?, b"previous pak");
        assert!(!out.with_extension("part").exists() && !out.with_extension("work").exists());
    }
    Ok(())
}

/// Every file an index names is in the pak.
fn check_files(index: &Value, names: &[String]) {
    match index {
        Value::Object(o) => o.values().for_each(|v| check_files(v, names)),
        Value::Array(l) => l.iter().for_each(|v| check_files(v, names)),
        Value::String(p) if [".glb", ".png", ".wav", ".flac"].iter().any(|e| p.ends_with(e)) => {
            assert!(names.contains(&format!("assets/{p}")), "no {p}");
        }
        _ => {}
    }
}

#[test]
fn the_disc_makes_a_pak() -> Result<()> {
    let Some(image) = env::var_os("RIVALSCHOOLS_DISC") else { return Ok(()) };
    let dir = tempfile::tempdir()?;
    let out = dir.path().join("game.pak");
    build(Some(Path::new(&image)), &out, false, &["music"])?;
    let mut pak = Pak::open(BufReader::new(File::open(&out)?))?;
    pak.verify()?;
    assert_eq!(pak.manifest().id, GAME.id);
    assert_eq!(pak.logic()?, RivalSchools.logic());
    let index: Value = serde_json::from_slice(&pak.read("assets/manifest.json")?)?;
    let names = pak.names()?;
    check_files(&index, &names);
    let count = |list: &str| index[list].as_array().map_or(0, Vec::len);
    assert_eq!(["fighters", "arenas", "music"].map(count), [24, 12, 0]);
    let unused = ["voices", "movies", "music", "textures/effects", "textures/story"];
    assert!(!names.iter().any(|n| unused.iter().any(|u| n.starts_with(&format!("assets/{u}/")))));
    Ok(())
}

#[test]
fn openkumite_runs_the_pak() -> Result<()> {
    let (Some(engine), Some(pak)) = (env::var_os("OPENKUMITE"), env::var_os("OK_RIVALSCHOOLS_PAK")) else {
        return Ok(());
    };
    let dir = tempfile::tempdir()?;
    let mut shots = vec![];
    // the title; then the menu, the fighter, the partner and the arcade mode's first fight
    for (frames, pads) in [("30", "0"), ("900", "8,0,8,0,8,0,8")] {
        let shot = dir.path().join(format!("{frames}.png"));
        let run = Command::new(&engine).arg(&pak).args(["--size", "960x720", "--frames", frames, "--pads", pads, "--shot"]).arg(&shot).env("OPENKUMITE_SAVE_DIR", dir.path()).output()?;
        assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
        shots.push(fs::read(shot)?);
    }
    assert!(shots.iter().all(|s| s.starts_with(b"\x89PNG") && s.len() > 20_000) && shots[0] != shots[1]);
    Ok(())
}
