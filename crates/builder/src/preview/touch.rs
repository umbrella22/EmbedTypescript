//! ABI 4 cumulative contact counters; a short contact survives between polls.
#[derive(Default)]
pub struct Contact {
    pub words: [u32; 8],
    start: [u32; 2],
    last: [u32; 2],
}
impl Contact {
    pub fn update(&mut self, [ms, x, y, down]: [u32; 4]) {
        if self.words[2] != down {
            self.words[7] = ms;
            if down == 1 {
                self.words[0] = self.words[0].wrapping_add(1);
                self.start = [x, y];
            } else {
                self.words[1] = self.words[1].wrapping_add(1);
                self.words[3..5].copy_from_slice(&self.start);
                self.words[5..7].copy_from_slice(&self.last);
            }
            self.words[2] = down;
        }
        if down == 1 {
            self.last = [x, y];
        }
    }
}
