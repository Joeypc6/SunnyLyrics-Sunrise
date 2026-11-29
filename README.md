# Sunny Lyrics

A Sunrise (Minecraft Java 26.3 in Rust) client mod: the synced lyrics of the song you're listening to, line by line,
on your HUD and floating in the world around you.

- Finds the song through the system media controls (Windows; Linux with `playerctl`): Spotify, browsers, players.
- Looks the lyrics up on [LRCLIB](https://lrclib.net) at runtime, or uses your own `.lrc` files in
  `config/sunnylyrics/lyrics/`. **It ships no lyrics** and keeps found ones in memory only.
- Settings in Options > Mods; keys ' (show/hide) and ; (Lyrics panel); a W guide page.

Clean-room design by Joeypc6's team (`../spec`).

## Credits

- Cat art by xmilon (Sunrise team), from Sunrise (The Sunrise contributors), used with permission: the Siamese and tabby on the panel are rendered from the Sunrise
  launcher's cat (`src/cat.rs`, from sunrise-org/sunny's site art). Required Notice: Copyright The Sunrise
  contributors (https://github.com/sunrise-org/sunrise-launcher), PolyForm Shield 1.0.0. Behind one switch (`game/cats.rs` `CATS`).
- Kopuz support follows Kopuz's public API description (https://github.com/Kopuz-org/kopuz, EUPL-1.2: `docs/api.md`,
  `shared/proto/proto/kopuz.proto`). No Kopuz code is included.

## Licence

PolyForm Shield 1.0.0 with the Sunrise Additional Terms 1.0 (`LICENSE.txt`). Author: Joeypc6.

## Layout

- `src/logic`: the rules with their unit tests (no Sunrise types).
- `src/platform`: the OS media session and HTTP.
- `src/engine.rs`: follows the song, runs lookups on worker threads, the cache and the clock.
- `src/game`: settings, keys, HUD, world labels, the panel.
- `assets/sunnylyrics`: `lang/en_us.json` (from `tools/make_lang.py`) and the guide.
