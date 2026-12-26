use super::{*,Action::*,clock::{DIVISIONS,RATIOS}};
use violet::{Canvas,Color,faceplate::{self as fp,studio as st}};

const BG: Color = 0xfff4f1ea;
const TILE: Color = 0xffe6e1d7;
const DOWN: Color = 0xffdcd6ca;
const PAPER: Color = 0xfffffefa;
const INK: Color = 0xff24241f;
const SOFT: Color = 0xff625f56;
const TRACK: Color = 0xffd0cabf;
const PULSE: Color = 0xff13735e;

pub fn tempo_at(x: i32) -> u16 {
    MIN + (((x-95).clamp(0,170) * (MAX-MIN) as i32 + 85)/170) as u16
}

pub fn hit(app: &App, x: i32, y: i32) -> Option<Action> {
    if !(8..352).contains(&x) { return None; }
    let index = |n:usize| (x-8) as usize*n/344;
    if (28..85).contains(&y) {
        return match app.page {
            Page::Tempo if x < 86 && y < 68 => Some(Open(Page::Lists)),
            Page::Tempo => None,
            _ if x < 68 => Some(Open(Page::Tempo)),
            _ => None,
        };
    }
    match app.page {
        Page::Tempo => match y {
            94..=353 => Some(Tap),
            365..=440 if x < 78 => Some(Change(-1)),
            365..=440 if x >= 282 => Some(Change(1)),
            365..=440 => Some(Slide),
            454..=515 => Some(Silent(x >= 180)),
            521..=576 => Some(Open(Page::Rhythm)),
            _ if (x-180).pow(2)+(y-650).pow(2) <= 61*61 => Some(Play),
            _ => None,
        }
        Page::Rhythm => match y {
            95..=157 if x < 90 => Some(Meter(-1)),
            95..=157 if x >= 270 => Some(Meter(1)),
            206..=271 => Some(Level(index(app.book.current.meter as usize))),
            346..=407 => Some(Divide(index(4) as u8+1)),
            459..=522 => Some(Ratio(index(RATIOS.len()))),
            _ => None,
        }
        Page::Lists => match y {
            94..=150 => Some(List(index(3))),
            159..=219 => Some(Add),
            230..=649 => {
                let i = (y as usize-230)/70;
                if i >= app.book.lists[app.book.selected].len() { None }
                else if x < 285 { Some(Load(i)) } else { Some(Remove(i)) }
            }
            _ => None,
        }
    }
}

fn text(c: &mut Canvas,f: &Typography,s: &str,x: f32,y: f32,size: f32,ink: Color) {
    let style = fp::Style { size,line:size*1.25, ..fp::t().body };
    f.label_mid(c,style,s,x-175.,x+175.,y-size*0.625,ink);
}

fn button(app: &App,c: &mut Canvas,f: &Typography, action: Action, r: [f32;4], title: &str, chosen: bool) {
    let [x,y,w,h] = r;
    let down = app.pressed == Some(action);
    let fill = match (chosen,down) { (true,true)=> SOFT, (true,false)=> INK, (false,true)=> DOWN, _ => TILE };
    c.round_rect(st::rect(x,y,w,h),30.,fill);
    let size = if title == "+" || title == "−" { 26. } else { 14. };
    text(c,f,title,x+w/2.,y+h/2.,size,if chosen { PAPER } else { INK });
}

fn segment(i: usize,n: usize,y: f32,h: f32) -> [f32;4] {
    let span = 344./n as f32;
    [9.+i as f32*span,y,span-2.,h]
}

fn beat_bar(app: &App,c: &mut Canvas,f: &Typography) {
    let p = app.book.current;
    let n = p.meter as usize;
    let span = 310./n as f32;
    for i in 0..n {
        let level = p.beats[i];
        let on = app.beat == Some(i as u8);
        let x = 25.+i as f32*span;
        let tile = if on { INK } else if level==0 { BG } else { TILE };
        c.round_rect(st::rect(x+2.,282.,span-4.,48.),19.,tile);
        text(c,f,&(i+1).to_string(),x+span/2.,305.,18.,if on { PAPER } else { INK });
        let width = match level { 2 => 17., 1 => 5., _ => 0. };
        if width > 0. {
            c.round_rect(st::rect(x+(span-width)/2.,320.,width,4.),4.,if on { PAPER } else { PULSE });
        }
    }
}

