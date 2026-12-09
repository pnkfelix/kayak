//! The survivors' census by origin (`KAYAK_GC_ORIGINS=PATH`; C692): each
//! page a thread takes noted with the stack that took it (return
//! addresses by frame pointers, as `frames` reads them; the workspace
//! builds with `force-frame-pointers`), and each object a collection
//! moves charged, in words, to its page's stack: what survives, by where
//! it was made, as near as a page says (a page's objects are mostly one
//! loop's). Pages a collection takes, its to-space, are one origin of
//! their own. Written at the process's exit, with its executable
//! mappings, for `scripts/gc-origins.py`, which names the frames.
//!
//! And by kind (C758): each object moved counted by its kind, its count
//! of fields, and a sum's tag (named by kayak-rt's [`set_tag_namer`]).

use std::collections::HashMap;
use std::io::Write as _;
use std::sync::{Mutex, OnceLock};

/// Frames kept of a stack.
const DEPTH: usize = 48;

#[derive(Default)]
struct Census {
    /// Each stack's number.
    stacks: HashMap<Vec<usize>, u32>,
    /// By number: its stack, pages taken, words moved by minors, by majors.
    /// Each stack's pages taken, words minors moved, words majors moved,
    /// and of those minors moved, words evacuated to a space (C785).
    rows: Vec<(Vec<usize>, u64, u64, u64, u64)>,
    /// Each page's start, its taker's number.
    pages: HashMap<usize, u32>,
    /// By kind (0 a pair), fields and a sum's tag word: objects moved by
    /// minors, their words; by majors, their words.
    kinds: HashMap<(u8, usize, u64), [u64; 4]>,
    /// A sum's tag word, its name.
    tags: HashMap<u64, String>,
    /// By the taker of its page, kind, fields and tag: objects moved by
    /// minors, their words.
    by_origin: HashMap<(u32, u8, usize, u64), [u64; 2]>,
}

static NAMER: OnceLock<fn(u64) -> Option<String>> = OnceLock::new();

/// How a sum's tag word is named, for the census by kind: kayak-rt's.
pub fn set_tag_namer(f: fn(u64) -> Option<String>) {
    let _ = NAMER.set(f);
}

const KIND_SUM: u8 = kayak_layout::kind("sum");

fn census() -> Option<&'static Mutex<Census>> {
    static C: OnceLock<Option<Mutex<Census>>> = OnceLock::new();
    C.get_or_init(|| {
        std::env::var_os("KAYAK_GC_ORIGINS")?;
        // SAFETY: registering a handler of no arguments, run at exit.
        unsafe { libc::atexit(written) };
        let mut c = Census::default();
        // Number 0: a collection's to-space.
        c.stacks.insert(Vec::new(), 0);
        c.rows.push((Vec::new(), 0, 0, 0, 0));
        Some(Mutex::new(c))
    })
    .as_ref()
}

/// Whether the census is asked for.
#[inline]
pub fn on() -> bool {
    census().is_some()
}

#[inline(always)]
fn frame_pointer() -> usize {
    let fp: usize;
    #[cfg(target_arch = "x86_64")]
    // SAFETY: a register read.
    unsafe {
        std::arch::asm!("mov {}, rbp", out(reg) fp, options(nomem, nostack, preserves_flags));
    }
    #[cfg(target_arch = "aarch64")]
    // SAFETY: a register read.
    unsafe {
        std::arch::asm!("mov {}, x29", out(reg) fp, options(nomem, nostack, preserves_flags));
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        fp = 0;
    }
    fp
}

/// The page at `start` taken: by a collection (`collecting`), or by the
/// stack that runs now.
#[inline(never)]
pub fn page_taken(start: usize, collecting: bool) {
    let Some(c) = census() else { return };
    let mut stack = Vec::new();
    if !collecting {
        let mut f = frame_pointer();
        while f != 0 && f & 7 == 0 && stack.len() < DEPTH {
            // SAFETY: a frame record of this thread's stack, by the chain
            // of frame pointers from this frame: two words, read.
            let (next, ret) = unsafe {
                let p = std::ptr::with_exposed_provenance::<usize>(f);
                (p.read(), p.add(1).read())
            };
            stack.push(ret);
            // Up the stack only, a frame at a time.
            if next <= f || next - f > 1 << 20 {
                break;
            }
            f = next;
        }
    }
    let mut c = c.lock().unwrap_or_else(|e| e.into_inner());
    let n = c.rows.len() as u32;
    let id = *c.stacks.entry(stack.clone()).or_insert(n);
    if id == n {
        c.rows.push((stack, 0, 0, 0, 0));
    }
    c.rows[id as usize].1 += 1;
    c.pages.insert(start, id);
}

