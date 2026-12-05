<p align="center"><img src="docs/images/icon.png" alt="Sunny Lyrics icon" width="96"></p>

# Sunny Lyrics

**0.1.1 alpha.3** targets Sunrise Dev `814d486`. The [published v0.1.0 download](https://github.com/Joeypc6/SunnyLyrics-Sunrise/releases/tag/v0.1.0) targets Dev `ba1f24e`.

![Arabic lyrics on the HUD with the karaoke fill and the same line floating in the world](docs/site/1-arabic.jpg)

| Japanese lyrics | Turkish lyrics |
| --- | --- |
| ![Japanese lyrics on the HUD and floating in the world](docs/site/2-japanese.jpg) | ![Turkish lyrics displayed in a karaoke style](docs/site/3-turkish.jpg) |

| Lyrics panel | HUD settings with preview cat coats |
| --- | --- |
| ![Now Playing panel with playback controls and lyric timing settings](docs/site/4-panel.jpg) | ![HUD settings with a cream cat and a black cat resting on the title bar in an unreleased development build](docs/site/5-hud-settings-preview.png) |

The HUD settings screenshot shows an unreleased development preview of the new cat coats.

| English HUD | English Scene | Cat interaction |
| --- | --- | --- |
| ![English karaoke highlights on the HUD beneath the Now Playing card](docs/site/6-english-hud.jpg) | ![English lyrics floating above the coast with karaoke highlights on the HUD](docs/site/7-english-scene.jpg) | ![The right panel cat turns its head after a click while a local song plays](docs/site/8-cat-reaction.png) |
| 0.1.1 prerelease: English lyrics from a local file on the karaoke HUD. | 0.1.1 prerelease: English lyrics from a local file in Scene mode and on the HUD. | 0.1.1 prerelease: the right panel cat turns toward the player after a click. |

A Sunrise (Minecraft Java 26.3 in Rust) client mod: the synced lyrics of the song you're listening to, line by line,
on your HUD and floating in the world around you.

- Finds the song through the system media controls (Windows; Linux with `playerctl`): Spotify, browsers, players.
- Looks the lyrics up on [LRCLIB](https://lrclib.net) at runtime, or uses your own `.lrc` files in
  `config/sunnylyrics/lyrics/`. **It ships no lyrics** and keeps found ones in memory only.
- Placements, switched with one button on the ; panel: the HUD, a karaoke strip, Follow me (a steady distance ahead at any speed), In the sky, Ring around me and Left where sung. World lines stay in open air in front of walls.
- Settings in Options > Mods; keys ' (show/hide) and ; (Lyrics panel); a W guide page.

## Alpha verification

One matched Windows run at 120 FPS added 0.204 ms to client tick plus render while idle and 0.146 ms while walking and turning. Integrated server mean tick time increased by 0.038 ms idle and 0.141 ms walking. Both client results and the walking server result exceeded the 0.1 ms budget. The run did not establish which hitches came from Sunny Lyrics.

The English HUD, Scene lyrics, and panel cat interaction were verified in game. Album cover upload and the combined W-guide check with GuideME are still unverified. Launcher 1.3.11 rejected the current GuideME package in combined builds. Spotify party playback, Kopuz, and Linux gameplay also remain unverified.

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
