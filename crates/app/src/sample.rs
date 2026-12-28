//! For the speed test only (`SAMPLE=1 altiport --pace`): looks a thousand times a second where the drawing thread is between two marks, and counts the calls it was in.
use std::{collections::HashMap, ffi::{CStr, c_void}, sync::{Mutex, atomic::{AtomicU32, Ordering::SeqCst}}};
#[repr(C, align(16))] struct Context([u8; 1232]);
#[repr(C)] struct Symbol { size: u32, kind: u32, reserved: [u64; 2], index: u32, wide: u32, base: u64, flags: u32, value: u64, address: u64, register: u32, scope: u32, tag: u32, len: u32, max: u32, name: [u8; 400] }
type H = *mut c_void;
#[link(name = "kernel32")] unsafe extern "system" { fn GetCurrentThreadId() -> u32; fn OpenThread(a: u32, i: i32, id: u32) -> H; fn SuspendThread(h: H) -> u32; fn ResumeThread(h: H) -> u32; fn CloseHandle(h: H) -> i32; fn GetThreadContext(h: H, c: *mut Context) -> i32; fn GetCurrentProcess() -> H; fn GetModuleHandleExA(f: u32, a: *const c_void, m: *mut H) -> i32; fn GetModuleFileNameA(m: H, s: *mut u8, n: u32) -> u32;
    fn RtlLookupFunctionEntry(pc: u64, base: *mut u64, t: *mut c_void) -> *mut c_void; fn RtlVirtualUnwind(kind: u32, base: u64, pc: u64, f: *mut c_void, c: *mut Context, data: *mut *mut c_void, frame: *mut u64, p: *mut c_void) -> *mut c_void; }
#[link(name = "dbghelp")] unsafe extern "system" { fn SymInitialize(p: H, path: *const i8, all: i32) -> i32; fn SymSetOptions(o: u32) -> u32; fn SymFromAddr(p: H, at: u64, off: *mut u64, s: *mut Symbol) -> i32; }
static WHO: AtomicU32 = AtomicU32::new(0); static SEEN: Mutex<Vec<[u64; 48]>> = Mutex::new(vec![]);
const RSP: usize = 0x98; const RIP: usize = 0xF8;
fn get(c: &Context, at: usize) -> u64 { u64::from_ne_bytes(c.0[at..at + 8].try_into().unwrap()) }
fn put(c: &mut Context, at: usize, v: u64) { c.0[at..at + 8].copy_from_slice(&v.to_ne_bytes()) }
/// The thread that calls this is watched from now on, or no longer.
pub fn here(on: bool) { WHO.store(if on { unsafe { GetCurrentThreadId() } } else { 0 }, SeqCst) }
pub fn on() -> bool { static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); *ON.get_or_init(|| std::env::var_os("SAMPLE").is_some()) }
pub fn start() { if on() { std::thread::spawn(|| { SEEN.lock().unwrap().reserve(60_000); loop { std::thread::sleep(std::time::Duration::from_micros(500)); let id = WHO.load(SeqCst); if id != 0 && let Some(s) = unsafe { look(id) } { let mut all = SEEN.lock().unwrap(); if all.len() < 60_000 { all.push(s) } } } }); } }
/// Nothing in here may ask for memory while the other thread stands still: it may hold the lock.
unsafe fn look(id: u32) -> Option<[u64; 48]> { unsafe {
    let h = OpenThread(0x2 | 0x8 | 0x40, 0, id); if h.is_null() { return None } let mut c = Context([0; 1232]); c.0[0x30..0x34].copy_from_slice(&0x0010_000Bu32.to_ne_bytes()); let mut out = [0; 48]; let mut n = 0;
    if SuspendThread(h) != u32::MAX { if WHO.load(SeqCst) == id && GetThreadContext(h, &mut c) != 0 { while n < 48 { let pc = get(&c, RIP); if pc == 0 { break } out[n] = pc; n += 1; let mut base = 0; let f = RtlLookupFunctionEntry(pc, &mut base, std::ptr::null_mut());
        if f.is_null() { let sp = get(&c, RSP); if sp == 0 { break } put(&mut c, RIP, *(sp as *const u64)); put(&mut c, RSP, sp + 8) } else { let (mut d, mut e) = (std::ptr::null_mut(), 0); RtlVirtualUnwind(0, base, pc, f, &mut c, &mut d, &mut e, std::ptr::null_mut()); } } } ResumeThread(h); }
    CloseHandle(h); (n > 0).then_some(out)
} }
pub fn forget() { SEEN.lock().unwrap().clear() }
pub fn tell() { if !on() { return } unsafe {
    let all = std::mem::take(&mut *SEEN.lock().unwrap()); let me = GetCurrentProcess(); SymSetOptions(0x2 | 0x4); SymInitialize(me, std::ptr::null(), 1); let mut names: HashMap<u64, String> = HashMap::new(); let (mut within, mut top): (HashMap<String, usize>, HashMap<String, usize>) = default_pair();
    for s in &all { let mut had: Vec<String> = vec![]; for (k, &a) in s.iter().take_while(|a| **a != 0).enumerate() {
        let n = names.entry(a).or_insert_with(|| { let mut y: Symbol = std::mem::zeroed(); y.size = 88; y.max = 399; let mut off = 0; let mut m = std::ptr::null_mut(); let mut f = [0u8; 260]; GetModuleHandleExA(4 | 2, a as *const c_void, &mut m); let l = GetModuleFileNameA(m, f.as_mut_ptr(), 259) as usize; let module = String::from_utf8_lossy(&f[..l]).rsplit('\\').next().unwrap_or("").to_string(); if SymFromAddr(me, a, &mut off, &mut y) != 0 && (module.contains("altiport") || off < 4096) { format!("{module}!{}", CStr::from_ptr(y.name.as_ptr().cast()).to_string_lossy()) } else { module } }).clone();
        if k == 0 { *top.entry(n.clone()).or_default() += 1 } if !had.contains(&n) { had.push(n) } } for n in had { *within.entry(n).or_default() += 1 } }
    println!("SAMPLE {} looks", all.len()); for (what, m, many) in [("in", within, 60), ("at", top, 20)] { let mut v: Vec<_> = m.into_iter().collect(); v.sort_by_key(|x| std::cmp::Reverse(x.1)); for (n, c) in v.into_iter().take(many) { println!("SAMPLE {what} {:5.1} %  {}", c as f64 * 100.0 / all.len().max(1) as f64, &n[..n.len().min(190)]) } }
} }
fn default_pair() -> (HashMap<String, usize>, HashMap<String, usize>) { (HashMap::new(), HashMap::new()) }
