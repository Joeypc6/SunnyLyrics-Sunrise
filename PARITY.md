# Sunny Lyrics: completeness audit

Audited 2026-12-05 against the mod's own plan (Sunny Lyrics is a clean-room original, so there is no Java mod to match). Each status rests on the code plus tests or in-game evidence from the Windows PC (runs on the Linux VM never count); a feature with no evidence on a current build is marked Untested. The current release is v0.1.1-alpha.2 for Sunrise Dev 814d486.

**Score: 22 of 34 rows work = 65%.**

| Area | Feature | Status | Evidence / notes |
|---|---|---|---|
| Source | Windows song detection (system media controls) | Works | In game on Dev 814d486 with a media fixture, 2026-12-03 |
| Source | Spotify desktop app | Works | In game with real Spotify songs, 2026-11-28/29 |
| Source | Browsers and other players | Untested | A silent page in Edge registered no media session in testing; no real browser check |
| Source | Linux song detection (`playerctl`) | Untested | Code only |
| Source | macOS song detection | Missing | Not built |
| Source | Kopuz (song and its own lyrics) | Untested | Code only |
| Lyrics | LRCLIB lookup | Works | In game, many languages |
| Lyrics | Free-text search and accent-free retry | Works | Unit tests; Turkish song found in game |
| Lyrics | Your own `.lrc` files | Works | In game on Dev 814d486, 2026-12-03; again in PC run fixes-1 on Dev 814d486, source 327c7fd, 2026-12-05 ("Local file" on the panel) |
| Lyrics | "No lyrics found" message | Works | In game, 2026-11-28 |
| Lyrics | Online lookups off (local files only) | Untested | Code only |
| HUD | Ribbon layout | Works | In game on Dev 814d486 |
| HUD | Card layout | Works | In game, 2026-11-27/29 |
| HUD | Compact layout | Works | PC run fixes-1 on Dev 814d486, source 327c7fd, 2026-12-05 (shot 04-compact) |
| HUD | Floating layout | Works | PC run fixes-1 on Dev 814d486, source 327c7fd, 2026-12-05 (shot 05-floating) |
| HUD | Karaoke styles (Classic, Vibrant, Rainbow, Album colours) | Works | In game, 2026-11-27/28 |
| HUD | Now-playing card with album cover | Works | PC run fixes-1 on Dev 814d486, source 327c7fd, 2026-12-05: the Windows media fixture's cover shows on the card (shot 03-card) |
| Scripts | Arabic, Persian, Urdu (joined, right to left) | Works | In game, 2026-11-29 |
| Scripts | Hindi, other Indic scripts, Thai | Buggy | Lyric lines are right; marks in the card's song title are spaced apart (fixed in development, not released) |
| Scripts | Chinese, Japanese, Korean wrapping | Works | In game, 2026-11-28 |
| World | Scene style (lyrics floating in the world) | Works | In game on Dev 814d486 |
| World | Other world styles and Follow me | Works | In game, 2026-11-27 |
| Panel | Lyrics panel: now playing, seek, play/pause | Works | In game on Dev 814d486 |
| Panel | Line and word timing offsets | Works | In game, 2026-11-27 |
| Panel | Settings pages and colour picker | Works | In game on Dev 814d486 |
| Panel | Animated cats (actions, coats, walks, tail heart, click) | Works | PC run fixes-1 on Dev 814d486, source 327c7fd, 2026-12-05: at GUI scale 4 both cats walk, the right one walks over, they sit back to back under the heart and go home (shots 07-cats-01..30); click reaction checked earlier. Fixed in development, not released |
| Game | Quiets Minecraft's music while a song plays | Works | In game, 2026-11-28 |
| Game | W guide page (GuideME) | Untested | Launcher 1.3.11 rejected the GuideME package in combined builds |
| Game | Translations (8 languages) | Works | Asset pre-check, 215 keys |
| Party | Listening party over LAN or a server (join, sync) | Untested | Worked on older builds (2026-11-27); not checked on Dev 814d486 |
| Party | Co-hosts and host handover | Untested | Worked on older builds; not checked on Dev 814d486 |
| Party | Spotify party player | Untested | Needs Spotify Premium and a test app id |
| Party | Kopuz party player | Untested | Code only |
| Performance | Within 0.1 ms a frame | Buggy | PC run fixes-1 on Dev 814d486, source 327c7fd, 2026-12-05, hook timer: lyrics on the HUD cost 0.03-0.06 ms a frame (within budget); lyrics in the world add 0.08-0.19 ms a frame (over budget) |
