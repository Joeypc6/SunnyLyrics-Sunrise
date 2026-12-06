# Sunny Lyrics

Sunny Lyrics zeigt den Text des Songs, den du hörst, Zeile für Zeile im Takt der Musik: im HUD und schwebend in der Welt
um dich herum.

## Erste Schritte

Spiel einen Song in Spotify, einem Webbrowser oder einem Musik-Player ab, der in der Mediensteuerung deines Systems
erscheint. Sunny Lyrics findet ihn von selbst. Eine Anmeldung ist nicht nötig.

- **Windows:** funktioniert mit allem im Medien-Flyout (dem Lautstärke-Popup).
- **Kopuz:** Sunny Lyrics spricht direkt mit Kopuz und nutzt dessen eigene Songtexte (wortgenau, wo vorhanden), unter
  Windows, Linux und macOS.
- **Linux:** braucht den Befehl `playerctl`.
- **macOS:** Spotify und Apple Music werden erkannt. Beim ersten Mal fragt macOS, ob Minecraft sie steuern darf; erlaube es
  (Systemeinstellungen > Datenschutz & Sicherheit > Automation). Andere Player werden auf macOS nicht erkannt.

Spielen mehrere Apps gleichzeitig, wählt **Musik-App** (Tab Sync), welcher gefolgt wird: Spotify, Kopuz oder dein Browser. Dann wird nur deren Lied gezeigt, und nichts, solange sie nicht spielt. **Erkennen** (Standard) folgt dem Lied, das dein System als aktuell meldet.

## Woher die Songtexte kommen

1. **Kopuz-Songtexte,** wenn der Song in Kopuz läuft.
2. **Deine eigenen Dateien.** Lege `.lrc`- (synchron) oder `.txt`-Dateien (reiner Text) in `config/sunnylyrics/lyrics/`
   ab, benannt `Artist - Title.lrc` oder `Title.lrc`. Deine gewinnen immer.
3. **LRCLIB.** Sonst wird der Song auf lrclib.net gesucht, einer kostenlosen öffentlichen Songtext-Datenbank. Nur
   Titel, Interpret, Album und Länge werden gesendet.

Die Mod bringt keine Songtexte mit und hält gefundene nur im Speicher, bis du das Spiel beendest.

## Stile

Wähle einen Look mit **Stil** auf der Seite Einstellungen (Tab Anzeige):

- **Szene**: Jede Zeile erscheint irgendwo in der Welt um dich (über einem Tier oder Spieler in der Nähe oder
  knapp vor dir), Buchstabe für Buchstabe in einer eigenen leuchtenden Farbe, mit Funkeln; dann verblasst sie und die
  nächste erscheint woanders. **Szenenfarben** wählt jede Zeile eine neue Farbe, deine Hervorhebungsfarbe oder die
  Albumfarben. Mit **Songtext zeigen** auf Im HUD oder
  Beides erscheint der Songtext auch im HUD, mit allen HUD-Einstellungen.
- **Lebhaft**: Die Wörter leuchten beim Singen in fließenden, sonnigen Farben auf, mit sanftem Glühen, leichter Welle
  und hüpfendem aktuellem Wort. In der Welt wippen und treiben die Wörter, und Noten steigen um sie auf.
- **Regenbogen**: Jeder Buchstabe hat seine eigene Farbe, die über die Zeile wandert.
- **Albumfarben**: Farben aus dem Cover des Songs (Windows).
- **Klassisch** (Standard): einfache Farben, keine Bewegung. Am schonendsten für die Bildrate: die anderen Stile und Songtexte in der Welt zeichnen in jedem Bild mehr Text.

**Schriftart** (Tab Anzeige) legt die Schrift der Liedtexte fest, im HUD und in der Welt: die des Spiels, Neon, Neon-Schreibschrift, Arcade, Terminal, Pixel, Schild, Retro, Handschrift, Marker oder Weltraum; **Fett** macht sie dicker. Die Vorschau unten auf der Einstellungsseite zeigt deine Liedtexte so, wie sie aussehen werden. Die zwei Katzen auf dem Fenster sind jedes Mal ein neues Paar (**Katzen: Zufällige Katzen**), oder du wählst sie mit **Katzen wählen**.

Der Tab **Vorlagen** hat fertige Looks (Schlicht, Neon, MUSIK, Regenbogenwelle, Karaoke, Sonnenuntergang, RETRO, Mitternacht, Verträumt, POSTER): ein Klick setzt Stil, Schrift und Farben auf einmal; jede Kachel zeigt ihren Look.

### Wo die Zeilen stehen

