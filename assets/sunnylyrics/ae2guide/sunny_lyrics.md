# Sunny Lyrics

Sunny Lyrics shows the words of the song you're listening to, line by line in time with the music: on your HUD, and
floating in the world around you.

## Getting started

Play a song in Spotify, a web browser or any music player that shows up in your system's media controls. Sunny Lyrics
finds it by itself. No sign-in is needed.

- **Windows:** works with anything in the media flyout (the volume pop-up).
- **Kopuz:** Sunny Lyrics talks to Kopuz directly and uses Kopuz's own lyrics (word-timed where it has them), on
  Windows, Linux and macOS.
- **Linux:** needs the `playerctl` command.
- **macOS:** Spotify and Apple Music are seen. The first time, macOS asks whether Minecraft may control them; allow it
  (System Settings > Privacy & Security > Automation). Other players aren't seen on macOS.

If several apps play at once, **Music app** (Sync tab) picks the one to follow: Spotify, Kopuz or your browser. Then only its song shows, and nothing while it isn't playing. **Detect** (default) follows the song your system calls current.

## Where the lyrics come from

1. **Kopuz's lyrics,** when the song plays in Kopuz.
2. **Your own files.** Put `.lrc` (synced) or `.txt` (plain) files in `config/sunnylyrics/lyrics/`, named
   `Artist - Title.lrc` or `Title.lrc`. Yours always win.
3. **LRCLIB.** Otherwise the song is looked up on lrclib.net, a free public lyrics database. Only its title, artist,
   album and length are sent.

The mod ships no lyrics and keeps found ones only in memory until you quit.

## Styles

Pick a look with **Style** on the Settings page (Display tab):

- **Scene**: each line appears somewhere in the world around you (above a nearby animal or player, or
  just ahead), letter by letter in its own glowing colour, with sparkles; then it fades and the next line pops up
  somewhere else. **Scene colours** picks a new colour each line, your highlight colour or the album's colours. With **Show lyrics** on the HUD or Both, the HUD
  lyrics show too, with every HUD setting.
- **Vibrant**: the words light up in flowing sunny colours as they're sung, with a soft glow, a gentle wave
  and the current word popping up. In the world, words bob and drift and notes rise around them.
- **Rainbow**: every letter its own colour, sweeping along the line.
- **Album colours**: colours taken from the song's cover art (Windows).
- **Classic** (default): plain colours, no motion. The lightest on your frame rate: the other styles and lyrics in the world draw more text every frame, so in a big modpack keep Classic on the HUD.

**Font** (Display tab) sets the lyrics' font, on the HUD and in the world: the game's own, Neon, Neon script, Arcade, Terminal, Pixel, Sign, Retro, Handwritten, Marker or Space; **Bold** thickens it. The preview at the bottom of the Settings page shows your lyrics as they will look. The two cats on the panel are a new pair each time (**Cats: Random cats**), or pick them with **Choose my cats**.

The **Presets** tab has ready looks (Clean, Neon, MUSIC, Rainbow wave, Karaoke, Sunset, RETRO, Midnight, Dreamy, POSTER): click one to set the style, font and colours at once, each tile drawn in its own look.

### Where lines go

**Placement** (World tab, or the Placement button on the `;` panel) sets where lines in the world go, one line at a
time:

- **Ahead** (default): each line about 15 blocks out in front of you, to the right and the left in turn, a little
  above eye height, facing you. It stays where it is while you walk; moving faster than 7 blocks a second carries it
  along (all the way from 20), and new lines go further out and bigger. **Distance** and **Height** move it.
- **Sky**: each line up on a ring 20 blocks round and 14 high, ahead, right and left in turn, leaning down to face you.

Lines show through walls (**See through walls**, on by default). **Lyric colours** (Display tab, for Classic, and for Scene with your highlight colour): **From the surroundings** (default) tints the lyrics by what is around you, on the HUD and in the world: fiery by a fire or lava, purple in a warped forest or near endermen, green near zombies or in green country; where nothing around has a colour, they keep your highlight colour. **Fixed colours** uses the text and highlight colours you pick. Settings that change nothing with your other choices are hidden. **Placement: HUD** shows them on your screen instead.

## HUD layouts

On the Settings page's HUD tab, **HUD layout** changes how lyrics sit on your screen (Scene shows them in the world
instead):

- **Ribbon**: the lines on a soft panel.
- **Card**: a dark glass card with the song, its colours, a small equaliser, the lines and a progress bar. It stays
  when a song has no lyrics.
- **Compact**: one line on a thin bar with a progress line.
- **Floating**: the lines with no panel.

