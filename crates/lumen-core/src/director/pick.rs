//! Which of Kickline's looks comes next: from a shuffled bag for each part,
//! so that all have been on before one comes again.

use super::DirectorSettings;
use crate::choreography::Theme;
use crate::playbook::{self, Bag, Look};
use crate::sections::Section;

/// Chance that can be started from a known place: the same again for the same music.
#[derive(Clone, Debug)]
pub(super) struct Dice(u64);

impl Default for Dice {
    fn default() -> Self {
        Dice(0x9E37_79B9_7F4A_7C15)
    }
}

impl Dice {
    pub fn from(seed: u64) -> Dice {
        Dice(seed | 1)
    }

    /// From 0 to just under 1.
    pub fn throw(&mut self) -> f32 {
        // xorshift64*
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        ((x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32) / (1u64 << 24) as f32
    }

    /// One of these, the likelier the more it weighs. None when nothing weighs anything.
    pub fn weighted(&mut self, weights: &[f32]) -> Option<usize> {
        let total: f32 = weights.iter().sum();
        if total <= 0.0 {
            return None;
        }
        let mut r = self.throw() * total;
        for (i, w) in weights.iter().enumerate() {
            if r < *w {
                return Some(i);
            }
            r -= w;
        }
        weights.iter().rposition(|w| *w > 0.0)
    }
}

/// May Auto play this look at all? `steady`: the beat can be trusted, for those that need one.
pub(super) fn may(s: &DirectorSettings, l: &Look, steady: bool) -> bool {
    !s.off_looks.iter().any(|o| o == l.id) && !(l.strobe() && s.flash_safe) && !(l.needs_beat() && !steady) && !l.moves().any(|m| s.off_effects.iter().any(|o| o == m.effect))
}

/// What a look is wanted for.
pub(super) struct Wanted {
    pub part: Section,
    /// The beat can be trusted.
    pub steady: bool,
    /// How big the drop is, where that is known: each look has the drops it
    /// is for (`DirectorSettings::drops`).
    pub drop: Option<f32>,
    /// It opens the part, and is the track's theme then, where there is one.
    pub opens: bool,
    pub theme: Option<Theme>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Picks {
    bags: [Bag; 5],
    /// The strongest drop looks, kept for a track's biggest drop.
    big: Bag,
    /// The looks that last opened each part.
    opened: [Option<&'static str>; 5],
}

impl Picks {
    /// The next look from the part's bag.
    pub fn look(&mut self, s: &DirectorSettings, w: &Wanted, dice: &mut Dice) -> Option<&'static Look> {
        let part = w.part;
        // Kickline's own picks give way when they leave a drop with one look, over
        // and over; the DJ's hold. With nothing at all for it, it has all that is on.
        let drop = w.drop.filter(|_| part == Section::Drop);
        let chosen = |l: &Look| s.drop_looks.contains_key(l.id);
        let suits = |l: &Look| s.drops(l).suit(drop);
        let on: Vec<&Look> = playbook::looks_for(part).filter(|l| may(s, l, w.steady)).collect();
        let picks = on.iter().filter(|l| suits(l)).count() >= 2 || on.iter().any(|l| chosen(l) && suits(l));
        let hold = on.iter().any(|l| suits(l) || !chosen(l));
        let biggest = picks && drop.is_some_and(|d| d >= 1.0);
        let ok = |l: &Look| may(s, l, w.steady) && (drop.is_none() || suits(l) || !hold || !picks && !chosen(l));
        let often = |l: &Look| s.often(l.id);
        let bag = if biggest { &mut self.big } else { &mut self.bags[part.index()] };
        let opened = &mut self.opened[part.index()];
        // A part opens with the track's theme, where a look of it may play: not the one that opened the part last time.
        let theme = w.theme.filter(|_| w.opens && part != Section::Pause);
        let look = theme
            .and_then(|t| bag.next_within(part, ok, |l| t.has(l), often, *opened, || dice.throw()))
            .or_else(|| bag.next_by(part, ok, often, || dice.throw()))
            // Never go dark for want of a beat-free look: play a beat look instead.
            .or_else(|| if w.steady { None } else { bag.next_by(part, |l| may(s, l, true), often, || dice.throw()) });
        if w.opens {
            *opened = look.map(|l| l.id);
        }
        look
    }
}
