//! When the program is stopped by the processor (a bad address, a stack that ran over), Rust says nothing about where. This writes the last calls to `data/last-crash.txt`.
use std::{ffi::{CStr, c_void}, io::Write};
#[repr(C)] struct Record { code: u32, flags: u32, next: *mut Record, address: *mut c_void, count: u32, info: [usize; 15] }
#[repr(C)] struct Pointers { record: *mut Record, context: *mut c_void }
#[repr(C)] struct Symbol { size: u32, kind: u32, reserved: [u64; 2], index: u32, wide: u32, base: u64, flags: u32, value: u64, address: u64, register: u32, scope: u32, tag: u32, len: u32, max: u32, name: [u8; 400] }
#[repr(C)] struct Line { size: u32, key: *mut c_void, number: u32, file: *const i8, address: u64 }
#[link(name = "kernel32")] unsafe extern "system" { fn AddVectoredExceptionHandler(first: u32, f: unsafe extern "system" fn(*mut Pointers) -> i32) -> *mut c_void; fn SetThreadStackGuarantee(n: *mut u32) -> i32; fn RtlCaptureStackBackTrace(skip: u32, n: u32, to: *mut *mut c_void, hash: *mut u32) -> u16; fn GetCurrentProcess() -> *mut c_void; }
#[link(name = "dbghelp")] unsafe extern "system" { fn SymInitialize(p: *mut c_void, path: *const i8, all: i32) -> i32; fn SymFromAddr(p: *mut c_void, at: u64, off: *mut u64, s: *mut Symbol) -> i32; fn SymGetLineFromAddr64(p: *mut c_void, at: u64, off: *mut u32, l: *mut Line) -> i32; }
static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

unsafe extern "system" fn fell(p: *mut Pointers) -> i32 { unsafe {
    let r = &*(*p).record; if !matches!(r.code, 0xC000_0005 | 0xC000_00FD | 0xC000_001D | 0xC000_0374) || DONE.swap(true, std::sync::atomic::Ordering::SeqCst) { return 0 }
    let mut at = [std::ptr::null_mut(); 160]; let n = RtlCaptureStackBackTrace(0, at.len() as u32, at.as_mut_ptr(), std::ptr::null_mut()) as usize; let Ok(mut f) = std::fs::File::create(common::sim::root().join("data/last-crash.txt")) else { return 0 };
    let _ = writeln!(f, "stopped by the processor: {:#x} at {:?}, thread {:?}", r.code, r.address, std::thread::current().name()); let me = GetCurrentProcess(); SymInitialize(me, std::ptr::null(), 1);
    for a in std::iter::once(r.address).chain(at[..n].iter().copied()) {
        let mut s: Symbol = std::mem::zeroed(); s.size = 88; s.max = 399; let mut off = 0; let named = SymFromAddr(me, a as u64, &mut off, &mut s) != 0; let mut l: Line = std::mem::zeroed(); l.size = size_of::<Line>() as u32; let mut o = 0; let lined = SymGetLineFromAddr64(me, a as u64, &mut o, &mut l) != 0;
        let _ = writeln!(f, "{a:?} {} {}", if named { CStr::from_ptr(s.name.as_ptr().cast()).to_string_lossy().into_owned() } else { "?".into() }, if lined { format!("{}:{}", CStr::from_ptr(l.file).to_string_lossy(), l.number) } else { String::new() });
    } 0
} }
/// Keeps some of the first thread's stack back, so that there is room to write when the rest is used up.
pub fn watch() { unsafe { let mut n = 256 * 1024; SetThreadStackGuarantee(&mut n); AddVectoredExceptionHandler(1, fell); } }
