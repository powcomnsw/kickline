[← Groups and song sections](10-Groups-and-sections.md) · **11. Saving, backups and undo** · [Next: Troubleshooting →](12-Troubleshooting.md)

# 11. Saving, backups and undo

**You never need to press save.** Kickline saves your show two seconds after any
change, and again when you quit.

## Is it saved?

Look at the show name in the top bar:

| You see | Meaning |
|---|---|
| A **tick** | Everything is saved |
| A **dot** | Saving now |
| **not saved**, in red | Saving failed. Click it to see why |

## The show menu

Click the **show name** in the top bar:

![The show menu](images/show-menu.png)

| Option | What it does |
|---|---|
| **Undo / Redo** | Take back the last change, or put it back |
| **New show** | A fresh show with the demo clips and no lights, then the setup guide |
| **Open…** | Open another show file |
| **Open recent** | Shows you've had open lately |
| **Save as…** | Save a copy under a new name (one per venue, say) and keep working in the copy |
| **Save now** | Save straight away (**⌘S**, or Ctrl+S on Windows) |
| **Setup guide…** | Run the setup guide again |
| **Show backups** | Open the backups folder |

The line at the bottom shows where the show file is.

## Next week

Just open Kickline. It reopens the show you had last, and shows your **recent
shows** for a few seconds so you can switch with one click.

## Undo and redo

- **Undo:** **⌘Z** (Ctrl+Z on Windows), or **Undo** in the show menu
- **Redo:** **⌘⇧Z** (Ctrl+Shift+Z), or **Redo** in the show menu

Moving a fixture or deleting a clip can be undone. Launching clips during a set
never fills the undo list.

## Backups

Every few minutes Kickline keeps a copy of the previous version: **the last 10
per show**, in `Documents/Kickline/Backups`. Click **Show backups** in the show
menu to open the folder, then open a backup with **Open…**.

A show that can't be read is never overwritten. It's renamed
*"… (couldn't open).json"* and kept.

## A show from a newer Kickline

From 0.15.7 each show says which Kickline saved it. If a newer one did, on your other
computer say, and there are settings in it that this one doesn't know, it opens
**a copy** ("Club night (copy)") and says so. The show itself stays as it was.
If it can't be read at all it stays where it is too: update this Kickline to open it.

(0.15.6 and older don't look for this yet. Update both computers before you take a show across.)

## Where shows live

Your shows are `.json` files in **Documents › Kickline**. Easy to back up, copy to
another computer, or send with a problem report. A show saved by an older version
opens in a newer one.

**What's in a show file:** every layer and clip, palettes, controllers, every
light and where it sits, fixture types, groups, looks, audio routing and
controller (MIDI/OSC) settings.

---
[← Groups and song sections](10-Groups-and-sections.md) · [Next: Troubleshooting →](12-Troubleshooting.md)
