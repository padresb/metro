use super::*;
use clock::{Clock,Hit,RATIOS,RATE};
use player::{Render,Sounds};
use std::{fs,path::PathBuf};

struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("metro-{}-{tag}",std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[test]
fn ten_minutes_at_every_bpm_stays_within_half_a_sample() {
    let end = 600*RATE;
    for bpm in MIN..=MAX {
        let p = Pattern { bpm, div:4, ratio:1+(bpm as usize%5), ..Pattern::default() };
        let (a,b) = RATIOS[p.ratio];
        let mut clock = Clock::new(p);
        let (mut high,mut low) = (0u64,0u64);
        let mut previous = None;
        loop {
            let event = clock.next();
            if event.frame>end { break; }
            if let Some(previous) = previous { assert!(event.frame>previous); }
            previous = Some(event.frame);
            if event.main.is_some() {
                let numerator = high * 60 * RATE;
                let denominator = bpm as u64 * 4;
                assert!(2*(event.frame*denominator).abs_diff(numerator) <= denominator);
                high+=1;
            }
            if event.low {
                let numerator = low * 60 * RATE * a as u64;
                let denominator = bpm as u64 * b as u64;
                assert!(2*(event.frame*denominator).abs_diff(numerator) <= denominator);
                low+=1;
            }
        }
        assert_eq!(high,40*bpm as u64+1);
        assert_eq!(low,10*bpm as u64*b as u64/a as u64+1);
        assert_eq!(previous,Some(end));
    }
}

#[test]
fn rendered_pcm_has_exact_ten_minute_boundary_and_actual_transients() {
    let bpm = 137;
    let pattern = Pattern { bpm, div:3, ..Pattern::default() };
    let sounds = Sounds::new();
    let mut render = Render::new(pattern);
    let mut buffer = [0;997*4];
    let end = 600*RATE;
    let mut frame = 0u64;
    let mut count = 0u64;
    while frame<=end {
        let length = (end-frame+1).min(997);
        let mut trigger = None;
        render.fill(&sounds,&mut buffer[..length as usize*4],|pulse| {
            assert!(trigger.is_none());
            let expected = (count as f64 * 60. * RATE as f64 / (137.*3.)).round() as u64;
            assert_eq!(pulse.frame,expected);
            trigger = Some((pulse.frame-frame) as usize*4);
            count+=1;
        });
        if let Some(offset) = trigger {
            assert_ne!(buffer[offset..offset+2],[0,0]);
            assert_eq!(buffer[offset..offset+2],buffer[offset+2..offset+4]);
            if frame == end || frame+length>end { assert_eq!(frame+offset as u64/4,end); }
        }
        frame+=length;
    }
    assert_eq!(count,137*30+1);
}

#[test]
fn arbitrary_pcm_boundaries_preserve_both_click_tails_and_headroom() {
    let p = Pattern { bpm:293, ratio:1, div:4,..Pattern::default() };
    let sounds = Sounds::new();
    let mut full = vec![0;48000*4];
    Render::new(p).fill(&sounds,&mut full,|_| {});
    let mut split = vec![0;full.len()];
    let mut render = Render::new(p);
    for bytes in split.chunks_mut(37*4) { render.fill(&sounds,bytes,|_| {}); }
    assert_eq!(full,split);
    assert_eq!(i16::from_le_bytes([full[0],full[1]]),26000);
    for frame in full.chunks_exact(4) {
        assert_eq!(frame[..2],frame[2..]);
        assert!(i16::from_le_bytes([frame[0],frame[1]]).unsigned_abs() <= 26000);
    }
}

#[test]
fn ratios_rejoin_at_exact_cycle_boundary() {
    for (ratio,&(high,low)) in RATIOS.iter().enumerate().skip(1) {
        let p = Pattern { bpm:120,ratio,..Pattern::default() };
        let mut clock = Clock::new(p);
        let mut n = [0,0];
        loop {
            let event = clock.next();
            if event.frame>0 && event.low && event.beat.is_some() {
                assert_eq!(n,[high,low]);
                assert_eq!(event.frame,24000*high as u64);
                break;
            }
            n[0]+=event.beat.is_some() as u8;
            n[1]+=event.low as u8;
        }
    }
}

#[test]
fn accents_rests_subdivisions_and_silent_vibration_priority() {
    for div in 1..=4 {
        let mut p = Pattern { div,..Pattern::default() };
        p.beats[2]=0;
        let mut clock = Clock::new(p);
        for i in 0..8*div {
            let event = clock.next();
            let bar = i/div%4;
            let expected = if bar==2 { None }
                else if i%div>0 { Some(Hit::Sub) }
                else if bar==0 { Some(Hit::Accent) }
                else { Some(Hit::Regular) };
            assert_eq!(event.main,expected);
            assert_eq!(event.vibration(),match expected {
                Some(Hit::Accent)=>Some("press"),None=>None,_=>Some("tick")
            });
        }
    }
    let first = Clock::new(Pattern { ratio:1,..Pattern::default() }).next();
    assert!(first.low);
    assert_eq!(first.vibration(),Some("press"));
}

#[test]
fn tap_tempo_averages_jitter_and_rejects_bounce_missed_and_extra_taps() {
    let mut taps = Taps::default();
    let mut time = 1_000_000;
    assert_eq!(taps.tap(time),None);
    for gap in [490_000,510_000,500_000,1_000_000,210_000,290_000,500_000] {
        time+=gap;
        let bpm = taps.tap(time);
        if time>=2_000_000 { assert_eq!(bpm,Some(120)); }
    }
    assert_eq!(taps.tap(time+40_000),None);
    assert_eq!(taps.tap(time+500_000),Some(120));
    assert_eq!(taps.tap(time+4_000_000),None);
    assert_eq!(taps.tap(time+7_000_000),Some(20));
    let mut fast = Taps::default();
    fast.tap(0);
    assert_eq!(fast.tap(200_000),Some(300));
}

#[test]
fn setlists_round_trip_and_invalid_or_interrupted_records_are_rejected() {
    let tmp = Tmp::new("book");
    let (mut storage,mut book) = Storage::open(&tmp.0);
    for list in &mut book.lists {
        for bpm in 91..97 { list.push(Pattern { bpm,div:3,ratio:1,..Pattern::default() }); }
    }
    book.silent = true;
    book.selected = 2;
    let content = book.serialize(25);
    assert!(content.len()<4096);
    assert_eq!(Book::parse(&content),Some((25,book.clone())));
    for bad in ["120 4 1111 2 3","000 4 21111111 2 1","100 9 21111111 2 1","110 4 21111111 4 9"] {
        assert!(Book::parse(&content.replace("120 4 21111111 1 0",bad)).is_none());
    }
    storage.write(&book,true).unwrap();
    storage.write(&Book::default(),true).unwrap();
    fs::write(tmp.0.join("metro/a"),"metro-1 2 0 false\n").unwrap();
    assert_eq!(Storage::open(&tmp.0).1,book);
}

fn touch(app:&mut App,x:i32,y:i32,time:u64) {
    for kind in [device::TOUCH_DOWN,device::TOUCH_UP] {
        app.touch(&violet::Event { kind,t_us:time,x:x*2,y:y*2,value:0,code:0 });
    }
}

#[test]
fn main_target_registers_one_tap_per_touch_and_sets_are_independent() {
    let tmp = Tmp::new("touch");
    let mut app = App::open(&tmp.0);
    touch(&mut app,32,130,1_000_000);
    touch(&mut app,325,319,1_600_000);
    assert_eq!(app.book.current.bpm,100);
    touch(&mut app,180,650,0);
    assert!(app.playing);
    touch(&mut app,260,475,0);
    assert!(app.book.silent);
    touch(&mut app,180,549,0);
    assert_eq!(app.page,Page::Rhythm);
    touch(&mut app,205,369,0);
    touch(&mut app,150,489,0);
    assert_eq!(app.book.current.div,3);
    assert_eq!(app.book.current.ratio,2);
    touch(&mut app,36,60,0);
    touch(&mut app,30,50,0);
    assert_eq!(app.page,Page::Lists);
    touch(&mut app,170,184,0);
    assert_eq!(app.book.lists[0],vec![app.book.current]);
    touch(&mut app,170,114,0);
    touch(&mut app,170,184,0);
    touch(&mut app,327,257,0);
    assert_eq!(app.book.lists[1].len(),1);
    touch(&mut app,327,257,0);
    assert_eq!(app.book.lists[1].len(),0);
    assert_eq!(App::open(&tmp.0).book,app.book);
    touch(&mut app,30,111,0);
    touch(&mut app,138,249,0);
    assert_eq!(app.page,Page::Tempo);
    touch(&mut app,95,396,0);
    assert_eq!(app.book.current.bpm,20);
    touch(&mut app,265,396,0);
    assert_eq!(app.book.current.bpm,300);
    touch(&mut app,317,394,0);
    assert_eq!(app.book.current.bpm,300);
}

#[test]
fn shortening_meter_leaves_an_audible_beat_and_focus_loss_stops_transport() {
    let tmp = Tmp::new("lifecycle");
    let mut app = App::open(&tmp.0);
    app.book.current.beats = [0,0,0,1,1,1,1,1];
    app.apply(Action::Meter(-1),0);
    assert!(app.book.current.valid());
    app.apply(Action::Play,0);
    assert!(app.request().is_some());
    app.touch(&violet::Event { kind:device::LIFECYCLE, t_us:0, x:0,y:0,code:0,value:device::FOCUS_LOST });
    assert!(app.request().is_none());
}

#[test]
fn render_pages() {
    let tmp = Tmp::new("render");
    let mut app = App::open(&tmp.0);
    let f = Typography::load();
    let mut c = violet::Canvas::new(720,1600);
    for name in ["tempo","playing","rhythm","lists","dense"] {
        match name {
            "playing" => {
                app.book.current.bpm = 108;
                app.book.current.ratio = 2;
                app.book.current.div = 3;
                app.playing = true;
                app.beat = Some(1);
                app.strike = Some(Instant::now());
                app.low = Some(Instant::now());
            }
            "rhythm" => app.page=Page::Rhythm,
            "lists" => {
                app.page=Page::Lists;
                app.book.lists[0] = vec![Pattern { bpm:72,..Pattern::default() },
                    app.book.current, Pattern { bpm:145,div:4,ratio:4,..Pattern::default() }];
            }
            "dense" => {
                app.page=Page::Tempo;
                app.book.current.meter = 8;
                app.book.current.bpm = 300;
                app.book.silent = true;
                app.beat = Some(7);
            }
            _=>{}
        }
        view::draw(&app,&mut c,&f);
        if let Some(output) = std::env::var_os("METRO_FRAMES") {
            let mut data = vec![0u8;54];
            data[..2].copy_from_slice(b"BM");
            for (offset,value) in [(2,54+720*1600*3u32),(10,54),(14,40),(18,720),(22,1600)] {
                data[offset..offset+4].copy_from_slice(&value.to_le_bytes());
            }
            data[26]=1;
            data[28]=24;
            for row in c.px.chunks(720).rev() {
                for pixel in row { data.extend_from_slice(&pixel.to_le_bytes()[..3]); }
            }
            fs::write(Path::new(&output).join(format!("{name}.bmp")),data).unwrap();
        }
    }
}

#[test]
fn guide_stops_playback_and_isolates_pattern_controls() {
    let tmp = Tmp::new("guide");
    let mut app = App::open(&tmp.0);
    touch(&mut app,180,650,0);
    assert!(app.playing);
    touch(&mut app,334,50,0);
    assert!(app.guide.open() && !app.playing);
    touch(&mut app,317,394,0);
    touch(&mut app,180,549,0);
    assert_eq!(app.page,Page::Tempo);
    assert_eq!(app.book,Book::default());
    touch(&mut app,28,60,0);
    assert!(!app.guide.open());
    assert_eq!(app.page,Page::Tempo);
    touch(&mut app,180,549,0);
    assert_eq!(app.page,Page::Rhythm);
}