fn tempo(app: &App,c: &mut Canvas,f: &Typography) {
    let pattern = app.book.current;
    let bpm = app.preview.unwrap_or(pattern.bpm);
    let held = if app.pressed == Some(Open(Page::Lists)) { 1. } else { 0. };
    st::key(c,f,8.,36.,76.,22.,"Setlists",false,held,0.,|_,_,_,_,_| {});
    st::tile(c,8.,94.,344.,260.,if app.pressed == Some(Tap) { DOWN } else { PAPER });
    let prompt = if app.playing || !app.message.is_empty() { "Tap tempo" } else { "Tap to set tempo" };
    text(c,f,prompt,180.,125.,18.,PULSE);
    if app.strike.is_some() {
        let strong = app.beat.is_some_and(|i| pattern.beats[i as usize] == 2);
        for x in [217.,503.] { c.circle(x,250.,if strong { 17. } else { 11. },PULSE); }
    }
    text(c,f,&bpm.to_string(),180.,194.,96.,INK);
    text(c,f,"beats per minute",180.,255.,14.,SOFT);
    beat_bar(app,c,f);
    button(app,c,f,Change(-1),[8.,367.,68.,69.],"−",false);
    button(app,c,f,Change(1),[284.,367.,68.,69.],"+",false);
    let x = 95.+170.*(bpm-MIN) as f32/(MAX-MIN) as f32;
    c.round_rect(st::rect(95.,392.,170.,4.),4.,TRACK);
    c.round_rect(st::rect(95.,392.,x-95.,4.),4.,INK);
    c.circle(x*2.,788.,if app.preview.is_some() { 26. } else { 21. },INK);
    text(c,f,"20",95.,421.,13.,SOFT);
    text(c,f,"300",265.,421.,13.,SOFT);
    for (i,mode) in ["Sound","Haptics only"].into_iter().enumerate() {
        button(app,c,f,Silent(i==1),segment(i,2,454.,61.),mode,app.book.silent == (i==1));
    }
    let down = app.pressed == Some(Open(Page::Rhythm));
    st::tile(c,9.,525.,342.,48.,if down { st::PRESSED } else { PAPER });
    text(c,f,"Rhythm",51.,549.,15.,INK);
    st::words_centred(c,f,&pattern.summary(),191.,539.,st::TILE_INK);
    for dy in [-10.,10.] { c.line(650.,1098.+dy,660.,1098.,3.,INK); }
    if pattern.ratio != 0 {
        c.circle(605.,1098.,if app.low.is_some() { 16. } else { 10. },
                 if app.low.is_some() { PULSE } else { TRACK });
    }
    c.circle(360.,1300.,if app.pressed == Some(Play) { 109. } else { 115. },INK);
    text(c,f,if app.playing { "Stop" } else { "Start" },180.,650.,24.,PAPER);
}

