//! All clocks use the same absolute frame numbers. Round each event once,
//! never add a rounded period to the preceding event.
use std::time::Duration;

pub const RATE: u64 = 48_000;
pub const MIN: u16 = 20;
pub const MAX: u16 = 300;
pub const RATIOS: [(u8,u8); 6] = [(0,0),(2,3),(3,2),(4,3),(5,3),(5,4)];
pub const DIVISIONS: [&str;4] = ["Beat","8ths","Triplets","16ths"];

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Pattern {
    pub bpm: u16,
    pub meter: u8,
    // 0 rests, 1 regular, 2 accented.
    pub beats: [u8;8],
    pub div: u8,
    pub ratio: usize,
}

impl Default for Pattern {
    fn default() -> Self {
        Self { bpm: 120, meter: 4, beats: [2,1,1,1,1,1,1,1], div: 1, ratio: 0 }
    }
}

impl Pattern {
    pub fn valid(self) -> bool {
        (MIN..=MAX).contains(&self.bpm) && (2..=8).contains(&self.meter)
            && self.beats.iter().all(|&b| b <= 2)
            && self.beats[..self.meter as usize].iter().any(|&b| b != 0)
            && (1..=4).contains(&self.div) && self.ratio < RATIOS.len()
    }

    pub fn ratio_text(self) -> String {
        if self.ratio == 0 { return "Off".into(); }
        let (main, low) = RATIOS[self.ratio];
        format!("{main}:{low}")
    }

    pub fn summary(self) -> String {
        let mut text = if self.div == 1 { format!("{} beats per bar", self.meter) }
            else { format!("{} beats   ·   {}", self.meter, DIVISIONS[self.div as usize-1]) };
        if self.ratio != 0 { text.push_str(&format!("   ·   {}",self.ratio_text())); }
        text
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Hit { Accent, Regular, Sub, Low }

#[derive(Debug, Copy, Clone)]
pub struct Pulse {
    pub frame: u64,
    pub beat: Option<u8>,
    pub main: Option<Hit>,
    pub low: bool,
}

impl Pulse {
    pub fn vibration(self) -> Option<&'static str> {
        if self.main == Some(Hit::Accent) { Some("press") }
        else if self.low || self.main.is_some() { Some("tick") }
        else { None }
    }
}

pub fn elapsed(frame: u64) -> Duration {
    Duration::new(frame / RATE, ((frame % RATE)*1_000_000_000 / RATE) as u32)
}

pub struct Clock {
    pattern: Pattern,
    step: u64,
    counter: u64,
}

impl Clock {
    pub fn new(pattern: Pattern) -> Self { Self { pattern, step: 0, counter: 0 } }

    pub fn next(&mut self) -> Pulse {
        let p = self.pattern;
        let divisions = p.div as u64;
        let tempo = p.bpm as u64;
        let (a, b) = RATIOS[p.ratio];
        let main = nearest(self.step * 60 * RATE, tempo * divisions);
        let other = if b == 0 { u64::MAX }
            else { nearest(self.counter * 60 * RATE * a as u64, tempo * b as u64) };
        let mut pulse = Pulse { frame: main.min(other), beat: None, main: None, low: other <= main };
        if other <= main { self.counter += 1; }
        if main <= other {
            let index = (self.step / divisions % p.meter as u64) as usize;
            let down = self.step % divisions == 0;
            if down { pulse.beat = Some(index as u8); }
            pulse.main = match (p.beats[index], down) {
                (0, _) => None, (_, false) => Some(Hit::Sub),
                (2, true) => Some(Hit::Accent), _ => Some(Hit::Regular),
            };
            self.step += 1;
        }
        pulse
    }
}

fn nearest(n: u64, d: u64) -> u64 { (n + d/2)/d }

pub const TAP_GAP: Duration = Duration::from_millis(3200);

#[derive(Default)]
pub struct Taps {
    last: Option<u64>,
    gaps: std::collections::VecDeque<u64>,
}

impl Taps {
    // Use raw touch timestamps in microseconds. Ignore bounces without
    // moving the anchor and trim missed/extra taps around the rolling median.
    pub fn tap(&mut self, now: u64) -> Option<u16> {
        let Some(last) = self.last else { self.last = Some(now); return None };
        let gap = now.saturating_sub(last);
        if gap < 170_000 { return None; }
        self.last = Some(now);
        if gap > TAP_GAP.as_micros() as u64 {
            self.gaps.clear();
            return None;
        }
        if self.gaps.len() == 8 { self.gaps.pop_front(); }
        self.gaps.push_back(gap);
        let mut sorted = self.gaps.clone().into_iter().collect::<Vec<_>>();
        sorted.sort_unstable();
        let center = sorted[(sorted.len()-1)/2];
        let mut n = 0;
        let mut sum = 0;
        for g in sorted {
            if g.abs_diff(center)*4 <= center { n += 1; sum += g; }
        }
        let value = nearest(60_000_000 * n, sum);
        Some((value as u16).clamp(MIN, MAX))
    }
}