**Platzierung** (Tab Welt oder der Platzierungs-Knopf im `;`-Fenster) legt fest, wo die Zeilen in der Welt stehen,
immer eine Zeile auf einmal:

- **Vor dir** (Standard): jede Zeile etwa 15 Blöcke vor dir, abwechselnd rechts und links, etwas über Augenhöhe, dir
  zugewandt. Beim Gehen bleibt sie stehen; ab 7 Blöcken pro Sekunde wird sie mitgenommen (ab 20 ganz), und neue Zeilen
  kommen weiter hinaus und größer. **Abstand** und **Höhe** verschieben sie.
- **Himmel**: jede Zeile hoch oben auf einem Ring, 20 Blöcke um dich und 14 hoch, abwechselnd vorne, rechts und links,
  zu dir herab geneigt.

Die Zeilen sind durch Wände zu sehen (**Durch Wände sehen**, standardmäßig an). **Liedtextfarben** (Tab Anzeige, für Klassisch und für Szene mit deiner Hervorhebungsfarbe): **Aus der Umgebung** (Standard) färbt die Liedtexte nach dem, was um dich ist, im HUD und in der Welt: feurig an Feuer oder Lava, lila im Wirrwald oder bei Endermen, grün bei Zombies oder in grüner Landschaft; wo nichts in der Nähe eine Farbe hat, behalten sie deine Hervorhebungsfarbe. **Feste Farben** nimmt die Text- und Hervorhebungsfarbe, die du wählst. Einstellungen, die bei deiner übrigen Wahl nichts ändern, sind ausgeblendet. **Platzierung: HUD** zeigt sie
stattdessen auf dem Bildschirm.

## HUD-Layouts

Im Tab HUD der Einstellungen ändert **HUD-Layout**, wie der Songtext auf dem Bildschirm sitzt (Szene zeigt ihn stattdessen
in der Welt):

- **Band**: die Zeilen auf einem weichen Feld.
- **Karte**: eine dunkle Glaskarte mit Song, seinen Farben, einem kleinen Equalizer, den Zeilen und einem
  Fortschrittsbalken. Sie bleibt, wenn ein Song keinen Songtext hat.
- **Kompakt**: eine Zeile auf einer schmalen Leiste mit Fortschrittslinie.
- **Schwebend**: die Zeilen ohne Feld.

**Sichtbare Zeilen** setzt 1, 3 oder 5 Zeilen. Solange ein Song läuft, steht oben links eine Karte mit Cover, Name, Interpret und Zeit (Tab Anzeige: **Song-Karte**: Oben rechts, Oben links oder Aus; ohne **Karte dauerhaft zeigen** erscheint sie nur 5 Sekunden lang, wenn ein Song beginnt).

Solange dein Song läuft, wird Minecrafts eigene Musik ausgeblendet und kehrt danach zurück (**Minecraft-Musik leiser**).
Der Songtext verschwindet 5 Sekunden nach Pause oder Stopp deiner Musik (**Bei Pause ausblenden**).

Songs aus dem Browser (YouTube und Ähnliches): Der Name „Artist - Title (Official Video)“ wird aufgeteilt und bereinigt,
und ein Video, das länger als der Song läuft, findet trotzdem seinen Songtext; verschiebe **Zeilen-Timing**, wenn das
Video ein Intro hat. Sunny Lyrics kann die Untertitel einer Webseite nicht lesen: Keine Minecraft-Mod kann in deinen
Browser sehen.

## Tasten

- **'** (Apostroph): Songtext ein- oder ausblenden.
- **;**: das Songtext-Panel öffnen.
- **Vorheriger Titel**, **Wiedergabe / Pause**, **Nächster Titel**: nicht belegt, bis du Tasten wählst.

Ändere sie unter Optionen > Steuerung > Sunny Lyrics.

## Das Songtext-Panel

- **Läuft gerade**: der Song, dein Player und die Zeit, mit **◀◀**, **−10 s**, **▶ ❚❚**, **+10 s** und **▶▶** für
  deinen Musik-Player.
- **Zeilen-Timing**: Kommen Zeilen zu früh oder zu spät, drücke **−50 −10 +10 +50** (ms) für diesen Song; **↺**
  setzt zurück.
- **Wort-Timing**: Läuft die Wort-für-Wort-Füllung dem Gesang voraus oder hinterher, drücke dieselben Tasten. Dieser
  Wert gilt für jeden Song (er steht auch auf der Seite Einstellungen).
- **Dateien neu laden**, **Cache leeren** und **Songtext-Ordner**.
- **Partys …**, **Einstellungen …**, **Songtext aus** und **Fertig** unten.

## Hörpartys