**Lines shown** sets 1, 3 or 5 lines. While a song plays, a card with its cover, name, artist and time stays at the top left (Display tab: **Now-playing card**: top right, top left or off; turn off **Keep the card shown** to show it for 5 seconds when a song starts).

While your song plays, Minecraft's own music fades out and comes back after (**Quiet Minecraft's music**). Lyrics hide
5 seconds after your music pauses or stops (**Hide when paused**).

Songs from a browser (YouTube and the like): the "Artist - Title (Official Video)" name is split and cleaned, and a
video that runs longer than the song still finds its lyrics; nudge **Line timing** if the video has an intro. Sunny
Lyrics can't read a web page's own captions: no Minecraft mod can see inside your browser.

## Keys

- **'** (apostrophe): show or hide the lyrics.
- **;**: open the Lyrics panel.
- **Previous track**, **Play / pause**, **Next track**: not bound until you pick keys.

Change them in Options > Controls > Sunny Lyrics.

## The Lyrics panel

- **Now playing**: the song, your player and the time, with **◀◀**, **−10 s**, **▶ ❚❚**, **+10 s** and **▶▶** for
  your music player.
- **Line timing**: if lines come early or late, press **−50 −10 +10 +50** (ms) for this song; **↺** resets.
- **Word timing**: if the word-by-word fill runs ahead or behind the singing, press the same buttons. This one is kept
  for every song (it is also on the Settings page).
- **Reload files**, **Clear cache** and **Lyrics folder**.
- **Parties…**, **Settings…**, **Hide lyrics** and **Done** along the bottom.

## Listening parties

Share what you're listening to with everyone on the server. Press **Parties…** on the Lyrics panel:

- The list shows every party on the server, live: the host, the song and how many are listening.
- **Join** to listen along, **Leave** to stop, **End** your own, or **Start your own party**. Several parties can run
  at once, one per host.
- **As the host** you pick the music: type a song in **Change song** and press Enter (Kopuz, or Spotify when you
  play Spotify and have it connected, plays the first match), and use **◀◀ −10 s ▶ ❚❚ +10 s ▶▶**. Everyone follows
  your player.
- **Sharing control**: under your controls each listener has **Co-host** (they can change the song, pause, skip and
  move ±10 s on your player too) and **Make host** (hands the party over; you stay in it as a listener).
- **As a member** you see the host's lyrics at the same moment. **Play on** picks how you hear the song: **Off**
  (lyrics only, play it yourself), **Spotify** or **Kopuz**. Sunny Lyrics never sends music: your own player plays it.
- A party ends when its host ends it or leaves the server. It needs Sunny Lyrics on the server (or in single player,
  opened to LAN).

### Playing parties in Kopuz

With **Play on: Kopuz**, Sunny Lyrics finds the host's song in Kopuz (kopuz.moe, a free music player), starts it at
the host's position, pauses and resumes with the host and moves it back if it drifts. Just have Kopuz running; it
needs the song in your Kopuz library or one of its sources.

### Playing parties on Spotify

With **Spotify Premium**, **Play on: Spotify** starts each song on **your own Spotify** at the host's position. It
needs a Spotify app of your own (Spotify only allows this through one):

1. Sign in at developer.spotify.com, open the Dashboard and create an app.
2. Add the redirect URI `http://127.0.0.1:43127/callback` and tick **Web API**.
3. Copy the app's **Client ID**.
4. Press **Set up Spotify…** on the Parties page: it opens `config/sunnylyrics/`. Paste the id into `spotify.json`:
   `{"client_id": "your id"}`.
5. Press **Connect Spotify** and sign in in the browser. Sunny Lyrics asks only to read and control playback.

- Spotify must be open on a device (this PC or your phone).
- If you pick another song yourself, the party stops steering: press **Resume party song** to go back.
- Only a sign-in token is kept, in `config/sunnylyrics/spotify-token.json`. **Disconnect Spotify** deletes it.

## Settings

Every setting is on the **Settings** page: press **Settings…** on the Lyrics panel, or **Config** for Sunny Lyrics
in the Mods list. Colours have **Choose…**: drag on the square and the hue bar, click a preset or type a hex code,
then **Use colour**. Tabs:

- **Display**: where lyrics show, the style, colours, text shadow, the now-playing card, game music and hiding when paused.
- **HUD**: the layout (Ribbon, Card, Compact, Floating), lines shown, position, size, background and offsets.
- **World**: placement, distance, height, text size, glow, sparkles.
- **Sync**: line timing and word timing for every song, online lookups, your `.lrc` files, plain lyrics.
- **Party**: which player plays party songs.

Point at a setting to see what it does. **‹ ›** step a number, **« »** step it ten times; **Reset tab** puts the tab
back to its defaults.
