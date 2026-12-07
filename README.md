<p align="center"><img src="docs/images/icon.png" alt="Sunny Lyrics icon" width="96"></p>

# Sunny Lyrics

**0.1.4** targets Sunrise Dev `814d486`. The [published v0.1.0 download](https://github.com/Joeypc6/SunnyLyrics-Sunrise/releases/tag/v0.1.0) targets Dev `ba1f24e`.

![Arabic lyrics on the HUD with the karaoke fill and the same line floating in the world](docs/site/1-arabic.jpg)

| Japanese lyrics | Turkish lyrics |
| --- | --- |
| ![Japanese lyrics in the Neon font on the HUD and floating in the world](docs/site/2-japanese.jpg) | ![Turkish lyrics in the Handwritten font and the Rainbow style](docs/site/3-turkish.jpg) |

| Lyrics panel | Settings with a live preview |
| --- | --- |
| ![The Lyrics panel: now playing, controls, timing and the source](docs/site/4-panel.jpg) | ![The Display settings with the Space font and a live preview of Arabic lyrics](docs/site/5-settings.jpg) |

| English on the HUD | English in the world | Cat interaction |
| --- | --- | --- |
| ![English karaoke lyrics on the HUD in the Space font](docs/site/6-english-hud.jpg) | ![English lyrics floating over the hills and on the HUD](docs/site/7-english-world.jpg) | ![The right panel cat turns its head after a click while a local song plays](docs/site/8-cat-reaction.png) |

A Sunrise (Minecraft Java 26.3 in Rust) client mod: the synced lyrics of the song you're listening to, line by line,
on your HUD and floating in the world around you.

- Finds the song through the system media controls (Windows; Linux with `playerctl`): Spotify, browsers, players.
- Looks the lyrics up on [LRCLIB](https://lrclib.net) at runtime, or uses your own `.lrc` files in
  `config/sunnylyrics/lyrics/`. **It ships no lyrics** and keeps found ones in memory only.
- On the HUD (Ribbon, Card, Compact, Floating, Karaoke strip), in the world (Ahead or Sky: each new line goes where you can read it), or both; world text drawn smooth at any distance.
- Ten lyric fonts with matching Arabic, Cyrillic, Japanese and Chinese fonts; styles Classic, Vibrant, Rainbow, Album colours and Scene; colours from the surroundings.
- Settings in Options > Mods; keys ' (show/hide) and ; (Lyrics panel); a W guide page.
- Reduce motion (Settings > Behaviour): turns off the HUD fades, the line slides, the gliding progress bar and the settings fade, so everything changes at once.

## Verification

Measured 2026-12-06 on the released v0.1.2 (Sunrise Dev 814d486, Windows, 120 FPS): inside the mod, the default setting (in the world, Ahead, Classic) costs 0.054 ms a frame, within the 0.1 ms budget. The animated styles and lyrics on the HUD and in the world at once cost up to 0.16 ms (Scene). Two matched pairs with and without the mod added 0.22 ms to the client frame idle and 0.12 ms walking; the frame rate stayed at 120 FPS.

The English HUD, Scene lyrics, and panel cat interaction were verified in game. Album cover upload and the combined W-guide check with GuideME are still unverified. Launcher 1.3.11 rejected the current GuideME package in combined builds. Kopuz and Linux gameplay also remain unverified; the Spotify party player was checked in game on 2026-12-06.

Clean-room design by Joeypc6's team (`../spec`).

## Credits

- Cat art by xmilon (Sunrise team), from Sunrise (The Sunrise contributors), used with permission: the Siamese and tabby on the panel are rendered from the Sunrise
  launcher's cat (`src/cat.rs`, from sunrise-org/sunny's site art). Required Notice: Copyright The Sunrise
  contributors (https://github.com/sunrise-org/sunrise-launcher), PolyForm Shield 1.0.0. Behind one switch (`game/cats.rs` `CATS`).
- Kopuz support follows Kopuz's public API description (https://github.com/Kopuz-org/kopuz, EUPL-1.2: `docs/api.md`,
  `shared/proto/proto/kopuz.proto`). No Kopuz code is included.
- [GNU Unifont](https://unifoundry.com/unifont/) 17.0.01 glyph metrics (Arabic and other complex-script letter widths),
  copyright Roman Czyborra, Paul Hardy, Qianqian Fang, Andrew Miller, David Corbett, Johnnie Weaver, Jungshik Shin,
  Luis Alejandro Gonzalez Miranda and other contributors. Dual-licensed (SIL OFL 1.1, or GNU GPL v2 or later with the
  font embedding exception); used here under the SIL OFL 1.1. Years and details in `NOTICE`.

## Licence

PolyForm Shield 1.0.0 with the Sunrise Additional Terms 1.0 (`LICENSE.txt`). Author: Joeypc6.

## Layout

- `src/logic`: the rules with their unit tests (no Sunrise types).
- `src/platform`: the OS media session and HTTP.
- `src/engine.rs`: follows the song, runs lookups on worker threads, the cache and the clock.
- `src/game`: settings, keys, HUD, world labels, the panel.
- `assets/sunnylyrics`: `lang/en_us.json` (from `tools/make_lang.py`) and the guide.
