//! Why Auto changes what it shows. It decides by these, and the set history,
//! the log and recordings say them.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Why {
    /// It plays again after a while of nothing.
    MusicIsBack,
    FirstLook,
    NextTrack,
    /// The part changed while the look was held.
    HoldReleased,
    /// Away from a part for a moment only.
    BackToThePartBefore,
    PartChange,
    Skip,
    /// The look needs a beat, and that can't be trusted just now.
    BeatUnsure,
    SwitchedOff,
    ItsBarsWereUp,
    BetweenTracks,
    ByHand,
    /// The look stays, and is turned round, or in other colours.
    OtherWayRound,
    OtherColours,
}

impl Why {
    pub fn words(self) -> &'static str {
        match self {
            Why::MusicIsBack => "the music is back",
            Why::FirstLook => "first look",
            Why::NextTrack => "the next track",
            Why::HoldReleased => "hold released",
            Why::BackToThePartBefore => "back to the part before",
            Why::PartChange => "part change",
            Why::Skip => "skip",
            Why::BeatUnsure => "the beat is unsure",
            Why::SwitchedOff => "switched off",
            Why::ItsBarsWereUp => "its bars were up",
            Why::BetweenTracks => "between tracks",
            Why::ByHand => "asked for by hand",
            Why::OtherWayRound => "the other way round",
            Why::OtherColours => "other colours",
        }
    }
}
