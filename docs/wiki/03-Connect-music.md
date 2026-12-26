[← The setup guide](02-Setup-guide.md) · **3. Connect your music** · [Next: Find your way around →](04-Find-your-way-around.md)

# 3. Connect your music

Kickline needs to hear the music to react to it. Everything here is in
**Setup › Music**.

![Setup › Music](images/setup-music.png)

## On macOS 14.2 or newer (easiest)

1. Start **rekordbox** and play a track.
2. In Kickline, click **Setup** in the top bar, then **Music** on the left.
3. Click **Use rekordbox (direct)**. For **Mixxx** or any other app, pick it under **Source**.
4. The first time, macOS asks about audio recording. Say **Allow**.

You keep hearing everything through your DJ controller as normal. Nothing else
to install.

> **"rekordbox not found"?** Start rekordbox, play a track, then click **Refresh**.

## On Windows

1. Start **rekordbox** or **Mixxx** and play a track.
2. In Kickline, go to **Setup › Music**.
3. Under **Source**, pick the device it plays through, marked **(loopback)**.

Kickline hears whatever that device plays, so close other apps that make sound.

## No music handy?

Choose **Demo beat (built-in)** under **Source**. It plays a short track with a
groove, a build-up and a drop, so you can see everything working.

## Other ways in

| Situation | What to do |
|---|---|
| **Older macOS** | Install [BlackHole 2ch](https://existential.audio/blackhole/) (free). In **Audio MIDI Setup**, click **+ › Create Multi-Output Device** and tick your speakers/controller **and** BlackHole. Set rekordbox's output to that device. In Kickline pick **BlackHole 2ch** as the source |
| **Any computer** | Run a cable from your DJ controller's booth or master out into an audio interface, and pick that interface |

## Is it working?

Under **What Kickline hears** the bars move with the track, and **Kick**,
**Snare** and **Hi-hat** count up. The waveform at the top of the Live page
fills in too.

## Your tracks

**Recognise tracks from my rekordbox and Mixxx libraries** (on to begin with)
lets Kickline read every music file in them once, in the background, so it knows
a track by its sound about 7 seconds in, and can pick up the next one while the
old one is still playing. It never changes either library. The line under it says
how many tracks are ready. More in [Auto mode](07-Auto-mode.md).

- **The track has to be analysed** in rekordbox or in Mixxx, for its beat grid.
- **In both?** rekordbox's is used.
- **From Mixxx**, Kickline works out the bars and the song parts itself. That takes a few seconds a track, once.
- **Mixxx on a Mac:** macOS may ask whether Kickline can access data from other apps. Say **Allow**.

### The add-on for Mixxx

Mixxx can tell Kickline which track each deck plays, where it is in it, and where
the faders are. The next track is then known as soon as it's loaded, and in a mix
the two tracks' looks blend with the crossfader. It only sends: nothing in Mixxx
is changed. Without it, Kickline listens, as it always has.

1. Click **Put the add-on in Mixxx** under **Mixxx add-on**.
2. Follow the steps that show there. It needs a virtual MIDI port: **loopMIDI** on Windows, the **IAC Driver** on a Mac.
3. When it works, the box says **Connected**.

## If it hears the drums wrong

Open **Advanced** at the bottom of the page.

- **Bars barely move?** Raise **Input gain**.
- **Drum hits missed or firing on the wrong things?** Move that drum's **sensitivity** right if hits are missed, left if it fires on the wrong things. Crossing the line on the live bar is a hit.
- **Back to normal** puts everything in Advanced back as it came.

Everything on this page is kept for next time.

## Lock to rekordbox's beat (Ableton Link)

Link keeps Kickline on rekordbox's exact tempo and beat, so flashes land on the beat.

1. rekordbox must be in **Performance** mode. Click **LINK** in the global section, and **LINK** on the decks you play.
2. On the Live page, click **Link**. The **Music ›** menu beside it says how many peers it found and the BPM.

**Lights land a little late?** Go to **Beat and timing** on the Music page and
raise **Fire early**. Start around 20 ms. This cancels the delay of your
controller and LEDs.

**Not using Link?** Kickline finds the tempo from the kick drum by itself. You
can also click **Tap** on the Live page, on the beat, while nothing else sets the tempo.

---
[← The setup guide](02-Setup-guide.md) · [Next: Find your way around →](04-Find-your-way-around.md)