/// An object of `words` at `addr` moved by a collection (`minor` or not):
/// charged to its page's taker; `placed` where a minor evacuated it to a
/// space (C773, C785: what a space's tables keep, by where it was made).
#[inline]
pub fn moved(addr: usize, words: usize, minor: bool, placed: bool) {
    let Some(c) = census() else { return };
    let mut c = c.lock().unwrap_or_else(|e| e.into_inner());
    let page = addr & !(crate::space::PAGE_BYTES - 1);
    if let Some(&id) = c.pages.get(&page) {
        let r = &mut c.rows[id as usize];
        if minor {
            r.2 += words as u64;
            if placed {
                r.4 += words as u64;
            }
        } else {
            r.3 += words as u64;
        }
    }
}

/// An object of the allocation moved: a pair, or headed at `main`
/// (`fields` its traced words), `words` long; counted by its kind.
#[inline]
pub fn moved_object(at: usize, pair: bool, main: usize, fields: &[u64], words: usize, minor: bool) {
    let Some(c) = census() else { return };
    let key = if pair {
        (0, 2, 0)
    } else {
        // SAFETY: an object's main header, as the collector read it.
        let h = unsafe { std::ptr::with_exposed_provenance::<u64>(main).read() };
        let kind = kayak_layout::H_KIND.get(h) as u8;
        let n = kayak_layout::H_FIELDS.get(h) as usize;
        let tag = if kind == KIND_SUM {
            fields.first().copied().unwrap_or(0)
        } else {
            0
        };
        (kind, n, tag)
    };
    let mut c = c.lock().unwrap_or_else(|e| e.into_inner());
    if key.2 != 0 && !c.tags.contains_key(&key.2) {
        let name = NAMER
            .get()
            .and_then(|f| f(key.2))
            .unwrap_or_else(|| format!("{:#x}", key.2));
        c.tags.insert(key.2, name);
    }
    let r = c.kinds.entry(key).or_default();
    let i = if minor { 0 } else { 2 };
    r[i] += 1;
    r[i + 1] += words as u64;
    if minor {
        let page = at & !(crate::space::PAGE_BYTES - 1);
        if let Some(&id) = c.pages.get(&page) {
            let r = c.by_origin.entry((id, key.0, key.1, key.2)).or_default();
            r[0] += 1;
            r[1] += words as u64;
        }
    }
}

extern "C" fn written() {
    let (Some(c), Some(path)) = (census(), std::env::var_os("KAYAK_GC_ORIGINS")) else {
        return;
    };
    let c = c.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = format!("process {}\n", std::process::id());
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
    for l in maps.lines().filter(|l| l.contains("r-xp")) {
        s.push_str("map ");
        s.push_str(l);
        s.push('\n');
    }
    for (stack, pages, minor, major, placed) in &c.rows {
        s.push_str(&format!("stackp {pages} {minor} {major} {placed}"));
        for r in stack {
            s.push_str(&format!(" {r:x}"));
        }
        s.push('\n');
    }
    let named = |kind: u8, tag: &u64| {
        let name = kayak_layout::KINDS
            .iter()
            .find(|k| k.code == kind)
            .map_or(if kind == 0 { "pair" } else { "?" }, |k| k.name);
        (name, c.tags.get(tag).map_or("-", String::as_str))
    };
    for ((kind, n, tag), r) in &c.kinds {
        let (name, tag) = named(*kind, tag);
        s.push_str(&format!(
            "kind {name} {n} {tag} {} {} {} {}\n",
            r[0], r[1], r[2], r[3]
        ));
    }
    for ((id, kind, n, tag), r) in &c.by_origin {
        let (name, tag) = named(*kind, tag);
        s.push_str(&format!("okind {id} {name} {n} {tag} {} {}\n", r[0], r[1]));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = f.write_all(s.as_bytes());
    }
}
