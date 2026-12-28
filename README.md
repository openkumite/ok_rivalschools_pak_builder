# ok_rivalschools_pak_builder

Makes the game pak of Rival Schools: United by Fate for [OpenKumite](https://github.com/openkumite/openkumite) from your
own PlayStation disc (USA, SLUS-00681, disc 1, the Arcade Disc).

Add `rivalschools.builder` in OpenKumite (GAME DATA, GAME PAKS, ADD A PAK OR BUILDER), then choose your disc. Or make the
pak from source:

```sh
cargo run --release -- rivalschools rivalschools.pak --rivalschools "/path/to/Rival Schools (Disc 1).cue"
```

`--without rivalschools/music` leaves the music out. Open the pak with `openkumite rivalschools.pak`, or add it in the
launcher. It holds data from your disc: keep it for your own use.

- `docs/`: [how to play](docs/playing.md), what is the original's and what is not
- `game/`: the game's logic (fight, menus, picture), written in Rust; nothing of the disc's program runs
- `build_logic.sh`: builds the logic as WASM into `logic/` (not in git), which goes into the pak
- `src/`: the pak builder. [ok_rival_schools_converter](https://github.com/openkumite/ok_rival_schools_converter) reads
  the disc

`CARGO_ARGS=--locked sh ../ok_pak_common/build_module.sh . out` makes `out/rivalschools.builder`, with
[ok_pak_common](https://github.com/openkumite/ok_pak_common) beside this folder.

`sh check.sh` runs every check. More of them run with your disc, your pak and the engine:

```sh
RIVALSCHOOLS_DISC="/path/to/disc.cue" OK_RIVALSCHOOLS_PAK="$PWD/out/rivalschools.pak" OPENKUMITE=/path/to/openkumite sh check.sh
```

[MIT](LICENSE). Not affiliated with Capcom, whose game Rival Schools is.
