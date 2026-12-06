<p align="center"><img src="docs/images/icon.png" alt="Sunny Lyrics icon" width="96"></p>

# Sunny Lyrics

![Arabic lyrics on the HUD with the karaoke fill, and the same line floating in the world](docs/images/hud-and-world.jpg)

| Lyrics in any language | The Lyrics panel and its cats | Settings |
| --- | --- | --- |
| ![Japanese lyrics on the HUD and in the world](docs/images/japanese.jpg) | ![The Lyrics panel: now playing, controls and sync](docs/images/panel.jpg) | ![The settings page](docs/images/settings.jpg) |

A Sunrise (Minecraft Java 26.3 in Rust) client mod: the synced lyrics of the song you're listening to, line by line,
on your HUD and floating in the world around you.

- Finds the song through the system media controls (Windows; Linux with `playerctl`): Spotify, browsers, players.
- Looks the lyrics up on [LRCLIB](https://lrclib.net) at runtime, or uses your own `.lrc` files in
  `config/sunnylyrics/lyrics/`. **It ships no lyrics** and keeps found ones in memory only.
- Settings in Options > Mods; keys ' (show/hide) and ; (Lyrics panel); a W guide page.

An original mod by Joeypc6's team. Where the lines sit in the world (Ahead and Sky) follows Show the Lyrics by
FireStund; no code, text or assets of it are used.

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