fn rhythm(app: &App,c: &mut Canvas,f: &Typography) {
    let p = app.book.current;
    button(app,c,f,Meter(-1),[8.,95.,78.,62.],"−",false);
    text(c,f,&format!("{} beats per bar",p.meter),180.,126.,18.,INK);
    button(app,c,f,Meter(1),[274.,95.,78.,62.],"+",false);
    text(c,f,"Tap a beat to change its accent",180.,184.,15.,SOFT);
    for i in 0..p.meter as usize {
        let rect = segment(i,p.meter as usize,206.,65.);
        let strong = p.beats[i] == 2;
        let value = if p.beats[i]==0 { "–".to_string() } else { (i+1).to_string() };
        button(app,c,f,Level(i),rect,&value,strong);
        let width = match p.beats[i] { 2 => 17., 1 => 5., _=>0. };
        if width>0. {
            c.round_rect(st::rect(rect[0]+(rect[2]-width)/2.,255.,width,4.),4.,if strong { PAPER } else { PULSE });
        }
    }
    text(c,f,"Accent    ·    Rest    ·    Regular",180.,290.,13.,SOFT);
    text(c,f,"Subdivision",180.,326.,17.,INK);
    for (i,name) in DIVISIONS.into_iter().enumerate() {
        button(app,c,f,Divide(i as u8+1),segment(i,4,346.,61.),name,p.div as usize == i+1);
    }
    text(c,f,"Polyrhythm",180.,438.,17.,INK);
    for i in 0..RATIOS.len() {
        let label = Pattern { ratio:i,..p }.ratio_text();
        button(app,c,f,Ratio(i),segment(i,RATIOS.len(),459.,63.),&label,p.ratio == i);
    }
    st::tile(c,8.,538.,344.,153.,PAPER);
    let (main,low) = RATIOS[p.ratio];
    if p.ratio == 0 {
        text(c,f,"One pulse",180.,581.,19.,INK);
        text(c,f,"Pick a ratio to add a lower click",180.,626.,15.,SOFT);
    } else {
        text(c,f,&format!("{main} beats against {low} low clicks"),180.,565.,16.,INK);
        for (number,name,cy,color) in [(main,"High",606.,INK),(low,"Low",652.,PULSE)] {
            text(c,f,name,46.,cy,14.,color);
            c.line(166.,cy*2.,634.,cy*2.,3.,TRACK);
            for j in 0..=number {
                let x = 166.+468.*j as f32/number as f32;
                c.circle(x,cy*2.,14.,color);
                if j == number { c.circle(x,cy*2.,10.,PAPER); }
            }
        }
    }
}

fn lists(app: &App,c: &mut Canvas,f: &Typography) {
    for (i,title) in ["Set A","Set B","Set C"].into_iter().enumerate() {
        button(app,c,f,List(i),segment(i,3,94.,56.),title,app.book.selected==i);
    }
    let label = format!("+    Save current tempo   ·   {} BPM",app.book.current.bpm);
    button(app,c,f,Add,[8.,159.,344.,60.],&label,false);
    let list = &app.book.lists[app.book.selected];
    if list.is_empty() {
        text(c,f,"Your setlist is empty",180.,334.,18.,INK);
        text(c,f,"Save the current rhythm to play it later.",180.,369.,15.,SOFT);
    }
    for (i,entry) in list.iter().enumerate() {
        let y = 230.+i as f32*70.;
        let color = if app.pressed == Some(Load(i)) { DOWN } else { PAPER };
        c.round_rect(st::rect(8.,y,274.,67.),30.,color);
        text(c,f,&format!("{} BPM",entry.bpm),145.,y+22.,19.,INK);
        text(c,f,&entry.summary(),145.,y+46.,13.,SOFT);
        button(app,c,f,Remove(i),[285.,y,67.,67.],"−",app.confirm == Some(i));
    }
    if !list.is_empty() {
        text(c,f,"Tap a saved tempo to load its rhythm",180.,679.,14.,SOFT);
    }
}

pub fn draw(app: &App,c: &mut Canvas,f: &Typography) {
    c.fill(c.bounds(),BG);
    let name = match app.page { Page::Tempo=>"Metronome", Page::Rhythm=>"Rhythm", Page::Lists=>"Setlists" };
    if app.page == Page::Tempo {
        crate::help::header_ink(c,f,name,crate::SUBTITLE,INK,SOFT);
    } else {
        st::name(c,f,name,st::NAME_TOP);
        let down = app.pressed == Some(Open(Page::Tempo));
        c.round_rect(st::rect(12.,37.,45.,45.),26.,if down { DOWN } else { TILE });
        for d in [-13.,13.] { c.line(74.,119.+d,61.,119.,4.,INK); }
    }
    match app.page {
        Page::Tempo => tempo(app,c,f),
        Page::Rhythm => rhythm(app,c,f),
        Page::Lists => lists(app,c,f),
    }
    let info = if !app.message.is_empty() { &app.message }
        else if app.page == Page::Tempo && app.book.silent && !violet::haptic::allowed() { "Touch signals are off in Settings" }
        else if app.page == Page::Tempo && !app.playing { "Tap twice in time, then press Start" }
        else if app.page == Page::Tempo && app.book.current.ratio != 0 { "The dot beside the ratio marks the low beat" }
        else { "" };
    text(c,f,info,180.,729.,13.,SOFT);
    fp::home_indicator(c);
}
