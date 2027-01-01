//! Who decides what shows: Auto, the DJ, or nobody, as no music plays.
//!
//! These were three switches (held, tried by hand, between tracks), turned on
//! and off in a dozen places, and each step of Auto worked out for itself what
//! two of them at once meant. It is one thing now. What changes it is here,
//! and what Auto may do in each is asked of it here.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Stand {
    /// Auto picks, and moves on by itself.
    #[default]
    Free,
    /// Something asked for by hand: it stays until Auto's next change.
    Tried,
    /// The DJ holds what shows, until he lets go. (`tried`: and had asked for it.)
    Held { tried: bool },
    /// The music has stopped: calm looks, by turns. (`held`: this one, until there is music.)
    Calm { tried: bool, held: bool },
}

/// What the music did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Music {
    GoesOn,
    Stopped,
    IsBack,
}

impl Stand {
    fn of(calm: bool, held: bool, tried: bool) -> Stand {
        match (calm, held) {
            (true, _) => Stand::Calm { tried, held },
            (false, true) => Stand::Held { tried },
            (false, false) if tried => Stand::Tried,
            (false, false) => Stand::Free,
        }
    }

    pub fn held(self) -> bool {
        matches!(self, Stand::Held { .. } | Stand::Calm { held: true, .. })
    }

    /// What shows was asked for by hand.
    pub fn tried(self) -> bool {
        matches!(self, Stand::Tried | Stand::Held { tried: true } | Stand::Calm { tried: true, .. })
    }

    pub fn calm(self) -> bool {
        matches!(self, Stand::Calm { .. })
    }

    /// What shows is Auto's own to play with before a drop: go dark for it, and climb to it.
    pub fn autos_own(self) -> bool {
        !self.held() && !self.tried()
    }

    /// Hold is pressed, or let go.
    pub fn hold(&mut self, on: bool) {
        *self = Stand::of(self.calm(), on, self.tried());
    }

    /// Something asked for by hand is on now (`true`), or something of Auto's own choice.
    pub fn shows_by_hand(&mut self, by_hand: bool) {
        *self = Stand::of(self.calm(), self.held(), by_hand);
    }

    /// The music plays, or doesn't. When it stops, and when it is back, what
    /// was held makes way, and the hold ends with it: what comes instead is
    /// Auto's own pick, and nobody asked for that to stay.
    pub fn music(&mut self, stopped: bool) -> Music {
        let music = match (self.calm(), stopped) {
            (false, true) => Music::Stopped,
            (true, false) => Music::IsBack,
            _ => return Music::GoesOn,
        };
        *self = Stand::of(stopped, false, self.tried());
        music
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Stand; 8] = [
        Stand::Free,
        Stand::Tried,
        Stand::Held { tried: false },
        Stand::Held { tried: true },
        Stand::Calm { tried: false, held: false },
        Stand::Calm { tried: true, held: false },
        Stand::Calm { tried: false, held: true },
        Stand::Calm { tried: true, held: true },
    ];

    /// One thing happens, and only what it is about changes.
    #[test]
    fn each_change_leaves_the_rest_as_it_was() {
        for s in ALL {
            for on in [false, true] {
                let mut a = s;
                a.hold(on);
                assert_eq!((a.held(), a.tried(), a.calm()), (on, s.tried(), s.calm()), "Hold {on} in {s:?}");
                let mut a = s;
                a.shows_by_hand(on);
                assert_eq!((a.held(), a.tried(), a.calm()), (s.held(), on, s.calm()), "by hand {on} in {s:?}");
                let mut a = s;
                let music = a.music(on);
                let goes_on = s.calm() == on;
                assert_eq!((a.held(), a.tried(), a.calm()), (s.held() && goes_on, s.tried(), on), "stopped {on} in {s:?}");
                assert_eq!(music, if goes_on { Music::GoesOn } else if on { Music::Stopped } else { Music::IsBack });
            }
        }
    }

    #[test]
    fn what_is_held_or_tried_is_not_autos_own() {
        assert_eq!(ALL.into_iter().filter(|s| s.autos_own()).collect::<Vec<_>>(), [Stand::Free, Stand::Calm { tried: false, held: false }]);
    }
}
