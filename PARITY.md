# Sunny Lyrics: completeness audit

Audited 2026-12-05 against the mod's own plan (Sunny Lyrics is a clean-room original, so there is no Java mod to match). Each status rests on the code plus tests or in-game evidence from the Windows PC (a Linux VM run counts only for Linux-only rows); a feature with no evidence on a current build is marked Untested. Updated 2026-12-06. The current release is v0.1.2 for Sunrise Dev 814d486.

**Score: 38 of 42 rows work = 90%.** Performance is Partly: the default setting is within the 0.1 ms budget, and some styles are over it (re-measured on v0.1.2, 2026-12-06).

Rows with evidence from source 7025bc9, 1db42b5 or 29c7a79 (Sync, Offline and error states, Readable in every situation, Performance) were tested on the development source; that code is in this repository and ships in v0.1.2.

| Area | Feature | Status | Evidence / notes |
|---|---|---|---|
| Source | Windows song detection (system media controls) | Works | In game on Dev 814d486 with a media fixture, 2026-12-03 |
| Source | Spotify desktop app | Works | In game with real Spotify songs, 2026-11-28/29 |
| Source | Browsers and other players | Works | In game on the Windows PC, 2026-12-06 (development build lyrics814-ui5): a YouTube song playing in Chrome was detected (Chrome icon on the card, title and artist) and its synced lyrics shown in the world. Other players: every scripted PC run plays its song through a Windows media player session |
| Source | Linux song detection (`playerctl`) | Works | Linux VM run 20261205-125609 on Dev 814d486, current development source (a VM run counts for Linux-only rows, user, 2026-12-05): an MPRIS player's song found through `playerctl`, 59 synced lines from LRCLIB on the HUD, and the panel's play/pause and +10 s reach the player (its log: paused, playing, position +11.6 s) |
| Source | macOS song detection | Untested | Written on the development source (29c7a79): Spotify and Apple Music through `osascript`, asking only players that are already running, with the panel controls sent to the same app. The parser and controls are unit-tested, and the mod type-checks and passes clippy for aarch64-apple-darwin. Not yet run on a Mac |
| Source | Kopuz (song and its own lyrics) | Untested | Code only |
| Lyrics | LRCLIB lookup | Works | In game, many languages |
| Lyrics | Free-text search and accent-free retry | Works | Unit tests; Turkish song found in game |
| Lyrics | Your own `.lrc` files | Works | In game on Dev 814d486, 2026-12-03; again in PC run fixes-1 on Dev 814d486, source 327c7fd, 2026-12-05 ("Local file" on the panel) |
| Lyrics | "No lyrics found" message | Works | In game, 2026-11-28 |
| Lyrics | Online lookups off (local files only) | Works | PC run fixes-3o on Dev 814d486, 2026-12-05 (source 327c7fd): Fetch online set Off on the Sync tab, the local file removed, Reload files: the panel says "Online lookups are off" and the HUD "No local lyrics (online lookups are off)"; the file back, its lyrics return |
| HUD | Ribbon layout | Works | In game on Dev 814d486 |
| HUD | Card layout | Works | In game, 2026-11-27/29 |
| HUD | Compact layout | Works | PC run fixes-1 on Dev 814d486, source 327c7fd, 2026-12-05 (shot 04-compact) |
| HUD | Karaoke strip layout | Works | PC run fixes-place6 on Dev 814d486, 2026-12-05 (source ca77f5c): a full-width band with the line filling as it is sung and the next line under it (shot strip-2) |
| HUD | Floating layout | Works | PC run fixes-1 on Dev 814d486, source 327c7fd, 2026-12-05 (shot 05-floating) |
| HUD | Karaoke styles (Classic, Vibrant, Rainbow, Album colours) | Works | In game, 2026-11-27/28 |
| HUD | Now-playing card with album cover | Works | PC run fixes-1 on Dev 814d486, source 327c7fd, 2026-12-05: the Windows media fixture's cover shows on the card (shot 03-card) |
| Scripts | Arabic, Persian, Urdu (joined, right to left) | Works | In game, 2026-11-29 |
| Scripts | Hindi, other Indic scripts, Thai | Works | PC runs fixes-2b (Thai) and fixes-3h (Hindi) on Dev 814d486, 2026-12-05: titles on the card and lyric lines drawn with letters joined on their headline and marks on their letter (native-resolution screenshots); the game's own glyph widths match the mod's Unifont table (probe in run fixes-4p). Conjuncts show as a letter with a virama, as in the game's font. Fixed in development, not released |
| Scripts | Chinese, Japanese, Korean wrapping | Works | In game, 2026-11-28 |
| World | Scene style (lyrics floating in the world) | Works | In game on Dev 814d486 |
| World | Other world styles and Follow me | Works | In game, 2026-11-27; Classic, Vibrant and Rainbow again in PC run fixes-2a on Dev 814d486, 2026-12-05 (drawn from retained meshes, source 4b79ed0) |
| World | Follow me at any speed, kept in open air | Works | PC run fixes-place6 on Dev 814d486, 2026-12-05 (source ca77f5c): the follow probe logged the line 3.51 m from the eye walking, sprinting, in creative flight and sprint-flight, falling (102 m/s) and on an elytra with rockets (84 m/s), in view in every shot; with a stone wall 2 blocks ahead the line sat in front of it at the same apparent size |
| World | In the sky placement | Works | PC run fixes-place6 on Dev 814d486, 2026-12-05 (source ca77f5c): big lines high up ahead, readable looking level or up (shots sky-up, sky-level) |
| World | Ring around me placement | Works | PC run fixes-place6 on Dev 814d486, 2026-12-05 (source ca77f5c): the new line ahead, older ones stepped off to the left round the player (shots ring-ahead, ring-left), in front of a block placed in their way (ring-wall) |
| Panel | Placement button (HUD, Karaoke strip, Follow me, In the sky, Ring around me, Left where sung) | Works | PC run fixes-place6 on Dev 814d486, 2026-12-05 (source ca77f5c): each click moves to the next placement and the label follows |
| Panel | Lyrics panel: now playing, seek, play/pause | Works | In game on Dev 814d486 |
| Panel | Line and word timing offsets | Works | In game, 2026-11-27 |
| Panel | Settings pages and colour picker | Works | In game on Dev 814d486 |
| Panel | Animated cats (actions, coats, walks, tail heart, click) | Works | PC run fixes-1 on Dev 814d486, source 327c7fd, 2026-12-05: at GUI scale 4 both cats walk, the right one walks over, they sit back to back under the heart and go home (shots 07-cats-01..30); click reaction checked earlier. Fixed in development, not released |
| Game | Quiets Minecraft's music while a song plays | Works | In game, 2026-11-28 |
| Game | W guide page (GuideME) | Works | PC run fixes-3g on Dev 814d486, 2026-12-05: GuideME Home lists Sunny Lyrics and `/guideme sunnylyrics` opens its page. GuideME 0.1.6 was built without its optional JEI line for the test, as Launcher 1.3.11 rejects native builds linking built-in JEI ([sunrise-launcher#729](https://github.com/sunrise-org/sunrise-launcher/issues/729)) |
| Game | Translations (8 languages) | Works | Asset pre-check, 215 keys |
| Party | Listening party over LAN or a server (join, sync) | Works | PC run fixes-3p on Dev 814d486, 2026-12-05, two clients over LAN: the host starts a party, the guest sees it in Parties, joins, and its panel follows the host's song and position ("Party: <host>"). A guest finds lyrics itself, so a song only the host has a local file for shows "No lyrics found" for the guest |
| Party | Co-hosts and host handover | Works | PC run fixes-3p on Dev 814d486, 2026-12-05: Co-host marks the guest "co-host"; Make host hands the party over (the old host then shows "Listening with <new host>") |
| Party | Spotify party player | Works | PC run fixes-spotify2 on Dev 814d486, 2026-12-06, v0.1.1 plus commit f44debc621fedc23b1f2a57510b2d9be10537432 (a failed start is tried again; ships in v0.1.2): host and guest over LAN, the guest signed in to Spotify Premium with its own app id. The guest's Spotify started the party song (WILDFLOWER) at the host's position (56.3 s on both, 10 s after joining) and followed the host's 30 s skip (90.0 s on both 8 s later). Without that commit one earlier run left the guest on their own song after a failed start |
| Party | Kopuz party player | Untested | Code only |
| Performance | Within 0.1 ms a frame | Partly | Released v0.1.2 measured on the PC, 2026-12-06 (Dev 814d486, 1280x720, the mod's hook timer over windows of 1000 frames while turning; run fixes-perf17). Within budget: the default (in the world, Ahead, Classic) 0.054 ms, Sky Classic 0.059, Sky Rainbow 0.083, Ahead Vibrant 0.089, HUD Ribbon Classic 0.084, HUD Card Rainbow 0.091, HUD and world with the Karaoke strip 0.092. Over budget: HUD Ribbon Vibrant 0.109, HUD and world Card 0.138, HUD and world Ribbon with Album colours 0.146, Scene 0.163 ms. Matched pairs with and without the mod (runs perf13, default settings): client frame +0.22 ms idle, +0.12 ms walking; 120 FPS kept. The earlier fixes-perf12 result (0.062 ms average) was on source 29c7a79, before the distance-field world text and the new fonts |
| Sync | Accurate over a whole song and across song changes | Works | PC runs fixes-sync1 and fixes-sync3 on Dev 814d486, 2026-12-05: the clock against every player sample stays within 1 ms over 25 windows and 5 song changes; a song played again starts at its first line (sync1 showed the old song's 0:40 for 3 s, because Windows sends the title before the new position; fixed in 7025bc9 and 1db42b5) |
| Lyrics | Offline and error states | Works | PC run fixes-states1 on Dev 814d486, 2026-12-05: with the network switched off for the test, the panel shows "Offline (try 1 of 3)"; once it is back, the 30 s retry gives "No lyrics found"; then a local file is picked up; with the player stopped, "Nothing is playing" with a hint |
| World | Readable in every situation | Works | PC runs fixes-sit1/sit2 and fixes-wide1-3 on Dev 814d486, 2026-12-05: night, underwater, Nether, End, riding a horse, a boat on blue ice, a minecart on powered rails, riptide in rain (Follow me stays 3.5 m ahead throughout), GUI scales 1-4, and 2560x1080. World text now has a soft dark outline for a bright sky, and In the sky sits lower so a 21:9 view keeps it whole |
