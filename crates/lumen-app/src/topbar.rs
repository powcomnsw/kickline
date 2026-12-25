//! What the top bar has room for. Its pages, the three buttons and the badge
//! that says whether the lights are being sent to always have their places:
//! with DMX on, the badge pushed the show's name over the Setup button.

/// Letters of the show's name kept, with room, with less and with least.
pub const SHOW_LETTERS: [usize; 3] = [16, 11, 7];

/// How wide things are, in points, each with the gap beside it.
pub struct Widths {
    /// What is always there.
    pub needed: f32,
    /// "Kickline", "Master", and what a longer Master slider adds.
    pub name: f32,
    pub master: f32,
    pub slider: f32,
    /// The output's badge, in full and in a word (nothing with DMX off).
    pub badge: (f32, f32),
    /// The show's name, cut to each of `SHOW_LETTERS`.
    pub show: [f32; 3],
}

impl Widths {
    /// How wide the bar is with this much on it.
    fn with(&self, f: &Fit) -> f32 {
        let on = |yes: bool, wide: f32| if yes { wide } else { 0.0 };
        let show = SHOW_LETTERS.iter().position(|n| *n == f.show).map_or(0.0, |i| self.show[i]);
        self.needed + on(f.name, self.name) + on(f.master, self.master) + on(f.slider, self.slider) + show + if f.badge == Badge::Full { self.badge.0 } else { self.badge.1 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Badge {
    Full,
    Short,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub name: bool,
    pub master: bool,
    pub slider: bool,
    pub badge: Badge,
    /// Letters of the show's name.
    pub show: usize,
}

/// What fits in `room`: the words that say least go first.
pub fn fit(room: f32, w: &Widths) -> Fit {
    let mut f = Fit { name: true, master: true, slider: true, badge: Badge::Full, show: SHOW_LETTERS[0] };
    let steps: [fn(&mut Fit); 6] = [|f| f.master = false, |f| f.name = false, |f| f.slider = false, |f| f.show = SHOW_LETTERS[1], |f| f.badge = Badge::Short, |f| f.show = SHOW_LETTERS[2]];
    for cut in steps {
        if w.with(&f) <= room {
            break;
        }
        cut(&mut f);
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bar as measured on 25 December 2026 with 14-point text, near enough.
    fn bar(badge: (f32, f32)) -> Widths {
        Widths { needed: 860.0, name: 80.0, master: 55.0, slider: 50.0, badge, show: [150.0, 115.0, 90.0] }
    }

    /// With DMX on, at the size Kickline opens at, the show's name lay over
    /// "Setup". Nothing may be wider than its room, whatever the badge says.
    #[test]
    fn nothing_on_the_top_bar_covers_anything_else() {
        for badge in [(0.0, 0.0), (112.0, 60.0), (150.0, 95.0), (195.0, 80.0)] {
            let w = bar(badge);
            for room in [1020.0, 1060.0, 1120.0, 1180.0, 1240.0, 1500.0, 2500.0] {
                let f = fit(room, &w);
                assert!(w.with(&f) <= room || f == Fit { name: false, master: false, slider: false, badge: Badge::Short, show: 7 }, "{badge:?} in {room}: {f:?} is {}", w.with(&f));
            }
        }
    }

    #[test]
    fn with_room_for_everything_everything_is_there() {
        assert_eq!(fit(1500.0, &bar((112.0, 60.0))), Fit { name: true, master: true, slider: true, badge: Badge::Full, show: 16 });
    }

    /// What says whether the lights are being sent to is the last to be cut.
    #[test]
    fn the_badge_keeps_its_words_longer_than_the_rest() {
        let f = fit(1150.0, &bar((112.0, 60.0)));
        assert_eq!((f.badge, f.master, f.name), (Badge::Full, false, false));
    }
}
