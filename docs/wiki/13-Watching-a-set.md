# Watching a set: alerts, the live status file and remote control

Kickline keeps an eye on itself while you play. When something goes wrong it
shows an alert under **Music ›** on the Live page, writes it in the log, and
saves what it saw at that moment so the problem can be looked at afterwards.
It also writes a small **live status file** every second, so another program
on the same computer can follow along. That can be Claude, if you ask it to
watch your set, or your own script.

## The alerts

| Alert | What it means | What to do |
|---|---|---|
| Lights network port … not connected | The network adapter for the lights is unplugged or not up | Check the adapter and its cable. Kickline starts sending again as soon as it's back |
| Lights USB adapter … not connected | The USB DMX adapter was pulled out, or another program is using it | Put it back, or close the other program. Kickline starts sending again by itself |
| Lights output failing | Packets to the lights aren't getting through | Check the cable and the controller's IP. On a Mac, allow Kickline under Local Network |
| Beat unsure for 10 s | The beat tracker can't hear a clear beat. Kickline keeps the last tempo | Busy or quiet parts do this. With rekordbox, LINK on the decks gives the beat directly |
| Lights on the typed tempo | Music is playing but the beat hasn't been found yet | Tap tempo, or wait for a clear kick |
| No sound coming in for 10 s | Kickline hears nothing | Check the audio source in Music settings |
| Not following Link | Link is on a different tempo from the music | Turn on LINK on the rekordbox decks, or turn Link off in Kickline |
| No place found in the track | A track has played for 90 s and Kickline still hasn't found your place in it, by its sound or by its beat | Nothing to do now. The next diagnostics report holds what was compared |
| Auto changed look many times in 10 s | Auto is jumping between looks | Switch on a few more looks for this part of the song, or hold Auto (H) |

When an alert starts, its evidence (the last minute of the per-second record,
the recent looks and the status) is saved in the **alerts** folder next to the
status file. Kickline keeps the newest 30.

Diagnostics shows the alerts too, under **Monitor**, and every diagnostics
report lists all the alerts from the session.

## The log

What happened on a night stays, also after Kickline has closed: a text file for each time it
ran, the last ten of them, in the **logs** folder next to the status file. (**Setup ›
Diagnostics › Event log › Show the files** opens it.)

```
23:40:12.4  track       recognised Some track (place, by its sound)
23:40:27.1  look        Drop · Chase, UV (part change)
23:40:43.2  pressed     skip
23:40:43.3  look        Drop · Bounce, UV (skip)
23:41:02.8  output      warning: ...
```

Each line has the time on your computer's clock. If the last line isn't "Kickline closed", it
crashed or the computer went off; the next start says so in its own file.

## The live status file

It's called `status.json` and lives in Kickline's data folder:

- **Mac:** `~/Library/Application Support/Kickline/status.json`
- **Windows:** `%APPDATA%\Kickline\status.json`
- **Linux:** `~/.local/share/kickline/status.json`

Kickline rewrites it once a second, whole, so it's never half-written. It holds:

| Field | |
|---|---|
| `tempo`, `clock`, `steady`, `clock_note` | The tempo the lights are on, where the beat comes from (AUDIO, LINK, TRACK or MANUAL), and whether it can be trusted |
| `section`, `look`, `palette` | The part of the song and what Auto is showing |
| `style` | The style of music, whether it was auto-detected, and why |
| `auto` | Auto on, Auto only or with your layers, held, energy |
| `link` | Link on, how many apps share it, and whether Kickline is following it |
| `track`, `lock` | The track rekordbox is playing, and where Kickline found you in it (`by_sound`: recognised by its sound) |
| `output` | Output on, blackout, errors in the last second, the network ports |
| `level` | How loud the music is now |
| `kickline`, `build` | The version and build running |
| `recording` | Whether a set is being recorded, and for how long |
| `alerts` | What's wrong right now (empty when all is well) |
| `control` | How to change things from outside (below) |

## Changing things from outside (OSC)

Turn on **OSC in** under Setup › Controllers and pick a port. Kickline then
answers these addresses with no other setup. The status file lists them too:

| Address | Send | Does |
|---|---|---|
| `/kickline/link` | 1 or 0 | Link on or off |
| `/kickline/hold` | anything | Hold Auto's look, or let it go |
| `/kickline/skip` | anything | Another look now |
| `/kickline/never` | anything | Never use this look again, and move on. **Undo** on the Live page brings it back |
| `/kickline/energy` | 0 to 1 | Energy |
| `/kickline/flash-safe` | anything | Flash-safe on or off |
| `/kickline/colours/next` | anything | The next colours |
| `/kickline/colours/1` … `/8` | anything | These colours |
| `/kickline/auto` | anything | Auto on or off |
| `/kickline/style/auto` | anything | Style: Auto-detect |
| `/kickline/style/hard-dance` (and `house`, `techno`, `edm`, `trance`, `drum-and-bass`, `hip-hop`) | anything | Pick that style |
| `/kickline/blackout` | anything | Blackout on or off |
| `/kickline/master` | 0 to 1 | Master level |

## Asking Claude to watch your set

If you use Claude on the same computer with access to the Kickline data
folder, you can ask something like:

> Every minute, read Kickline's status.json. Tell me if there's an alert or
> the tempo looks wrong for the track. Don't change anything without asking me.

Claude can't keep time for the lights. Kickline does that itself, many times a
second. What Claude can do is notice problems, explain them, and (if you say
yes) switch Link off, hold Auto or change the style over OSC.

## Recording a set

Click **Record** (the red dot, next to DMX) in the top bar before you play; it
turns red and counts the time. Press it again at the end. Kickline saves a file called
`kickline-set-<date>.json.gz` on your Desktop.

It holds what Kickline heard and decided, many times a second: the kicks
and levels, the tempo and beat, the song part and look it chose, where
it found you in each track, whether it was sure of that place, and the part
the track's own file gave there. It also holds the tracks rekordbox played (their
beat grids, phrases and waveforms) and a copy of your stage. It also keeps a
picture of the sound's spectrum about 22 times a second: how loud each of 64
pitch bands is, which is enough to study the music's shape and not enough to
play it back. For each track rekordbox plays, Kickline also reads the music file itself (rekordbox's
analysis says where it is; macOS may ask you to allow it the first time) and
measures it beat by beat: the kick, the bass between the kicks, the mids, the
highs and the level. A recording keeps those numbers, and not where the file is.
It also notes which track Kickline recognised by its sound and whether
rekordbox had logged it yet, so the two can be compared afterwards, and how
far reading your library had got. The sound prints themselves stay on your
computer (in Kickline's own folder, under `prints`).
Buttons you press (scenes, Hold, Skip, Auto on and off) are noted, and so is why each
look came. If the app ever freezes, that is noted with what held it up.
**The music itself is not recorded.** It takes about 12 MB an hour, and a recording stops
by itself after 4 hours. If Kickline quits or crashes, what was recorded up
to then is kept.

While it records, you can press **1** Groove, **2** Melodic, **3** Build-up,
**4** Pause or **5** Drop when the part of the song changes (**0** for
none). Those marks show what the lights *should* have done. They help, but
you don't need them.

Send the file along with a description of what looked wrong, and the set can
be replayed and the lights tuned against it, with no need to play it again.
