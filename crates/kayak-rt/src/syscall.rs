//! Syscalls (`CLAUDES_CHOICES.md` C225, `docs/research/syscalls.md`):
//! what kayak-rt provides by name to a runtime written in KFX, at a type
//! both sides state, compared as text in canonical form, as Fixpt's
//! `fixpt_runtime::syscall` does. A KFX program declares each with
//! `define-syscall` or `define-optional-syscall`, which the checker expands
//! into calls of these (`syscall_require`, `syscall_available`,
//! `syscallN`), each given its label for messages, its host name and its
//! type's text; what crosses crosses as `Native` words, Fixpt's layout.

use crate::{Native, Str, fail};
use kayak_layout as layout;

/// One syscall: its host name, its type in canonical form, and what it
/// does with its arguments, each a word of Fixpt's layout.
struct Syscall {
    host: &'static str,
    canonical: &'static str,
    run: fn(&[u64]) -> u64,
}

fn int(w: u64) -> i64 {
    i64::of_word(w)
}

/// The standard input, the clock and the processes beside the program, as
/// kayak's shared `%sched` asks a guest's for them (C577; the cells
/// machine's and the engine's tasks): kayak-rt's world's. Their reads and
/// writes are FX-26's own primitives there, not the scheduler's.
struct WorldIo;

impl kayak_heap::sched::Io for WorldIo {
    fn stdin_ready(&self) -> bool {
        crate::world::stdin_ready_p()
    }
    fn read_byte(&self) -> i64 {
        -1
    }
    fn write_some(&self, _fd: i32, _bytes: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("%sched: no writes of a guest's"))
    }
    fn write_all(&self, _fd: i32, _bytes: &[u8]) -> i64 {
        -1
    }
    fn wait_any(&self, until: Option<i64>, input: bool, _outs: &[i32]) {
        if input {
            crate::world::stdin_wait(until.unwrap_or(-1));
        } else if let Some(t) = until {
            crate::world::sleep_until(t);
        }
    }
    fn failed(&self, _e: &std::io::Error) -> i64 {
        -1
    }
    fn detail(&self) -> String {
        String::new()
    }
    fn taken(&self, _fd: i32, _text: &str) -> bool {
        false
    }
    fn process_output_ready(&self, p: i64) -> Result<bool, String> {
        Ok(crate::world::process_output_ready(p))
    }
    fn process_ended(&self, p: i64) -> Result<bool, String> {
        Ok(crate::world::process_ended(p))
    }
    fn process_news(&self) -> Result<i64, String> {
        Ok(crate::int_to_i64(crate::world::process_news()))
    }
    fn process_wait(&self, until: i64, input: bool) {
        crate::world::process_wait(until, input);
    }
    fn now(&self) -> i64 {
        crate::world::clock()
    }
}

/// `kayak:sched-machine/1`'s question `what`, of the shared `%sched`'s
/// state, for a guest machine's polls (the words it answers the guest's,
/// `#f` for none). Of integers alone, as are the other `kayak:sched-…`
/// syscalls: in a native call (`kayak:call-native/1`) a string crossing is
/// made in the heap native code was given (kayak-jit's `HOST`), the guest's
/// own, behind its back (C577: found by `made-code-x86_64/`).
fn sched_machine(what: i64, arg: i64) -> i64 {
    use kayak_heap::sched;
    let none = layout::value::Value::FALSE.raw() as i64;
    let or_none = |w: u64| if w == 0 { none } else { w as i64 };
    let now = crate::world::clock();
    match what {
        0 => i64::from(sched::preempt_wanted(now)),
        1 => sched::preempt_take() as i64,
        2 => {
            sched::quiet_enter();
            0
        }
        3 => {
            sched::quiet_leave();
            0
        }
        4 => i64::from(sched::take_grace()),
        5 => or_none(sched::tag()),
        6 => or_none(sched::preempt()),
        7 => i64::from(sched::wanted(now, arg != 0)),
        _ => fail("kayak:sched-machine/1: no such question"),
    }
}