Teile mit allen auf dem Server, was du hörst. Drücke im Songtext-Panel **Partys …**:

- Die Liste zeigt live jede Party auf dem Server: den Host, den Song und wie viele zuhören.
- **Beitreten**, um mitzuhören, **Verlassen**, um aufzuhören, **Beenden** für deine eigene oder **Eigene Party
  starten**. Mehrere Partys können gleichzeitig laufen, eine pro Host.
- **Als Host** bestimmst du die Musik: Tippe einen Song bei **Song ändern** ein und drücke Enter (Kopuz, oder Spotify,
  wenn du Spotify spielst und verbunden hast, spielt den ersten Treffer), und nutze **◀◀ −10 s ▶ ❚❚ +10 s ▶▶**. Alle
  folgen deinem Player.
- **Steuerung teilen**: Unter deinen Reglern hat jeder Zuhörer **Co-Host** (er kann den Song ändern, pausieren,
  überspringen und ±10 s auf deinem Player springen) und **Zum Host machen** (übergibt die Party; du bleibst als
  Zuhörer dabei).
- **Als Mitglied** siehst du den Songtext des Hosts im selben Moment. **Wiedergabe** wählt, wie du den Song hörst: **Aus**
  (nur Songtext, spiel ihn selbst ab), **Spotify** oder **Kopuz**. Sunny Lyrics sendet nie Musik: Dein eigener Player
  spielt sie ab.
- Eine Party endet, wenn der Host sie beendet oder den Server verlässt. Sie braucht Sunny Lyrics auf dem Server (oder im
  Einzelspieler, für LAN geöffnet).

### Partys in Kopuz abspielen

Mit **Wiedergabe: Kopuz** findet Sunny Lyrics den Song des Hosts in Kopuz (kopuz.moe, ein kostenloser Musik-Player),
startet ihn an der Position des Hosts, pausiert und setzt mit dem Host fort und holt ihn zurück, wenn er abdriftet.
Lass Kopuz einfach laufen; der Song muss in deiner Kopuz-Bibliothek oder einer ihrer Quellen sein.

### Partys auf Spotify abspielen

Mit **Spotify Premium** startet **Wiedergabe: Spotify** jeden Song auf **deinem eigenen Spotify** an der Position des
Hosts. Dafür brauchst du eine eigene Spotify-App (Spotify erlaubt das nur so):

1. Melde dich auf developer.spotify.com an, öffne das Dashboard und erstelle eine App.
2. Füge die Redirect-URI `http://127.0.0.1:43127/callback` hinzu und hake **Web API** an.
3. Kopiere die **Client ID** der App.
4. Drücke auf der Seite Partys **Spotify einrichten …**: Es öffnet `config/sunnylyrics/`. Füge die ID in `spotify.json`
   ein: `{"client_id": "your id"}`.
5. Drücke **Spotify verbinden** und melde dich im Browser an. Sunny Lyrics bittet nur um das Lesen und Steuern der
   Wiedergabe.

- Spotify muss auf einem Gerät geöffnet sein (diesem PC oder deinem Handy).
- Wählst du selbst einen anderen Song, steuert die Party nicht mehr: Drücke **Party-Song fortsetzen**, um
  zurückzukehren.
- Nur ein Anmelde-Token wird gespeichert, in `config/sunnylyrics/spotify-token.json`. **Spotify trennen** löscht ihn.

## Einstellungen

Jede Einstellung steht auf der Seite **Einstellungen**: Drücke **Einstellungen …** im Songtext-Panel oder **Config**
für Sunny Lyrics in der Mod-Liste. Farben haben **Wählen …**: Ziehe im Quadrat und auf der Farbtonleiste, klicke eine
Vorgabe oder tippe einen Hex-Code, dann **Farbe nutzen**. Tabs:

- **Anzeige**: wo der Songtext erscheint, Stil, Farben, Textschatten, Song-Karte, Spielmusik und Ausblenden bei Pause.
- **HUD**: das Layout (Band, Karte, Kompakt, Schwebend), sichtbare Zeilen, Position, Größe, Hintergrund und Verschiebung.
- **Welt**: Platzierung, Abstand, Höhe, Textgröße, Leuchten, Funkeln.
- **Sync**: Zeilen- und Wort-Timing für jeden Song, Online-Suche, deine `.lrc`-Dateien, reiner Text.
- **Party**: welcher Player Party-Songs abspielt.

Zeige auf eine Einstellung, um zu sehen, was sie bewirkt. **‹ ›** ändern eine Zahl schrittweise, **« »** in
Zehnerschritten; **Tab zurücksetzen** stellt den Tab auf die Standardwerte.
