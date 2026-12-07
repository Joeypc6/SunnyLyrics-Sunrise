# Changelog

## 0.1.4 (2026-12-07)

Hotfix release for Sunrise Dev 814d486.

- Listening parties: hardened against malformed or flooding packets from other players (bounded queues, bounded worker threads, safe number handling).
- Performance: the now-playing card's background and colour swatch are drawn from one cached picture instead of dozens of fills. Above GUI scale 1, the swatch's slanted band edges can sit a pixel differently.
- GNU Unifont credit added.
- Listening parties: the host role is only taken when you start or accept a party; invites are rate-limited and de-duplicated.

## 0.1.3 (2026-12-07)

For Sunrise Dev 814d486.

- Performance: much less work per frame. Each line's layout is kept instead of redone, nothing is drawn when nothing is visible, the song state is shared between the HUD and the world, there are fewer draw calls, and the card's colour swatch draws with fewer fills. Numbers in PARITY.md.
- Settings: grouped into sections with an aligned column, scrolling with a scrollbar, and a highlight on the row under the mouse.
- Smoother motion: the HUD fades in and out, the settings screen fades open, and the progress bar glides over a seek instead of jumping.
- New "Reduce motion" option turns the fades, slides and gliding bar off.

## 0.1.2

For Sunrise Dev 814d486.

- Spotify party player checked in game: a guest's Spotify plays the host's song at the host's position and follows skips.
- Spotify party player: if starting the party song fails, it is tried again after a short wait instead of leaving you on your own song.
- Completeness 93% (PARITY.md).

## 0.1.1

For Sunrise Dev 814d486. The 0.1.1-alpha.4 build as a full release; song detection from browsers confirmed in game. Completeness 90% (PARITY.md).

## 0.1.1-alpha.4

For Sunrise Dev 814d486.

- Smooth lyrics in the world: the mod draws its own text from distance fields, so lines stay sharp up close and far away.
- Ten lyric fonts (Neon, Neon script, Arcade, Terminal, Pixel, Sign, Retro, Handwritten, Marker, Space), each with matching fonts for Arabic, Cyrillic, Japanese and Chinese.
- Arabic letters are full size in every font, and right-to-left lines whose brackets were typed for the eye are repaired.
- World lines come along when you fly up or down instead of sliding the other way.
- Placements Ahead and Sky: each new line goes where you can read it and always fits the screen.
- Colours from the surroundings: world lyrics take on the colour of what is around you.
- Settings with a live preview, switches and dropdown lists; long song titles scroll; text stays inside its borders.
- The panel cats react when clicked; choose your cats and your music app.
- macOS: Spotify and Apple Music detection (not yet tested on a Mac).
- Linux: Spotify request credentials go to curl through stdin.

## 0.1.1-alpha.3

For Sunrise Dev 814d486.

- New placements, switched with the Placement button on the ; panel: Karaoke strip (HUD), In the sky and Ring around me (world), beside the HUD, Follow me and Left where sung.
- Follow me keeps a steady distance at any speed (walking, sprinting, flying, elytra, riding, falling) and turns with your view smoothly at any frame rate.
- World lines stay in open air: before a wall or block they move in front of it and shrink to look the same size.
- World and animated HUD lyrics are drawn from retained text, cutting their frame cost.
- Thai and Indic marks in titles and lines sit on their letters.
- The panel cats walk and make the tail heart at every GUI scale.
- Linux: Spotify request credentials go to curl through stdin.

## 0.1.1-alpha.2

For Sunrise Dev 814d486. See the release notes on GitHub.

## 0.1.0

First release, for Sunrise Dev ba1f24e.
