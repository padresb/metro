//! The device consumes 48 kHz interleaved stereo S16LE. The worker owns the
//! file and clock, so painting a frame or writing the setlist cannot stall it.
use crate::clock::{elapsed, Clock, Hit, Pattern, Pulse};
use std::{
    fs::{File,OpenOptions}, io::{self,Write},
    sync::mpsc::{self,Receiver,Sender,RecvTimeoutError}, thread,
    time::Instant,
};

const FRAMES: usize = 480;
const LENGTH: usize = 384;

// Four 8 ms percussive transients. No recorded material or sustained tones.
// Even an accented hit and a low click together stay below full scale.
pub struct Sounds([[i16; LENGTH]; 4]);

impl Sounds {
    pub fn new() -> Self {
        let clicks = [(2280.,13900.), (1680.,9900.), (1260.,5400.), (660.,12100.)];
        let mut sounds = [[0; LENGTH]; 4];
        for (i, (hz, level)) in clicks.into_iter().enumerate() {
            for (j, sample) in sounds[i].iter_mut().enumerate() {
                let phase = j as f32 * std::f32::consts::TAU * hz / crate::clock::RATE as f32;
                let decay = (1. - j as f32/LENGTH as f32).powi(4);
                let strike = 0.78 * phase.cos() + 0.22 * (2.37*phase).cos();
                *sample = (level * decay * strike) as i16;
            }
        }
        Self(sounds)
    }
}

pub struct Render {
    clock: Clock,
    next: Pulse,
    frame: u64,
    voices: [Option<(Hit,usize)>; 2],
}

impl Render {
    pub fn new(pattern: Pattern) -> Self {
        let mut clock = Clock::new(pattern);
        let next = clock.next();
        Self { clock, next, frame: 0, voices: [None,None] }
    }

    // Preserve both click tails over arbitrary output buffer boundaries.
    pub fn fill(&mut self, sounds: &Sounds, bytes: &mut [u8], mut show: impl FnMut(Pulse)) {
        for stereo in bytes.chunks_exact_mut(4) {
            if self.frame == self.next.frame {
                let pulse = self.next;
                if let Some(hit) = pulse.main { self.voices[0] = Some((hit,0)); }
                if pulse.low { self.voices[1] = Some((Hit::Low,0)); }
                show(pulse);
                self.next = self.clock.next();
            }
            let mut sample = 0i16;
            for voice in &mut self.voices {
                if let Some((hit, pos)) = *voice {
                    sample += sounds.0[hit as usize][pos];
                    *voice = (pos+1 < LENGTH).then_some((hit,pos+1));
                }
            }
            let [lo,hi] = sample.to_le_bytes();
            stereo.copy_from_slice(&[lo,hi,lo,hi]);
            self.frame += 1;
        }
    }
}

#[derive(Copy,Clone)]
struct Request {
    id: u64,
    play: Option<(Pattern,bool)>,
}

pub struct Transport {
    id: u64,
    send: Sender<Request>,
    feedback: Receiver<(u64,Option<Pulse>)>,
}

impl Transport {
    pub fn new() -> io::Result<Self> {
        let (send, commands) = mpsc::channel();
        let (tell, feedback) = mpsc::channel();
        thread::Builder::new().name("metro-clock".into()).spawn(move || {
            let sounds = Sounds::new();
            let mut output = None;
            let mut incoming = commands.recv().ok();
            while let Some(request) = incoming {
                incoming = match play(request,&commands,&tell,&mut output,&sounds) {
                    Ok(next) => next,
                    Err(_) => {
                        output = None;
                        let _ = tell.send((request.id,None));
                        commands.recv().ok()
                    }
                };
            }
        })?;
        Ok(Self { id: 0, send, feedback })
    }

    pub fn change(&mut self, play: Option<(Pattern,bool)>) -> bool {
        self.id += 1;
        self.send.send(Request { id:self.id, play }).is_ok()
    }

    pub fn updates(&self) -> impl Iterator<Item=Option<Pulse>> + '_ {
        self.feedback.try_iter().filter_map(|(id,pulse)| (id == self.id).then_some(pulse))
    }
}

fn play(request: Request, commands: &Receiver<Request>, tell: &Sender<(u64,Option<Pulse>)>,
        output: &mut Option<File>, sounds: &Sounds) -> io::Result<Option<Request>> {
    let Some((pattern, silent)) = request.play else {
        *output = None;
        return Ok(commands.recv().ok());
    };
    let show = |p: Pulse| {
        if p.beat.is_some() || p.low { let _ = tell.send((request.id,Some(p))); }
    };
    if silent {
        *output = None;
    } else if output.is_none() {
        *output = Some(OpenOptions::new().write(true).open("/dev/violet/audio")?);
    }
    let mut render = Render::new(pattern);
    let mut pcm = [0; FRAMES*4];
    let mut clock = Clock::new(pattern);
    let mut pulse = clock.next();
    let started = Instant::now();
    loop {
        let frame = if let Some(out) = output {
            render.fill(sounds,&mut pcm,show);
            out.write_all(&pcm)?;
            // Keep one extra 10 ms block queued to cover scheduling jitter.
            render.frame.saturating_sub(FRAMES as u64)
        } else {
            if let Some(signal) = pulse.vibration() { violet::haptic(signal); }
            show(pulse);
            pulse = clock.next();
            pulse.frame
        };
        let wait = elapsed(frame).saturating_sub(started.elapsed());
        match commands.recv_timeout(wait) {
            Ok(next) => return Ok(Some(commands.try_iter().last().unwrap_or(next))),
            Err(RecvTimeoutError::Disconnected) => return Ok(None),
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_and_counter_clicks_have_distinct_pitch() {
        let sounds = Sounds::new();
        let crossings = |hit: Hit| {
            sounds.0[hit as usize][..LENGTH/2].windows(2)
                .filter(|pair| pair[0].signum()!=pair[1].signum()).count()
        };
        assert!(crossings(Hit::Accent) > crossings(Hit::Regular));
        assert!(crossings(Hit::Regular) > crossings(Hit::Low));
    }

    #[test]
    fn silent_mode_releases_output_before_advancing_the_clock() {
        let (stop,commands) = mpsc::channel();
        let (tell,updates) = mpsc::channel();
        stop.send(Request { id: 2, play: None }).unwrap();
        let mut pattern = Pattern::default();
        pattern.beats[0] = 0;
        let silent = Request { id: 1, play: Some((pattern,true)) };
        let mut output = Some(File::open(std::env::current_exe().unwrap()).unwrap());
        let next = play(silent,&commands,&tell,&mut output,&Sounds::new()).unwrap().unwrap();
        assert!(output.is_none());
        assert_eq!(next.id,2);
        let (id,pulse) = updates.try_recv().unwrap();
        assert_eq!(id,1);
        assert_eq!(pulse.unwrap().frame,0);
    }
}
