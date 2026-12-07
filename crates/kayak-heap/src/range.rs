//! The heap's one range of addresses (§63 step 6a.2, C747; the user's,
//! 2026-12-06: "Whole heap reservation. Especially since Fixpt is also
//! doing it."). A suffix ref (tag `010`, Fixpt's `object-model.md`) names
//! its owner by a word index of 34 bits from a base, as Fixpt's heap does,
//! whose memory is one reservation below 2^34 words (`fixpt-heap`'s
//! `MEM_WORDS`). So kc's heap is one too: [`RANGE_BYTES`] of addresses
//! reserved at its first use, no memory committed (`PROT_NONE`,
//! `MAP_NORESERVE`), from which every chunk, large object and file mapped
//! is carved; [`base`] its start.
//!
//! Chunks are taken from the range's front and never given back, as
//! before. Large objects and files mapped are taken from runs given back
//! first (first fit), else from the front too; given back, a run's pages
//! are dropped (`MADV_DONTNEED`, so read again as zero) and made
//! inaccessible again, and kept for the next. Elsewhere than Linux, no
//! range: each taken of the allocator, as before, and no base.

/// The range's bytes: 2^34 words, a suffix ref's owner's reach.
pub const RANGE_BYTES: usize = 1 << 37;

#[cfg(target_os = "linux")]
mod imp {
    use super::RANGE_BYTES;
    use std::sync::{Mutex, OnceLock};

    /// The range: its first byte's address, its front (the first byte
    /// never taken), and the runs given back, `(start, bytes)`, by start.
    struct Range {
        base: usize,
        state: Mutex<(usize, Vec<(usize, usize)>)>,
    }

    static RANGE: OnceLock<Range> = OnceLock::new();

    /// The alignment the range's start has: a chunk's, the largest any
    /// taker asks (`space.rs`'s chunks are aligned to their size).
    const ALIGN: usize = 1 << 21;

    fn range() -> &'static Range {
        RANGE.get_or_init(|| {
            let span = RANGE_BYTES + ALIGN;
            // SAFETY: an anonymous private mapping of no memory of ours,
            // inaccessible and committing none.
            let m = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    span,
                    libc::PROT_NONE,
                    libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_NORESERVE,
                    -1,
                    0,
                )
            };
            if m == libc::MAP_FAILED {
                panic!("kayak-heap: no {RANGE_BYTES} bytes of addresses to reserve for the heap");
            }
            // Exposed: each piece of it is found again by its address.
            let start = m.expose_provenance();
            let base = start.next_multiple_of(ALIGN);
            Range {
                base,
                state: Mutex::new((base, Vec::new())),
            }
        })
    }

    /// The range's first byte's address.
    pub fn base() -> Option<usize> {
        Some(range().base)
    }

    /// Whether `addr` is in the range.
    pub fn holds(addr: usize) -> bool {
        RANGE
            .get()
            .is_some_and(|r| (r.base..r.base + RANGE_BYTES).contains(&addr))
    }

    /// `bytes` of the range (a multiple of the system's page), aligned to
    /// `align` (a power of two), readable and writable, zero: a run given
    /// back first if one fits (first fit), else the front's.
    pub fn take(bytes: usize, align: usize) -> *mut u8 {
        let r = range();
        let at = {
            let mut st = r.state.lock().unwrap_or_else(|e| e.into_inner());
            let fit = st.1.iter().position(|&(s, n)| {
                let a = s.next_multiple_of(align);
                a + bytes <= s + n
            });
            match fit {
                Some(i) => {
                    let (s, n) = st.1.remove(i);
                    let a = s.next_multiple_of(align);
                    // What lies before and after the piece taken, kept.
                    if a > s {
                        st.1.insert(i, (s, a - s));
                    }
                    if a + bytes < s + n {
                        let j = st.1.partition_point(|&(q, _)| q < a + bytes);
                        st.1.insert(j, (a + bytes, s + n - (a + bytes)));
                    }
                    a
                }
                None => {
                    let a = st.0.next_multiple_of(align);
                    if a + bytes > r.base + RANGE_BYTES {
                        panic!("kayak-heap: the heap's {RANGE_BYTES} bytes of addresses are spent");
                    }
                    // What alignment passed over, a run of its own.
                    if a > st.0 {
                        let gap = (st.0, a - st.0);
                        let j = st.1.partition_point(|&(q, _)| q < gap.0);
                        st.1.insert(j, gap);
                    }
                    st.0 = a + bytes;
                    a
                }
            }
        };
        let p = std::ptr::with_exposed_provenance_mut::<u8>(at);
        // SAFETY: pages of the range, reserved and taken by no one else;
        // never touched since reserved, or dropped when given back, so
        // zero.
        if unsafe { libc::mprotect(p.cast(), bytes, libc::PROT_READ | libc::PROT_WRITE) } != 0 {
            panic!("kayak-heap: {bytes} bytes of the heap's range not made writable");
        }
        p
    }

    /// `bytes` at `p` (taken by [`take`], or the span a file was mapped
    /// over), given back: their pages dropped and inaccessible again, kept
    /// for the next taker. `remap`: a file was mapped there, so the span
    /// is made the range's anonymous memory again first.
    pub fn give_back(p: *mut u8, bytes: usize, remap: bool) {
        // SAFETY: a span of the range no one reaches any more.
        unsafe {
            if remap {
                let m = libc::mmap(
                    p.cast(),
                    bytes,
                    libc::PROT_NONE,
                    libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_NORESERVE | libc::MAP_FIXED,
                    -1,
                    0,
                );
                if m == libc::MAP_FAILED {
                    panic!("kayak-heap: a file's span of the heap's range not reserved again");
                }
            } else {
                libc::madvise(p.cast(), bytes, libc::MADV_DONTNEED);
                libc::mprotect(p.cast(), bytes, libc::PROT_NONE);
            }
        }
        let r = range();
        let mut st = r.state.lock().unwrap_or_else(|e| e.into_inner());
        let (s, mut n) = (p.addr(), bytes);
        let mut s = s;
        // Joined to the runs it touches, before and after.
        let j = st.1.partition_point(|&(q, _)| q < s);
        if j < st.1.len() && st.1[j].0 == s + n {
            n += st.1.remove(j).1;
        }
        if j > 0 && st.1[j - 1].0 + st.1[j - 1].1 == s {
            let (q, m) = st.1.remove(j - 1);
            s = q;
            n += m;
            st.1.insert(j - 1, (s, n));
        } else {
            st.1.insert(j, (s, n));
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    pub fn base() -> Option<usize> {
        None
    }
    pub fn holds(_: usize) -> bool {
        false
    }
}

pub use imp::*;

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn taken_zero_aligned_and_reused() {
        let page = 4096;
        let a = take(3 * page, page);
        assert!(holds(a.addr()) && a.addr() >= base().unwrap());
        // SAFETY: the bytes just taken, ours.
        unsafe {
            assert_eq!(*a, 0);
            *a.add(5) = 7;
        }
        give_back(a, 3 * page, false);
        let b = take(2 * page, page);
        assert_eq!(b.addr(), a.addr(), "a run given back is taken first");
        // SAFETY: as above.
        unsafe { assert_eq!(*b.add(5), 0, "given back, its pages read as zero") };
        let c = take(1 << 21, 1 << 21);
        assert_eq!(c.addr() % (1 << 21), 0);
        give_back(b, 2 * page, false);
    }
}
