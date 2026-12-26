//! A one-tap metronome for Violet. All touch timing, storage and painting
//! stay off the PCM worker.
mod clock;
mod book;
mod player;
mod view;
mod help;

pub const SUBTITLE: &str = "Practice timing and layered rhythms";
pub const GUIDE: &[(&str, &str)] = &[
    ("Find the beat", "Tap the large number in time with a song. Keep tapping to refine the tempo. At 60 beats per minute (BPM), each beat lasts one second."),
    ("Play along", "Press Start and follow the numbered beats. Drag the slider to change speed. For silent practice, try Haptics only with touch signals enabled."),
    ("Shape a bar", "Open Rhythm to set how many beats repeat. Tap a beat number to cycle through accent, rest and regular."),
    ("Subdivide each beat", "Try Triplets. Count three evenly spaced clicks per beat while keeping the same tempo."),
    ("Try two rhythms", "Select 3:2. Three high beats and two low clicks fill the same span. Listen for the moment they meet again."),
    ("Save a pattern", "Open Setlists, pick a list and tap Save current tempo. Tap the entry later to recall its rhythm."),
];

use std::{io, path::Path, sync::mpsc::RecvTimeoutError, time::{Duration,Instant}};
use violet::{device, faceplate::Typography, Screen};
use book::{Book,Storage,LIMIT};
use clock::{MAX,MIN,Pattern,Pulse,Taps,TAP_GAP};
use player::Transport;

#[derive(Copy,Clone,Debug,PartialEq,Eq)]
enum Page { Tempo, Rhythm, Lists }

#[derive(Copy,Clone,Debug,PartialEq,Eq)]
enum Action {
    Open(Page), Play, Tap, Slide, Change(i16), Silent(bool),
    Meter(i8), Level(usize), Divide(u8), Ratio(usize),
    List(usize), Add, Load(usize), Remove(usize),
}

struct App {
    guide: help::Guide,
    book: Book,
    storage: Storage,
    page: Page,
    playing: bool,
    pressed: Option<Action>,
    preview: Option<u16>,
    taps: Taps,
    start: Instant,
    beat: Option<u8>,
    strike: Option<Instant>,
    low: Option<Instant>,
    confirm: Option<usize>,
    message: String,
    until: Option<Instant>,
}

impl App {
    fn open(data: &Path) -> Self {
        let (storage,book) = Storage::open(data);
        Self {
            guide: help::Guide::default(),
            book, storage, page: Page::Tempo, playing: false, pressed: None,
            preview: None, taps: Taps::default(), start: Instant::now(),
            beat: None, strike: None, low: None, confirm: None, message: String::new(), until: None,
        }
    }

    fn request(&self) -> Option<(Pattern,bool)> {
        self.playing.then_some((self.book.current,self.book.silent))
    }

    fn notice(&mut self, text: &str) {
        self.message = text.into();
        self.until = Some(Instant::now() + TAP_GAP);
    }

    fn clear(&mut self) {
        self.until = None;
        self.message.clear();
        self.confirm = None;
    }

    fn feedback(&mut self, pulse: Option<Pulse>) -> bool {
        if let Some(pulse) = pulse {
            if let Some(beat) = pulse.beat {
                self.beat = Some(beat);
                if pulse.main.is_some() { self.strike = Some(Instant::now()+Duration::from_millis(100)); }
            }
            if pulse.low { self.low = Some(Instant::now()+Duration::from_millis(105)); }
            self.page == Page::Tempo
        } else {
            self.playing = false;
            self.beat = None;
            self.strike = None;
            self.low = None;
            self.page = Page::Tempo;
            self.notice("Sound unavailable. Try Haptics only.");
            true
        }
    }

