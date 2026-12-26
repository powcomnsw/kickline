//! What the top bar has room for. Its pages and the three buttons (DMX, Record
//! and Blackout) always have their places: with DMX on, a badge once pushed the
//! show's name over the Setup button.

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
    /// The show's name, cut to each of `SHOW_LETTERS`.
    pub show: [f32; 3],
}

impl Widths {
    /// How wide the bar is with this much on it.
    fn with(&self, f: &Fit) -> f32 {
        let on = |yes: bool, wide: f32| if yes { wide } else { 0.0 };
        let show = SHOW_LETTERS.iter().position(|n| *n == f.show).map_or(0.0, |i| self.show[i]);
        self.needed + on(f.name, self.name) + on(f.master, self.master) + on(f.slider, self.slider) + show
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub name: bool,
    pub master: bool,
    pub slider: bool,
    /// Letters of the show's name.
    pub show: usize,
}

/// What fits in `room`: the words that say least go first.
pub fn fit(room: f32, w: &Widths) -> Fit {
    let mut f = Fit { name: true, master: true, slider: true, show: SHOW_LETTERS[0] };
    let steps: [fn(&mut Fit); 5] = [|f| f.master = false, |f| f.name = false, |f| f.slider = false, |f| f.show = SHOW_LETTERS[1], |f| f.show = SHOW_LETTERS[2]];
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

    /// The bar as measured on 27 December 2026 with 15.5-point text, near enough:
    /// `more` is what recording, a blackout or a longer word on the DMX button adds.
    fn bar(more: f32) -> Widths {
        Widths { needed: 690.0 + more, name: 77.0, master: 55.0, slider: 50.0, show: [161.0, 156.0, 130.0] }
    }

    /// With DMX on, at the size Kickline opens at, the show's name lay over
    /// "Setup". Nothing may be wider than its room, whatever is going on.
    #[test]
    fn nothing_on_the_top_bar_covers_anything_else() {
        for more in [0.0, 50.0, 80.0, 125.0] {
            let w = bar(more);
            // (980: the least the window can be on Windows, with its own buttons on the bar.)
            for room in [980.0, 1020.0, 1076.0, 1240.0, 1500.0, 2500.0] {
                let f = fit(room, &w);
                assert!(w.with(&f) <= room, "{more} in {room}: {f:?} is {}", w.with(&f));
            }
        }
    }

    #[test]
    fn with_room_for_everything_everything_is_there() {
        assert_eq!(fit(1500.0, &bar(125.0)), Fit { name: true, master: true, slider: true, show: 16 });
    }

    /// At the size Kickline opens at on Windows, with the lights on and a set
    /// being recorded: "the top bar is getting pretty full".
    #[test]
    fn the_name_and_the_long_slider_stay_while_a_set_is_recorded() {
        let f = fit(1076.0, &bar(50.0));
        assert!(f.name && f.slider && f.show == 16, "{f:?}");
    }
}
