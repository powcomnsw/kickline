//! Where in Kickline one can be, and what those places are called.

/// The empty edge round the Live page, and at the ends of the top bar.
pub const PAGE_MARGIN: i8 = 16;

/// Play: performing. Set up: outputs, fixtures, groups, music, diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    /// Just the lights, full size.
    Watch,
    /// The show read from two metres: the part, the look, three big buttons.
    Perform,
    Play,
    Setup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Page {
    Output,
    Stage,
    Library,
    Heads,
    Effects,
    Auto,
    Looks,
    Music,
    Dmx,
    Controllers,
    Diagnostics,
    Updates,
}

impl Page {
    /// What Setup lists, by what it is about. The pages with a button of their
    /// own in the top bar (Design, Looks and Effects) aren't in it: they have the whole window.
    pub const LISTED: [(&'static str, &'static [Page]); 3] = [
        ("Your lights", &[Page::Output, Page::Library, Page::Heads, Page::Dmx]),
        ("The music", &[Page::Music, Page::Auto]),
        ("Controls and help", &[Page::Controllers, Page::Diagnostics, Page::Updates]),
    ];

    pub fn listed(self) -> bool {
        Page::LISTED.iter().any(|(_, pages)| pages.contains(&self))
    }

    pub fn name(self) -> &'static str {
        match self {
            Page::Output => "Output",
            Page::Stage => "Stage",
            Page::Library => "Fixture library",
            Page::Heads => "Moving heads",
            Page::Effects => "Effects library",
            Page::Auto => "Auto mode",
            Page::Looks => "Looks",
            Page::Music => "Music",
            Page::Dmx => "DMX values",
            Page::Controllers => "Controllers",
            Page::Diagnostics => "Diagnostics",
            Page::Updates => "Updates",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Page::Output => "Controllers, universes and where each fixture sits",
            Page::Stage => "Groups, looks for each part of a song, stage profiles",
            Page::Library => "Fixture types: search thousands, or make your own",
            Page::Heads => "Where they point, their limits, and which way they hang",
            Page::Effects => "New effects: get them, no app update needed",
            Page::Looks => "Everything Auto may play, each with its picture",
            Page::Auto => "Style of music, mood, groups and colours for Auto",
            Page::Music => "Where the music comes from, your tracks and the beat",
            Page::Dmx => "Every channel being sent, live",
            Page::Controllers => "MIDI controllers and OSC: faders, pads, learn",
            Page::Diagnostics => "Network checks, log and reports",
            Page::Updates => "New versions of Kickline, and what each one brought",
        }
    }
}
