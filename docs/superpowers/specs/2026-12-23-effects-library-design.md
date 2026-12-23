# Kickline effects library: design

23 Dec 2026. Approved by Phil: effect files (option 2), for every Kickline user, library layout A. Nothing is built yet.
Items marked **(my call)** were filled in by Claude and can be changed.

## Why

Phil wants to add lighting effects without updating the whole program. Today every effect, and Auto's list of effects, is compiled into the app, so a new effect means a new Mac build that every user must install.

## Goals

- After one more Kickline update, a new effect reaches every user as a small file.
- New effects can be genuinely new (fire, ripples, tunnel, strip runs), not only new settings.
- Auto can use them, once the user says so.
- About ten effects in the first pack.

## Not included

Shaders, video, images, sound, selling effects, user accounts, users publishing to the library, an effect editor inside Kickline, and new Auto *looks* (whole combinations of effects) from the library.

## What would make it a failure

- An effect file that can read files, reach the internet, crash the show or make the lights late.
- Anything downloading or changing by itself during a set.
- Shows that won't open because an effect is missing.
- Auto behaving differently for someone who has ticked nothing.

## Approaches

| | Trade-off | |
|---|---|---|
| Presets only | Quick and safe, but nothing truly new | no |
| **Effect files with formulas** | New effects, drawing only; needs a small formula reader in Kickline | **picked** |
| Graphics-card shaders | Fanciest; may lag the kick, awkward along strips | no |

Formula reader: Kickline's own, no added package **(my call)**. A general scripting language does far more than draw, which is what we don't want.

**Speed, measured** (throwaway test, cloud workspace, not a Mac). Kickline's standard picture is 64 × 36:

| Effect | 64 × 36 | 128 × 72 |
|---|---|---|
| Typical, 63 steps | 0.13 ms | 0.51 ms |
| At the size limit, about 256 steps | 0.48 ms | 1.93 ms |

The whole engine tick must stay under 5 ms.

## How it behaves

**Getting effects**
- The effect browser gets an "Effects library" button. It lists approved effects with a moving preview, a description, the parts each suits and a strobe mark. The user presses **Get**, **Update** or **Remove**.
- A file dropped on the window, or put in `Documents/Kickline/Effects`, works too. It shows as "Yours".
- By itself, Kickline fetches only the short list, at launch; there is a switch to turn that off **(my call)**. Opening the library also fetches the previews (about 1 KB each). An effect is added or changed only when the user presses a button.
- In Show mode nothing is fetched at all: the library shows what you have, with Get greyed out **(my call)**.
- Offline, everything already got still works.

**Playing**
- A library effect behaves like any other: layers, blend, opacity, groups, colour, its own settings, saved in the show.
- Missing file: the clip stays dark and says "Missing effect: Fire. Get it from the library." The show opens and keeps the clip's settings.
- Broken file: refused, with the reason.
- Too slow: switched off until you press "Try again" or restart Kickline, with a message. The show carries on.

**Auto**
- New effects start unticked in "Effects Auto may use".
- Ticked effects take turns standing in for an effect of the same role: one change in three **(my call)**. They must suit the part, the group's shape and the flash-safe setting.
- With nothing ticked, Auto behaves exactly as now.

**Trust**
- An effect file holds numbers and formulas only. There is no way for it to open a file or a connection.
- The library lives in its own public repo, `powcomnsw/kickline-effects`. Only what Phil merges is listed.
- An automatic check runs first: the file loads, draws something, moves, is fast enough, and is marked as a strobe if it flashes more than 3 times a second at 180 BPM.
- Each download is compared with the fingerprint in the list and refused if it differs.

## Limits to know about

- A show using a library effect **won't open in v0.14.0 or older**. Other shows still will.
- An update to an effect changes how it looks in shows that use it, once the user presses Update. Big changes go out as a new effect **(my call)**.
- An effect works from the beat and the sound right now. It has no memory of the last picture, so long trails and bouncing particles have to be faked or stay built in.

## Mockups

https://claude.ai/artifact/W7ZZcV668BFKDxHb1g2Lgz. Phil picked A on 23 Dec 2026: the library is its own page under Set up. The effect browser's "Effects library" button opens it.

## Cost

No new running costs while both repos are public: GitHub hosts the files and runs the checks and Mac builds at no charge.

## Left to the builder

Exact formulas of the ten effects, wording of small messages, and layout details inside the chosen mockup.
