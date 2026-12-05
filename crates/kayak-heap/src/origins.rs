//! The survivors' census by origin (`KAYAK_GC_ORIGINS=PATH`; C692): each
//! page a thread takes noted with the stack that took it (return
//! addresses by frame pointers, as `frames` reads them; the workspace
//! builds with `force-frame-pointers`), and each object a collection
//! moves charged, in words, to its page's stack: what survives, by where
//! it was made, as near as a page says (a page's objects are mostly one
//! loop's). Pages a collection takes, its to-space, are one origin of
//! their own. Written at the process's exit, with its executable
//! mappings, for `scripts/gc-origins.py`, which names the frames.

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
    rows: Vec<(Vec<usize>, u64, u64, u64)>,
    /// Each page's start, its taker's number.
    pages: HashMap<usize, u32>,
}

fn census() -> Option<&'static Mutex<Census>> {
    static C: OnceLock<Option<Mutex<Census>>> = OnceLock::new();
    C.get_or_init(|| {
        std::env::var_os("KAYAK_GC_ORIGINS")?;
        // SAFETY: registering a handler of no arguments, run at exit.
        unsafe { libc::atexit(written) };
        let mut c = Census::default();
        // Number 0: a collection's to-space.
        c.stacks.insert(Vec::new(), 0);
        c.rows.push((Vec::new(), 0, 0, 0));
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
        c.rows.push((stack, 0, 0, 0));
    }
    c.rows[id as usize].1 += 1;
    c.pages.insert(start, id);
}

/// An object of `words` at `addr` moved by a collection (`minor` or not):
/// charged to its page's taker.
#[inline]
pub fn moved(addr: usize, words: usize, minor: bool) {
    let Some(c) = census() else { return };
    let mut c = c.lock().unwrap_or_else(|e| e.into_inner());
    let page = addr & !(crate::space::PAGE_BYTES - 1);
    if let Some(&id) = c.pages.get(&page) {
        let r = &mut c.rows[id as usize];
        if minor {
            r.2 += words as u64;
        } else {
            r.3 += words as u64;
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
    for (stack, pages, minor, major) in &c.rows {
        s.push_str(&format!("stack {pages} {minor} {major}"));
        for r in stack {
            s.push_str(&format!(" {r:x}"));
        }
        s.push('\n');
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = f.write_all(s.as_bytes());
    }
}
