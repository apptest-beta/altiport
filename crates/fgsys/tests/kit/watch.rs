/// Says where the program was when it touched memory it must not touch or ran out of stack. A second thread, which has room, looks the names up.
#[cfg(windows)] pub fn watch() {
    use std::{ffi::c_void, sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst}};
    #[repr(C)] struct Record { code: u32, flags: u32, next: *const Record, at: *const u8, count: u32, info: [usize; 15] }
    #[repr(C)] struct Symbol { size: u32, kind: u32, rest: [u64; 2], index: u32, length: u32, base: u64, flags: u32, value: u64, address: u64, register: u32, scope: u32, tag: u32, name_len: u32, max_name: u32, name: [u8; 400] }
    #[repr(C)] struct Line { size: u32, key: *mut c_void, number: u32, file: *const i8, address: u64 }
    #[link(name = "dbghelp")] unsafe extern "system" { fn SymInitialize(p: *mut c_void, path: *const u8, all: i32) -> i32; fn SymSetOptions(o: u32) -> u32; fn SymFromAddr(p: *mut c_void, a: u64, off: *mut u64, s: *mut Symbol) -> i32; fn SymGetLineFromAddr64(p: *mut c_void, a: u64, off: *mut u32, l: *mut Line) -> i32; }
    unsafe extern "system" { fn AddVectoredExceptionHandler(first: u32, f: unsafe extern "system" fn(*const *const Record) -> i32) -> *mut c_void; fn RtlCaptureStackBackTrace(skip: u32, n: u32, to: *mut *const u8, hash: *mut u32) -> u16; fn GetCurrentThreadStackLimits(lo: *mut usize, hi: *mut usize); fn GetCurrentProcessorNumber() -> u32; fn GetCurrentProcess() -> *mut c_void; fn SetThreadStackGuarantee(n: *mut u32) -> i32; }
    const N: usize = 400; static CODE: AtomicU32 = AtomicU32::new(0); static AT: [AtomicUsize; N] = [const { AtomicUsize::new(0) }; N]; static COUNT: AtomicUsize = AtomicUsize::new(0); static INFO: AtomicUsize = AtomicUsize::new(0); static REGS: [AtomicUsize; 17] = [const { AtomicUsize::new(0) }; 17]; static DEEP: [AtomicUsize; 600] = [const { AtomicUsize::new(0) }; 600]; static CORE: AtomicU32 = AtomicU32::new(0); static ONCE: std::sync::Once = std::sync::Once::new();
    unsafe extern "system" fn told(p: *const *const Record) -> i32 {
        let r = unsafe { &**p }; let ctx = unsafe { *(p as *const *const u8).add(1) }; if !matches!(r.code, 0xC000_0005 | 0xC000_00FD) { return 0 }
        let n = unsafe { RtlCaptureStackBackTrace(0, N as u32, AT.as_ptr() as *mut *const u8, std::ptr::null_mut()) }; COUNT.store(n as usize, SeqCst); INFO.store(r.info[1], SeqCst);
        // Registers from rax to rip stand at 0x78 in the saved state; what lies on the stack above rsp tells who called.
        for i in 0..17 { REGS[i].store(unsafe { *(ctx.add(0x78 + 8 * i) as *const usize) }, SeqCst) } CORE.store(unsafe { GetCurrentProcessorNumber() }, SeqCst);
        if r.code == 0xC000_0005 { let sp = REGS[4].load(SeqCst) & !7; let (mut lo, mut hi) = (0usize, 0usize); unsafe { GetCurrentThreadStackLimits(&mut lo, &mut hi) }; if sp > lo { for i in 0..600 { let a = sp - 256 + 8 * i; if a >= hi { break } DEEP[i].store(unsafe { *(a as *const usize) }, SeqCst) } } } CODE.store(r.code, SeqCst); loop { std::hint::spin_loop() }
    }
    let mut room = 65_536; unsafe { SetThreadStackGuarantee(&mut room) };
    ONCE.call_once(|| {
        std::thread::spawn(|| { while CODE.load(SeqCst) == 0 { std::thread::sleep(std::time::Duration::from_millis(5)) } unsafe {
            let p = GetCurrentProcess(); SymSetOptions(0x10 | 0x2); let home = format!("{}\0", std::env::current_exe().unwrap().parent().unwrap().display()); SymInitialize(p, home.as_ptr(), 1);
            eprintln!("CORE {}", CORE.load(SeqCst)); for (n, r) in ["rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15", "rip"].iter().zip(&REGS) { eprint!("{n}={:x} ", r.load(SeqCst)) } eprintln!();
            for (i, d) in DEEP.iter().enumerate() { let a = d.load(SeqCst) as u64; let mut s: Symbol = std::mem::zeroed(); s.size = 88; s.max_name = 399; let mut off = 0; let named = a > 0x7ff0_0000_0000 && SymFromAddr(p, a, &mut off, &mut s) != 0; if named || i < 64 { eprintln!("  [{:+}] {a:x} {}", i as i64 * 8 - 256, if named { String::from_utf8_lossy(&s.name[..(s.name_len as usize).min(399)]).into_owned() } else { String::new() }) } } eprintln!("CRASH {:#x}, address {:#x}, {} frames", CODE.load(SeqCst), INFO.load(SeqCst), COUNT.load(SeqCst));
            for a in &AT[..COUNT.load(SeqCst).min(N)] { let a = a.load(SeqCst) as u64; let mut s: Symbol = std::mem::zeroed(); s.size = 88; s.max_name = 399; let mut off = 0; let named = SymFromAddr(p, a, &mut off, &mut s) != 0; let mut l = Line { size: 40, key: std::ptr::null_mut(), number: 0, file: std::ptr::null(), address: 0 }; let mut o = 0; let lined = SymGetLineFromAddr64(p, a, &mut o, &mut l) != 0;
                eprintln!("  {} {}", if named { String::from_utf8_lossy(&s.name[..(s.name_len as usize).min(399)]).into_owned() } else { format!("{a:#x}") }, if lined { format!("{}:{}", std::ffi::CStr::from_ptr(l.file as *const _).to_string_lossy().rsplit('\\').next().unwrap(), l.number) } else { String::new() }) }
            std::process::exit(139) } });
        unsafe { AddVectoredExceptionHandler(1, told); }
    });
}
#[cfg(not(windows))] pub fn watch() {}