/// The syscalls kayak-rt has.
const SYSCALLS: &[Syscall] = &[
    // The shared `%sched` (C577, `kayak_heap::sched`) for a guest machine of
    // Fixpt's heap: an operation of its exchange (`kayak_heap::sched::X_OP`
    // ...), 0 done, `n > 0` room of `n` words wanted, -1 failed; the
    // failure's words; the state's words, out for its collector and back.
    Syscall {
        host: "kayak:sched-op/1",
        canonical: "(poly ((r1 region)) (subr (maxeff (io sys) (read r1) (write r1)) ((flatarrayof i64 r1) (flatarrayof i64 r1)) int))",
        run: |a| kayak_heap::sched::guest_op((a[0] & !7) as *mut u64, a[1] & !7, &WorldIo).word(),
    },
    // The last failure's words, its code points from `x[0]`, as many as
    // the array has (`len`): how many there are.
    Syscall {
        host: "kayak:sched-failure/1",
        canonical: "(poly ((r1 region)) (subr (maxeff (io sys) (write r1)) ((flatarrayof i64 r1) int) int))",
        run: |a| {
            let ps: Vec<u64> = kayak_heap::sched::guest_failure()
                .chars()
                .map(|c| c as u64)
                .collect();
            let len = usize::try_from(int(a[1])).unwrap_or(0);
            kayak_jit::words_put((a[0] & !7) as usize, &ps[..ps.len().min(len)]);
            (ps.len() as i64).word()
        },
    },
    // The current task failed, its message's `n` code points from `x[0]`, the
    // scheduler's prompt on the stack if `reach`: the tag to abort to, or `#f`.
    Syscall {
        host: "kayak:sched-task-failed/1",
        canonical: "(poly ((r1 region)) (subr (maxeff (io sys) (read r1)) ((flatarrayof i64 r1) int int) int))",
        run: |a| {
            let n = usize::try_from(int(a[1])).unwrap_or(0);
            let m: String = kayak_jit::words_at((a[0] & !7) as usize, n)
                .into_iter()
                .map(|p| char::from_u32(p as u32).unwrap_or('\u{fffd}'))
                .collect();
            let none = layout::value::Value::FALSE.raw() as i64;
            kayak_heap::sched::task_failed(&m, |tag| (int(a[2]) != 0).then_some(tag))
                .map_or(none, |t| t as i64)
                .word()
        },
    },
    Syscall {
        host: "kayak:sched-roots/1",
        canonical: "(poly ((r1 region)) (subr (maxeff (io sys) (write r1)) ((flatarrayof i64 r1) int) int))",
        run: |a| {
            let len = usize::try_from(int(a[1])).unwrap_or(0);
            (kayak_heap::sched::guest_roots((a[0] & !7) as *mut u64, len) as i64).word()
        },
    },
    Syscall {
        host: "kayak:sched-roots-set/1",
        canonical: "(poly ((r1 region)) (subr (maxeff (io sys) (read r1)) ((flatarrayof i64 r1) int) unit))",
        run: |a| {
            let n = usize::try_from(int(a[1])).unwrap_or(0);
            kayak_heap::sched::guest_roots_set((a[0] & !7) as *const u64, n);
            ().word()
        },
    },
    Syscall {
        host: "kayak:sched-machine/1",
        canonical: "(subr (io sys) (int int) int)",
        run: |a| sched_machine(int(a[0]), int(a[1])).word(),
    },
    // An executable view of a flat array's range (kayak-jit's `exec_view`):
    // words `start` to `start + n` of the array, whole pages of a
    // reservation nothing has written there; the distance in bytes from
    // the array's address to the view's, or -1.
    Syscall {
        host: "code:exec-view/1",
        canonical: "(poly ((r1 region)) (subr (maxeff (io sys) (write r1)) ((flatarrayof i64 r1) int int) int))",
        run: |a| {
            let (start, n) = (int(a[1]), int(a[2]));
            let at = (a[0] & !7) as usize;
            let view = match (usize::try_from(start), usize::try_from(n)) {
                (Ok(s), Ok(n)) => kayak_jit::exec_view(at + 8 * s, 8 * n)
                    .map(|rx| rx as i64 - (at + 8 * s) as i64),
                _ => None,
            };
            view.unwrap_or(-1).word()
        },
    },
    Syscall {
        host: "code:page-words/1",
        canonical: "(subr (io sys) () int)",
        run: |_| ((kayak_jit::page_bytes() / 8) as i64).word(),
    },
    // The instruction cache made to see words `start` to `start + n` of a
    // viewed range as written: none, where no view holds them.
    Syscall {
        host: "code:flush/1",
        canonical: "(poly ((r1 region)) (subr (maxeff (io sys) (read r1)) ((flatarrayof i64 r1) int int) unit))",
        run: |a| {
            let (start, n) = (int(a[1]), int(a[2]));
            if let (Ok(s), Ok(n)) = (usize::try_from(start), usize::try_from(n)) {
                kayak_jit::flush_written((a[0] & !7) as usize + 8 * s, 8 * n);
            }
            ().word()
        },
    },
    // A call of native code a runtime made (tier 1's code area): `m` a
    // mailbox of words, the closure, the entry's address, then `n`
    // arguments, each a word of Fixpt's layout; the answer put in `m[0]`.
    // 0, or why not: a trap's kind (1 to 5), 6 a routine kayak-jit has not,
    // 7 a trap said otherwise (its words not kept).
    Syscall {
        host: "kayak:call-native/1",
        canonical: "(poly ((r1 region)) (subr (maxeff (io sys) (read r1) (write r1)) ((flatarrayof i64 r1) int) int))",
        run: |a| {
            kayak_jit::call_mailbox((a[0] & !7) as usize, int(a[1]).clamp(0, 8) as usize).word()
        },
    },
    // Whether the standard input is ready, having waited until it is or the
    // clock reaches the deadline given (-1: none): for a scheduler with
    // nothing to run but tasks that wait for input (C232; Fixpt's
    // `wait_stdin`). KFX has `stdin-ready?` and `sleep-until`, not both at
    // once.
    Syscall {
        host: "io:stdin-wait/1",
        canonical: "(subr (io sys) (i64) bool)",
        run: |a| crate::world::stdin_wait(int(a[0])).word(),
    },
    // Programs run beside this one, for a scheduler (C296; Heist's F6):
    // whether process `p` has output to take; whether it has ended, its
    // output all read; and a wait until one has news, the standard input is
    // ready (if asked) or a deadline (-1: none) comes.
    Syscall {
        host: "io:process-output-ready/1",
        canonical: "(subr (io sys) (i64) bool)",
        run: |a| crate::world::process_output_ready(int(a[0])).word(),
    },
    Syscall {
        host: "io:process-ended/1",
        canonical: "(subr (io sys) (i64) bool)",
        run: |a| crate::world::process_ended(int(a[0])).word(),
    },
    Syscall {
        host: "io:process-wait/1",
        canonical: "(subr (io sys) (i64 bool) bool)",
        run: |a| crate::world::process_wait(int(a[0]), bool::of_word(a[1])).word(),
    },
    // Text in a runtime's own words (C233): code points, one or two to a
    // word, written from a flat array's range to the standard output (1)
    // or error (2), 0 or -1; a line read and kept, how many code points
    // (-1 the end, -2 a failure); those put into a range; a failure's kind
    // and detail. So that a machine's I/O makes no KFX string, which is
    // never freed.
    Syscall {
        host: "io:write-points/1",
        canonical: "(poly ((r1 region)) (subr (maxeff (io sys) (read r1)) ((flatarrayof i64 r1) int int int int) int))",
        run: |a| {
            let (start, n, per, stream) = (int(a[1]), int(a[2]), int(a[3]), int(a[4]));
            match (usize::try_from(start), usize::try_from(n), per) {
                (Ok(s), Ok(n), 1 | 2) => {
                    let per = per as usize;
                    let words = kayak_jit::words_at((a[0] & !7) as usize + 8 * s, n.div_ceil(per));
                    crate::world::write_points(&words, n, per, stream).word()
                }
                _ => fail("io:write-points/1: a range or packing out of bounds"),
            }
        },
    },
    Syscall {
        host: "io:read-line-points/1",
        canonical: "(subr (io sys) () int)",
        run: |_| crate::world::read_line_points().word(),
    },
    Syscall {
        host: "io:take-points/1",
        canonical: "(poly ((r1 region)) (subr (maxeff (io sys) (write r1)) ((flatarrayof i64 r1) int int) unit))",
        run: |a| {
            let (start, per) = (int(a[1]), int(a[2]));
            match (usize::try_from(start), per) {
                (Ok(s), 1 | 2) => {
                    let ws = crate::world::taken_points(per as usize);
                    kayak_jit::words_put((a[0] & !7) as usize + 8 * s, &ws);
                    ().word()
                }
                _ => fail("io:take-points/1: a range or packing out of bounds"),
            }
        },
    },
    Syscall {
        host: "io:failure-kind/1",
        canonical: "(subr (io sys) () int)",
        run: |_| crate::world::failure_kind().word(),
    },
    Syscall {
        host: "io:failure-detail/1",
        canonical: "(subr (io sys) () string)",
        run: |_| crate::world::failure_detail().word(),
    },
    // Names for the machine code a runtime places, for profilers (C239;
    // Fixpt's `fixpt-native/src/symbols.rs`): with `KAYAK_PERF_MAP` set,
    // each `start length name` a line of `/tmp/perf-PID.map`, which Linux's
    // `perf report` reads; and where the code KFX's `seal-code` sealed
    // last runs, to name what it placed there.
    Syscall {
        host: "kayak:note-code/1",
        canonical: "(subr (io sys) (int int string) unit)",
        run: |a| {
            crate::world::code_noted(int(a[0]), int(a[1]), &crate::Str::of_word(a[2]).text());
            ().word()
        },
    },
    // The same, with the code's source lines (C246): a flat array of
    // `n` pairs from `start`, each an address and a source position in
    // `file`.
    Syscall {
        host: "kayak:note-code-lines/1",
        canonical: "(poly ((r1 region)) (subr (maxeff (io sys) (read r1)) (int int string string (flatarrayof i64 r1) int) unit))",
        run: |a| match usize::try_from(int(a[5])) {
            Ok(n) => {
                let words = kayak_jit::words_at((a[4] & !7) as usize, 2 * n);
                crate::world::code_lines_noted(
                    int(a[0]),
                    int(a[1]),
                    &crate::Str::of_word(a[2]).text(),
                    &crate::Str::of_word(a[3]).text(),
                    &words,
                );
                ().word()
            }
            Err(_) => fail("kayak:note-code-lines/1: a count out of bounds"),
        },
    },
    // A string's length in UTF-8 bytes (Fixpt 5731f52, C263): pure, its
    // code points' lengths summed (C533: UTF-32, so no longer at hand).
    Syscall {
        host: "kayak:string-utf8-length/1",
        canonical: "(subr pure (string) int)",
        run: |a| {
            (crate::Str::of_word(a[0])
                .chars()
                .map(char::len_utf8)
                .sum::<usize>() as i64)
                .word()
        },
    },
    // The address of the routine of kc's runtime that kc's code names
    // `name` (`kc_show`, ...), as it is called in process (C452, `kc run`:
    // kayak-kcrt-core's, the one copy a built program links too); 0 if
    // there is none. As Fixpt's native code reaches its Rust (the state's
    // `callout`, `pure_call`), through an address it is given, not one of
    // its own.
    Syscall {
        host: "kayak:kc-routine/1",
        canonical: "(subr (io sys) (string) int)",
        run: |a| {
            // kc's code in process allocates in this thread's heap (C538),
            // kayak-rt's roots its collector's (C541: kcrt's own heap).
            crate::obj::space::ready();
            (kayak_kcrt_core::routine(&crate::Str::of_word(a[0]).text()) as i64).word()
        },
    },
    // What the last of those routines that failed in process said, taken:
    // its words, which a built program would say before it ends.
    Syscall {
        host: "kayak:kc-failure/1",
        canonical: "(subr (io sys) () string)",
        run: |_| crate::leak_string(kayak_jit::apart(kayak_kcrt_core::failure_taken)).word(),
    },
    // A transformer's input, for its run in process (C454): its tag, a
    // line, and its use, as a built one's `--apply` reads them.
    Syscall {
        host: "kayak:kc-give/1",
        canonical: "(subr (io sys) (string) unit)",
        run: |a| {
            let given = crate::Str::of_word(a[0]).text();
            kayak_jit::apart(move || kayak_kcrt_core::give(&given));
            ().word()
        },
    },
    // What kc's code wrote in process (C454), taken: each value's line.
    Syscall {
        host: "kayak:kc-output/1",
        canonical: "(subr (io sys) () string)",
        run: |_| crate::leak_string(kayak_jit::apart(kayak_kcrt_core::output_taken)).word(),
    },
    // A run of kc's code in process over (C538): the room of this thread's
    // heap it was lent and did not give back dropped, its cells no roots.
    Syscall {
        host: "kayak:kc-done/1",
        canonical: "(subr (io sys) () unit)",
        run: |_| {
            kayak_jit::apart(kayak_kcrt_core::done);
            ().word()
        },
    },
    // Sealed code freed (C456), named by where it runs (what
    // `kayak:last-sealed/1` gave after its `seal-code`): its block of the
    // code area given back, first fit, as Fixpt's area gives back what
    // nothing reaches; a procedure of it called after, it fails
    // (`native.rs`'s `FREED`), never runs. An address of no code that
    // lives, nothing done.
    Syscall {
        host: "kayak:unseal/1",
        canonical: "(subr (io sys) (int) unit)",
        run: |a| {
            if let Ok(at) = usize::try_from(int(a[0])) {
                kayak_jit::free(at);
            }
            ().word()
        },
    },
    Syscall {
        host: "kayak:last-sealed/1",
        canonical: "(subr (io sys) () int)",
        run: |_| (kayak_jit::last_sealed() as i64).word(),
    },
];

