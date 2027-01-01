//! What the standard library does not offer: a clock that also counts sleep, the name of this
//! start of the computer, the local hour, a lock on a file, and a polite end.
use std::ffi::{c_char, c_int, c_long, c_short, c_uint, c_void};
use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[repr(C)]
struct Seconds {
    whole: i64,
    billionths: c_long,
}
/// The same on macOS and on 64-bit Linux.
#[repr(C)]
struct Calendar {
    second: c_int,
    minute: c_int,
    hour: c_int,
    day: c_int,
    month: c_int,
    year: c_int,
    week_day: c_int,
    year_day: c_int,
    summer: c_int,
    offset: c_long,
    zone: *const c_char,
}
#[repr(C)]
struct Waiting {
    file: c_int,
    wanted: c_short,
    came: c_short,
}
#[cfg(target_os = "macos")]
type Count = c_uint;
#[cfg(target_os = "linux")]
type Count = std::ffi::c_ulong;
unsafe extern "C" {
    fn poll(files: *mut Waiting, count: Count, milliseconds: c_int) -> c_int;
    fn clock_gettime(clock: c_int, out: *mut Seconds) -> c_int;
    fn localtime_r(time: *const i64, out: *mut Calendar) -> *mut Calendar;
    fn mktime(from: *mut Calendar) -> i64;
    fn flock(file: c_int, how: c_int) -> c_int;
    fn signal(number: c_int, handler: *const c_void) -> *const c_void;
    fn kill(process: c_int, signal: c_int) -> c_int;
    fn waitid(what: c_int, number: c_uint, out: *mut c_void, how: c_int) -> c_int;
    fn sigaction(number: c_int, new: *const c_void, old: *mut c_void) -> c_int;
}

#[cfg(target_os = "macos")]
mod clocks {
    pub const WITH_SLEEP: i32 = 4;
    pub const AWAKE: i32 = 8;
}
#[cfg(target_os = "linux")]
mod clocks {
    pub const WITH_SLEEP: i32 = 7;
    pub const AWAKE: i32 = 1;
}
fn milliseconds(clock: c_int) -> i64 {
    let mut now = Seconds { whole: 0, billionths: 0 };
    // SAFETY: the clock exists on this system, and `now` is ours.
    unsafe { clock_gettime(clock, &mut now) };
    now.whole * 1000 + i64::from(now.billionths) / 1_000_000
}
/// Thousandths of a second since some moment before. Nobody can set this clock, and it goes on
/// while the computer sleeps. It begins again when the computer starts.
pub fn steady() -> i64 {
    milliseconds(clocks::WITH_SLEEP)
}
/// The same, but it stands still while the computer sleeps.
pub fn awake() -> i64 {
    milliseconds(clocks::AWAKE)
}

/// A name for this start of the computer. As long as it stays the same, `steady` goes on.
#[cfg(target_os = "macos")]
pub fn boot() -> String {
    unsafe extern "C" {
        fn sysctlbyname(name: *const c_char, out: *mut c_void, size: *mut usize, new: *const c_void, length: usize) -> c_int;
    }
    let (mut text, mut size) = ([0u8; 64], 64usize);
    // SAFETY: the name ends with a zero, and no more than `size` bytes are written into `text`.
    let code = unsafe { sysctlbyname(c"kern.bootsessionuuid".as_ptr(), text.as_mut_ptr().cast(), &mut size, std::ptr::null(), 0) };
    let name = std::ffi::CStr::from_bytes_until_nul(&text).ok().and_then(|t| t.to_str().ok());
    name.filter(|n| code == 0 && !n.is_empty()).unwrap_or("unknown").into()
}
#[cfg(target_os = "linux")]
pub fn boot() -> String {
    std::fs::read_to_string("/proc/sys/kernel/random/boot_id").map_or_else(|_| "unknown".into(), |t| t.trim().into())
}

/// Seconds since 1970 as the clock on this wall shows them: `2026-12-30T10:00:00+01:00`.
/// The zone is the one of the computer, or the one in the setting `TZ`.
pub fn local(seconds: i64) -> String {
    // SAFETY: all zeros is a valid calendar, and it is ours.
    let mut c: Calendar = unsafe { std::mem::zeroed() };
    // SAFETY: both addresses are ours. No answer means a year that does not fit into the calendar.
    if unsafe { localtime_r(&seconds, &mut c) }.is_null() {
        return format!("{seconds} seconds after 1970");
    }
    let (sign, off) = if c.offset < 0 { ('-', -c.offset) } else { ('+', c.offset) };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{sign}{:02}:{:02}",
        c.year + 1900, c.month + 1, c.day, c.hour, c.minute, c.second, off / 3600, off / 60 % 60)
}

