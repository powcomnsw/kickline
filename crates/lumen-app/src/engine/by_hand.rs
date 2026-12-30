//! What is done with all the lights by hand: Blackout, sending on and off, a
//! light being tested, a sweep. The pages press these; what comes of them
//! beside each other is settled here and in `lights`, and nowhere else.

use super::{FixtureTest, Sweep};

#[derive(Default)]
pub struct ByHand {
    /// Every light dark.
    dark: bool,
    /// What is made is sent out.
    sending: bool,
    /// Everything else dark, this light cycles red, green, blue, white, then
    /// a dot running from its first pixel.
    test: Option<FixtureTest>,
    /// One universe after another (no lights in the show needed).
    sweep: Option<Sweep>,
}

impl ByHand {
    pub fn blackout(&self) -> bool {
        self.dark
    }

    pub fn set_blackout(&mut self, on: bool) {
        self.dark = on;
    }

    pub fn sending(&self) -> bool {
        self.sending
    }

    pub fn send(&mut self, on: bool) {
        self.sending = on;
    }

    pub fn test(&self) -> Option<FixtureTest> {
        self.test
    }

    /// Test this light: whoever asks for it wants to see it, so sending is on.
    pub fn test_light(&mut self, fixture: usize) {
        self.go_on_to(Some(fixture));
        self.sending = true;
    }

    /// The next light to test, or none any more. (Sending stays as it is.)
    pub fn go_on_to(&mut self, fixture: Option<usize>) {
        self.test = fixture.map(FixtureTest::new);
    }

    pub fn stop_test(&mut self) {
        self.test = None;
    }

    pub fn sweep(&self) -> Option<Sweep> {
        self.sweep
    }

    /// The one that runs, to hold it or move it on.
    pub fn sweep_mut(&mut self) -> Option<&mut Sweep> {
        self.sweep.as_mut()
    }

    pub fn start_sweep(&mut self, sweep: Sweep) {
        self.sweep = Some(sweep);
        self.sending = true;
    }

    pub fn stop_sweep(&mut self) {
        self.sweep = None;
    }

    /// What can't go on beside the rest ends, and doesn't come back by itself
    /// afterwards. The show has so many lights and outputs.
    pub(super) fn settle(&mut self, lights: usize, outputs: usize) {
        self.test = self.test.filter(|t| t.fixture < lights);
        self.sweep = self.sweep.filter(|s| s.lumiverse < outputs);
        // Of a test and a sweep the one started last goes on.
        if let (Some(t), Some(s)) = (self.test, self.sweep) {
            if t.started >= s.started { self.sweep = None } else { self.test = None }
        }
        // Blackout ends them both.
        if self.dark {
            (self.test, self.sweep) = (None, None);
        }
    }

    /// Tests: as they are, whatever that does to the rest.
    #[cfg(test)]
    pub(crate) fn put(&mut self, test: Option<FixtureTest>, sweep: Option<Sweep>) {
        (self.test, self.sweep) = (test, sweep);
    }

    #[cfg(test)]
    pub(crate) fn put_test(&mut self, test: Option<FixtureTest>) {
        self.test = test;
    }

    #[cfg(test)]
    pub(crate) fn put_sweep(&mut self, sweep: Option<Sweep>) {
        self.sweep = sweep;
    }
}
