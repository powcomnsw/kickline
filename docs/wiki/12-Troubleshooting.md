[← Saving](11-Saving.md) · **12. Troubleshooting** · [Keyboard shortcuts →](Keyboard-shortcuts.md)

# 12. Troubleshooting

**First, read the state line** at the top right of the Play screen. It says in
plain words what's wrong. Then open **Set up › Diagnostics**: it checks
everything Kickline depends on and explains each problem.

![Set up › Diagnostics](images/setup-diagnostics.png)

---

## The lights don't come on

Work down this list:

1. **Is DMX on?** The top bar should say **DMX ON** and **OUTPUT LIVE** (green). Click **DMX OFF** to switch it on.
2. **Is Master up and Blackout off?** Slide **Master** right. If **Blackout** is lit, press **B**.
3. **Can the Mac see the controller?** Go to **Set up › Output** and click **Find nodes**. If nothing appears, see *"My controller isn't found"* below.
4. **Is the address right?** Select the lumiverse and check **Target IP** and **Universe** match the controller.
5. **Is the wiring right?** Click **Sweep universes** and watch which lights come on. See [universe sweep](09-Setting-up-your-lights.md#check-your-wiring-with-a-universe-sweep).
6. **Is anything being sent?** **Set up › DMX values** shows every channel going out, live.

![Set up › DMX values](images/setup-dmx.png)

## My controller isn't found

- The Mac and controller must be on the **same network**. Many controllers use
  addresses starting `2.`: set your Mac's Ethernet to **Manually**, IP
  **`2.0.0.100`**, subnet mask **`255.0.0.0`** (System Settings › Network ›
  your adapter › Details › TCP/IP).
- Check **System Settings › Privacy & Security › Local Network** has Kickline switched on.
- Some controllers don't answer the search, but still work. Enter the IP by hand.

## The colours are wrong

Red shows as green (or similar)? The **colour order** is wrong. Select the light
in Set up › Output, click **Test this light**, and change the colour order (RGB,
GRB…) with **Edit type** until the test colours match.

## Effects run the wrong way along a strip

Turn on **Reverse** for that fixture (Set up › Output › select it › *Wiring &
colour*). For panels wired back and forth, tick **Snake**.

## The lights light up one universe late

Your controller counts universes from 1. Set the lumiverse's **Universe** one lower.

## No music / the lights don't react

1. Go to **Set up › Music**. Is a **Source** picked? With rekordbox on macOS 14.2+, click **Use rekordbox (direct)**.
2. Do the **Frequency bands** move? If not, check rekordbox is playing, then click **Refresh**.
3. Bars too small? Raise **Input gain**.
4. Drums missed? Move that drum's **sensitivity** slider right.
5. Check **System Settings › Privacy & Security › Screen & System Audio Recording** has Kickline switched on.

## The flashes land late

Open **Set up › Music › Timing & sync** and raise **fire early** (start around
20 ms). Using Ableton Link helps a lot: see [Connect your music](03-Connect-music.md#lock-to-rekordboxs-beat-ableton-link).

## Pixel strips flicker or glitch

Some pixel controllers glitch when fed too fast. Select the lumiverse in
Set up › Output and set **Refresh** to a cap. 30 Hz is a safe start.

## Link says "waiting for rekordbox"

rekordbox must be in **Performance** mode with **LINK** on in the global section
and on the decks, on the same Wi-Fi or network as the Mac.

## A clip says "File missing"

The show uses an effect from the Effects library that isn't on this Mac.
Right-click the clip and press **Get**. The clip's settings are kept. With no
internet, copy the `.kickfx` file into `Documents/Kickline/Effects`.

## A clip says "Too slow: off"

The effect took too long to draw, so Kickline switched it off to keep the rest
of the show on time. Right-click the clip and press **Try again**, or pick
another effect.

## "Can't reach the library"

Everything you've got still works. Check the internet connection (a venue's
Wi-Fi often wants you to log in first), then press **Try again**.

## My show won't open

Kickline never overwrites a show it can't read. It renames it *"… (couldn't
open).json"* and keeps it. Open a backup instead: show menu › **Show backups**.
See [Saving](11-Saving.md#backups).

---

## Send a problem report

1. Open **Set up › Diagnostics**.
2. Type what went wrong in **What happened?**
3. Leave **Include project** ticked if you're happy to share your show (it contains IP addresses and device names).
4. Click **Export report**.
5. A file called `kickline-report-….json` appears on your **Desktop**. Attach it to a
   [new issue on GitHub](https://github.com/powcomnsw/kickline/issues/new).

Nothing is uploaded by Kickline itself.

**Hard-to-catch problem?** Under **Record a session**, click **Start recording**
and play a few minutes of music. While it plays, press **1** Groove, **2**
Melodic, **3** Build-up, **4** Pause, **5** Drop whenever the part changes
(**0** for none). Then export the report.

---
[← Saving](11-Saving.md) · [Keyboard shortcuts →](Keyboard-shortcuts.md)