/// What kayak-rt has under `host`: the syscall, if its type is `text`;
/// else its own type, if it has the name at another.
fn find(host: &str, text: &str) -> Result<&'static Syscall, Option<&'static str>> {
    match SYSCALLS.iter().find(|s| s.host == host) {
        Some(s) if s.canonical == text => Ok(s),
        Some(s) => Err(Some(s.canonical)),
        None => Err(None),
    }
}

/// A required syscall's check, as its declaration's definition is made.
pub fn syscall_require(label: Str, host: Str, text: Str) {
    match find(&host.text(), &text.text()) {
        Ok(_) => {}
        Err(None) => fail(&format!("{}: this runtime has none", label.text())),
        Err(Some(theirs)) => fail(&format!(
            "{}: declared {}; this runtime's is {theirs}",
            label.text(),
            text.text()
        )),
    }
}

/// Whether kayak-rt has `host` at the type `text`.
pub fn syscall_available(host: Str, text: Str) -> bool {
    find(&host.text(), &text.text()).is_ok()
}

fn call(label: Str, host: Str, text: Str, args: &[u64]) -> u64 {
    match find(&host.text(), &text.text()) {
        Ok(s) => (s.run)(args),
        Err(_) => fail(&format!("{}: not available on this runtime", label.text())),
    }
}

macro_rules! syscall_n {
    ($name:ident; $($a:ident $x:ident),*) => {
        /// A call of a syscall of as many arguments, given the declaration's
        /// label, host name and type's text.
        #[allow(clippy::too_many_arguments)]
        pub fn $name<$($a: Native,)* R: Native>(label: Str, host: Str, text: Str $(, $x: $a)*) -> R {
            R::of_word(call(label, host, text, &[$($x.word()),*]))
        }
    };
}

syscall_n!(syscall0;);
syscall_n!(syscall1; A a);
syscall_n!(syscall2; A a, B b);
syscall_n!(syscall3; A a, B b, C c);
syscall_n!(syscall4; A a, B b, C c, D d);
syscall_n!(syscall5; A a, B b, C c, D d, E e);
syscall_n!(syscall6; A a, B b, C c, D d, E e, F f);