/// All moments, in seconds since 1970, at which the clock on this wall shows this: year, month, day,
/// hour, minute, second. Mostly one. Two when summer ends in this hour, none when it begins in it.
pub fn moments([year, month, day, hour, minute, second]: [i32; 6]) -> Vec<i64> {
    let mut found = vec![];
    for summer in [0, 1] {
        // SAFETY: all zeros is a valid calendar, and it is ours.
        let mut c: Calendar = unsafe { std::mem::zeroed() };
        (c.year, c.month, c.day, c.hour, c.minute, c.second, c.summer) = (year - 1900, month - 1, day, hour, minute, second, summer);
        // SAFETY: the calendar is ours, and it may be changed.
        let seconds = unsafe { mktime(&mut c) };
        let shows = format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}");
        // With the wrong half of the year it is another hour. Then the clock shows something else.
        if !found.contains(&seconds) && local(seconds).starts_with(&shows) {
            found.push(seconds);
        }
    }
    found.sort();
    found
}

/// Nobody else may use this file as long as it is open here. The lock ends with the program,
/// however it ends. `false`: somebody else has it.
pub fn lock(file: &File) -> bool {
    // SAFETY: a plain system call with an open file. 2: only one, 4: do not wait.
    unsafe { flock(file.as_raw_fd(), 2 | 4) == 0 }
}
/// Have it together with others who do the same. `false`: somebody has it for himself.
pub fn share(file: &File) -> bool {
    // SAFETY: a plain system call with an open file. 1: together with others, 4: do not wait.
    unsafe { flock(file.as_raw_fd(), 1 | 4) == 0 }
}
/// Give the lock back. To close the file is not enough: a script that is just being started has a copy of all our
/// open files for a moment, and the lock lives as long as one of the copies.
pub fn unlock(file: &File) {
    // SAFETY: a plain system call with an open file. Without a lock nothing happens.
    unsafe { flock(file.as_raw_fd(), 8) };
}

/// Is there something to read, or is it over? `false`: not until now.
pub fn has_something(file: &impl AsRawFd, wait: Duration) -> bool {
    let mut one = Waiting { file: file.as_raw_fd(), wanted: 1, came: 0 };
    // At least a thousandth of a second, so nobody who asks in a circle keeps the computer busy.
    let wait = c_int::try_from(wait.as_millis().max(1)).unwrap_or(c_int::MAX);
    // SAFETY: a plain system call with one open file, and `one` is ours.
    unsafe { poll(&mut one, 1, wait) > 0 }
}

/// The disk and the number of a file on it. Another file at the same place has another number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FileId(u64, u64);
impl FileId {
    pub fn of(about: &std::fs::Metadata) -> Self {
        Self(about.dev(), about.ino())
    }
}
pub fn file_at(path: &Path) -> Option<FileId> {
    std::fs::metadata(path).map(|m| FileId::of(&m)).ok()
}
/// Is this open file still the one that lies there? Whoever writes into a deleted one writes for nobody.
pub fn is_at(file: &std::fs::File, path: &Path) -> bool {
    file.metadata().is_ok_and(|m| file_at(path) == Some(FileId::of(&m)))
}

static ASKED_TO_STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn note(_: c_int) {
    ASKED_TO_STOP.store(true, Ordering::Relaxed);
}
/// From now on a wish to end (Ctrl-C, the service manager, a closed terminal) is only noted, so the loop can say goodbye.
/// Whoever started us may have switched one of them off, as `nohup` does for the closed terminal. Then it stays off.
pub fn listen_for_the_end() -> &'static AtomicBool {
    let off = std::ptr::without_provenance(1);
    for number in [1, 2, 15] {
        // SAFETY: the handler only stores a flag, and that is allowed at any moment.
        let before = unsafe { signal(number, note as extern "C" fn(c_int) as *const c_void) };
        if before == off {
            // SAFETY: a plain system call with the value that the system itself gave us.
            unsafe { signal(number, off) };
        }
    }
    &ASKED_TO_STOP
}

