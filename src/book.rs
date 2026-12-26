//! Two complete, versioned records. A short write leaves the previous one
//! readable. Older runtimes with flat storage get /data/metro.a and metro.b.
use super::clock::Pattern;
use std::{fs,io::{self,Read,Write},path::{Path,PathBuf}};

pub const LISTS: usize = 3;
pub const LIMIT: usize = 6;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Book {
    pub current: Pattern,
    pub silent: bool,
    pub selected: usize,
    pub lists: [Vec<Pattern>; LISTS],
}

fn encode(p: Pattern) -> String {
    let beats: String = p.beats.iter().map(|&level| (b'0'+level) as char).collect();
    format!("{} {} {} {} {}", p.bpm,p.meter,beats,p.div,p.ratio)
}

fn decode(line: &str) -> Option<Pattern> {
    let mut fields = line.split_whitespace();
    let bpm = fields.next()?.parse().ok()?;
    let meter = fields.next()?.parse().ok()?;
    let bytes: [u8;8] = fields.next()?.as_bytes().try_into().ok()?;
    let beats = bytes.map(|b| b.wrapping_sub(b'0'));
    let div = fields.next()?.parse().ok()?;
    let ratio = fields.next()?.parse().ok()?;
    let p = Pattern { bpm, meter, beats, div, ratio };
    (p.valid() && fields.next().is_none()).then_some(p)
}

impl Book {
    pub fn serialize(&self, sequence: u64) -> String {
        let mut data = format!("metro-1 {sequence} {} {}\n{}\n", self.selected,self.silent,encode(self.current));
        for list in &self.lists {
            data.push_str(&format!("{}\n",list.len()));
            for p in list { data.push_str(&encode(*p)); data.push('\n'); }
        }
        data.push_str("END\n");
        data
    }

    pub fn parse(data: &str) -> Option<(u64,Self)> {
        let mut lines = data.strip_suffix("END\n")?.lines();
        let mut head = lines.next()?.strip_prefix("metro-1 ")?.split_whitespace();
        let seq = head.next()?.parse().ok()?;
        let selected = head.next()?.parse().ok()?;
        let silent = head.next()?.parse().ok()?;
        if selected >= LISTS || head.next().is_some() { return None; }
        let current = decode(lines.next()?)?;
        let mut book = Book { current, selected, silent, ..Book::default() };
        for list in &mut book.lists {
            let length: usize = lines.next()?.parse().ok()?;
            if length > LIMIT { return None; }
            for _ in 0..length { list.push(decode(lines.next()?)?); }
        }
        lines.next().is_none().then_some((seq,book))
    }
}

pub struct Storage {
    slots: [PathBuf;2],
    sequence: u64,
}

impl Storage {
    pub fn open(data: &Path) -> (Self,Book) {
        let dir = data.join("metro");
        let slots = if fs::create_dir_all(&dir).is_ok() { [dir.join("a"),dir.join("b")] }
            else { [data.join("metro.a"),data.join("metro.b")] };
        let (sequence,book) = slots.iter().filter_map(|path| {
            let mut content = String::new();
            fs::File::open(path).ok()?.take(4097).read_to_string(&mut content).ok()?;
            if content.len() > 4096 { return None; }
            Book::parse(&content)
        }).max_by_key(|(sequence,_)| *sequence).unwrap_or_default();
        (Self { slots, sequence },book)
    }

    pub fn write(&mut self, book: &Book, explicit: bool) -> io::Result<()> {
        let seq = self.sequence.checked_add(1).ok_or_else(|| io::Error::other("No free slot"))?;
        let mut file = fs::File::create(&self.slots[seq as usize%2])?;
        file.write_all(book.serialize(seq).as_bytes())?;
        if explicit { file.sync_all()?; }
        self.sequence = seq;
        Ok(())
    }
}