    fn apply(&mut self, action: Action, timestamp: u64) {
        use Action::*;
        let before = self.book.clone();
        let confirm = self.confirm;
        self.clear();
        if action != Tap { self.taps = Taps::default(); }
        let list = self.book.selected;
        let p = &mut self.book.current;
        match action {
            Open(page) => self.page = page,
            Play => self.playing = !self.playing,
            Tap => {
                let now = if timestamp != 0 { timestamp } else { self.start.elapsed().as_micros() as u64 };
                if let Some(bpm) = self.taps.tap(now) {
                    p.bpm = bpm;
                    self.notice("Keep tapping to refine the tempo");
                } else { self.notice("Tap again on the next beat"); }
            }
            Slide => if let Some(value) = self.preview.take() { p.bpm = value; },
            Change(delta) => p.bpm = (p.bpm as i16 + delta).clamp(MIN as i16,MAX as i16) as u16,
            Silent(value) => self.book.silent = value,
            Meter(change) => {
                p.meter = (p.meter as i8 + change).clamp(2,8) as u8;
                if p.beats[..p.meter as usize].iter().all(|&b| b==0) { p.beats[0] = 2; }
            }
            Level(index) => {
                p.beats[index] = (p.beats[index]+1)%3;
                if p.beats[..p.meter as usize].iter().all(|&b| b==0) {
                    p.beats[index] = 1;
                }
            }
            Divide(div) => p.div = div,
            Ratio(ratio) => p.ratio = ratio,
            List(index) => self.book.selected = index,
            Add => {
                let entries = &mut self.book.lists[list];
                if entries.len() == LIMIT { self.notice("This list is full. Choose another list."); }
                else { entries.push(*p); self.notice("Saved in this setlist"); }
            }
            Load(index) => {
                if let Some(entry) = self.book.lists[list].get(index) {
                    *p = *entry;
                    self.page = Page::Tempo;
                }
            }
            Remove(index) => {
                if confirm == Some(index) && index < self.book.lists[list].len() {
                    self.book.lists[list].remove(index);
                } else {
                    self.confirm = Some(index);
                    self.notice("Tap the same minus again to remove");
                }
            }
        }
        if self.book != before {
            let explicit = matches!(action,Add|Remove(_));
            if self.storage.write(&self.book,explicit).is_err() {
                if explicit { self.book = before; }
                self.notice("Couldn’t save. Check free space.");
            }
        }
    }

    fn touch(&mut self, event: &violet::Event) -> bool {
        use device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
        if event.kind == device::LIFECYCLE {
            self.guide.cancel_touch();
            self.pressed = None;
            self.preview = None;
            if event.value == device::FOCUS_LOST { self.playing = false; }
            return event.focus_gained();
        }
        if self.guide.handle(event, self.page == Page::Tempo && self.pressed.is_none()) {
            if self.guide.open() {
                self.playing = false;
                self.taps = Taps::default();
                self.clear();
            }
            return true;
        }
        if !matches!(event.kind,TOUCH_DOWN|TOUCH_MOVE|TOUCH_UP) { return false; }
        let hit = view::hit(self,event.x/2,event.y/2);
        if event.kind == TOUCH_DOWN {
            self.pressed = hit;
            if hit == Some(Action::Tap) { self.apply(Action::Tap,event.t_us); }
        }
        if self.pressed == Some(Action::Slide) {
            self.preview = Some(view::tempo_at(event.x/2));
        }
        if event.kind == TOUCH_UP {
            if let Some(action) = self.pressed.take() {
                if action == Action::Slide || (action != Action::Tap && hit == Some(action)) {
                    self.apply(action,event.t_us);
                }
            }
            return true;
        }
        event.kind == TOUCH_DOWN || self.pressed == Some(Action::Slide)
    }

    fn expire(&mut self) -> bool {
        let mut dirty = false;
        if self.until.is_some_and(|t| t <= Instant::now()) { self.clear(); dirty = true; }
        if self.strike.is_some_and(|t| t <= Instant::now()) { self.strike = None; dirty = true; }
        if self.low.is_some_and(|t| t <= Instant::now()) { self.low = None; dirty = true; }
        dirty
    }
}

fn main() -> io::Result<()> {
    let mut screen = Screen::open()?;
    let mut canvas = screen.canvas();
    let events = violet::events()?;
    let fonts = Typography::load();
    let mut app = App::open(Path::new("/data"));
    let mut player = Transport::new()?;
    let mut running = None;
    let mut dirty = true;
    loop {
        if running != app.request() {
            running = app.request();
            app.beat = None;
            app.strike = None;
            app.low = None;
            if !player.change(running) { app.feedback(None); }
            dirty = true;
        }
        for pulse in player.updates() { dirty |= app.feedback(pulse); }
        dirty |= app.expire();
        dirty |= app.guide.tick();
        if dirty {
            view::draw(&app,&mut canvas,&fonts);
            app.guide.draw(&mut canvas, &fonts);
            screen.show_all(&canvas);
        }
        let wait = if app.playing { Duration::from_millis(16) }
            else { app.until.map_or(Duration::from_secs(3600), |t| t.saturating_duration_since(Instant::now())) };
        dirty = match events.recv_timeout(app.guide.wait(wait)) {
            Ok(e) if e.kind == device::LIFECYCLE && e.value == device::QUIT => break,
            Ok(e) => app.touch(&e),
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => break,
        };
    }
    player.change(None);
    Ok(())
}

#[cfg(test)] mod tests;