/// The number of the signal "one of your children has ended".
const CHILD: c_int = if cfg!(target_os = "macos") { 20 } else { 17 };
/// Would this program hear that a child of its own has ended? Not when that signal is ignored: then the system forgets each child at
/// once, nobody learns how it ended, and its number can soon belong to somebody else.
pub fn hears_its_children() -> bool {
    let mut now = [0u64; 24];
    // SAFETY: nothing is changed, and the answer has at most 152 bytes, which are ours.
    unsafe { sigaction(CHILD, std::ptr::null(), now.as_mut_ptr().cast()) };
    // The handler comes first, and 1 stands for "ignore it". The other way to say the same is one of the flags.
    let (flags, forgets) = if cfg!(target_os = "macos") { ((now[1] >> 32) as c_int, 0x20) } else { (now[17] as c_int, 2) };
    now[0] != 1 && flags & forgets == 0
}
/// Whoever started us may have switched that signal off. A program of its own calls this once at its start. It is not done behind
/// the back of an app that uses this library: maybe it wants it that way.
pub fn hear_the_children() {
    if !hears_its_children() {
        // SAFETY: a plain system call. 0: as it is usual.
        unsafe { signal(CHILD, std::ptr::null()) };
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OneChild {
    Runs,
    /// Its number stays its own until somebody waits for it.
    HasEnded,
    /// Somebody else in this program waited for it. Its number can belong to anybody now.
    NotOurs,
}
/// How is it with this child? The question alone changes nothing.
pub fn child(number: u32) -> OneChild {
    // 4: tell me when it ended, 1: do not wait. The last one: leave it as it is.
    let how = 4 | 1 | if cfg!(target_os = "macos") { 0x20 } else { 0x0100_0000 };
    let mut about = [0u64; 16];
    // SAFETY: the answer has at most 128 bytes, and they are ours. 1: this one child.
    let code = unsafe { waitid(1, number, about.as_mut_ptr().cast(), how) };
    // The answer stays empty as long as it runs.
    if code != 0 { OneChild::NotOurs } else if about[0] != 0 { OneChild::HasEnded } else { OneChild::Runs }
}
/// End a process and everything it started, as long as that stayed in its group.
pub fn end_group(leader: u32) {
    // SAFETY: a plain system call. The caller started the leader in a group of its own and has not yet
    // waited for it, so nobody else can have this number. With nobody left there is nothing to end.
    unsafe { kill(-(leader as c_int), 9) };
}

/// Only for the checks: what another part of a program can do.
#[cfg(test)]
pub fn ignore_the_children() {
    // SAFETY: a plain system call. 1: ignore it.
    unsafe { signal(CHILD, std::ptr::without_provenance(1)) };
}
#[cfg(test)]
pub fn wait_for(child: u32) {
    let mut about = [0u64; 16];
    // SAFETY: the answer has at most 128 bytes, and they are ours. 1: this one child, 4: until it has ended.
    unsafe { waitid(1, child, about.as_mut_ptr().cast(), 4) };
}

/// Only for measuring: the work of all our threads until now, in millionths of a second, and the most memory that
/// we ever had, in bytes.
#[cfg(all(test, target_os = "macos"))]
pub fn used() -> (i64, i64) {
    unsafe extern "C" {
        fn getrusage(who: c_int, out: *mut i64) -> c_int;
    }
    let mut all = [0i64; 18];
    // SAFETY: the answer has 144 bytes, and they are ours. 0: this program.
    unsafe { getrusage(0, all.as_mut_ptr()) };
    let time = |n: usize| all[n] * 1_000_000 + i64::from(all[n + 1] as i32);
    (time(0) + time(2), all[4])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;
    use std::time::Duration;

    #[test]
    fn both_clocks_go_forward_and_sleep_counts_only_in_one() {
        let (a, b) = (steady(), awake());
        std::thread::sleep(Duration::from_millis(30));
        assert!((30..1000).contains(&(steady() - a)) && (30..1000).contains(&(awake() - b)));
        assert!(a >= b - 1, "the clock with the sleep cannot be behind the one without");
    }

    #[test]
    fn this_start_of_the_computer_has_one_name() {
        assert_eq!(boot(), boot());
        assert!(boot().len() > 20, "{}", boot());
    }

    #[test]
    fn the_local_hour_carries_its_zone() {
        let text = local(1_798_621_200);
        assert_eq!(text.len(), 25);
        assert!(text.starts_with("2026-12-30T") || text.starts_with("2026-12-31T"), "{text}");
    }

    #[test]
    fn only_one_may_hold_a_file() {
        let folder = Scratch::new("lock");
        let open = || File::options().create(true).truncate(false).write(true).open(folder.path("x")).unwrap();
        let (one, two) = (open(), open());
        assert!(lock(&one) && lock(&one));
        assert!(!lock(&two));
        drop(one);
        assert!(lock(&two));
    }
}
