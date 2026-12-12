//! Names the faulting code when title code crashes.
//!
//! A vectored handler sees every exception first, so it only prints the
//! kinds that end a process (access violations and the like, and
//! breakpoints: titles assert with `int3`, fatal without a debugger) as
//! first-chance, since a handler may still take them (ntdll's loader does
//! with its own probes). What nobody handles, of any kind (an uncaught C++
//! exception too), is reported from the unhandled-exception filter
//! (`report_unhandled`, which the runtime calls ahead of the title's own)
//! and appended to the crash log, with the title's last debug output, which
//! often states the reason. Panics of ours go to the crash log too.

use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{
    EXCEPTION_ACCESS_VIOLATION, EXCEPTION_BREAKPOINT, EXCEPTION_ILLEGAL_INSTRUCTION,
    EXCEPTION_INT_DIVIDE_BY_ZERO, EXCEPTION_PRIV_INSTRUCTION, EXCEPTION_STACK_OVERFLOW, HMODULE,
};

use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, CONTEXT, EXCEPTION_POINTERS, M128A, RtlLookupFunctionEntry,
    RtlVirtualUnwind, SetUnhandledExceptionFilter, UNW_FLAG_NHANDLER,
};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW,
};
use windows_sys::Win32::System::Threading::GetCurrentThreadStackLimits;

const EXCEPTION_CONTINUE_SEARCH: i32 = 0;
/// Frames listed per report.
pub(crate) const MAX_FRAMES: usize = 40;

/// The file crash reports are appended to, besides being printed.
static LOG: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Also appends every unhandled-exception report and panic to `file`, so a
/// crash can be read after the console is gone.
pub fn log_crashes_to(file: std::path::PathBuf) {
    if LOG.set(file).is_ok() {
        let print = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            print(info);
            append_to_log(&format!(
                "larp: panic on thread {:?}: {info}\n{}",
                std::thread::current().name().unwrap_or("?"),
                title_output()
            ));
        }));
    }
}

/// Appends a failure that is not an exception (the host GPU's) to the crash
/// log, with the title's last debug output, and prints it.
pub fn log_crash(text: &str) {
    let text = format!("{text}
{}", title_output());
    eprint!("{text}");
    append_to_log(&text);
}

fn append_to_log(text: &str) {
    use std::io::Write;
    let Some(file) = LOG.get() else { return };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let opened = std::fs::OpenOptions::new().create(true).append(true).open(file);
    if let Ok(mut f) = opened {
        let _ = write!(f, "unix time {now}, process {}\n{text}\n", std::process::id());
    }
}

/// The title's last lines of debug output, kept for crash reports.
static SAID: std::sync::Mutex<std::collections::VecDeque<String>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());
const SAID_LINES: usize = 8;

/// Keeps a line of the title's debug output for the next crash report.
pub fn note_title_output(line: &str) {
    if line.is_empty() {
        return;
    }
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if said.len() == SAID_LINES {
        said.pop_front();
    }
    said.push_back(line.to_owned());
}

/// The kept lines, one per report line; nothing if another thread holds
/// them (it may be the one that faulted).
fn title_output() -> String {
    let Ok(said) = SAID.try_lock() else {
        return String::new();
    };
    said.iter().map(|l| format!("  title said: {l}\n")).collect()
}

/// Installs the handlers; call once before running title code.
pub fn report_crashes() {
    unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
        // SAFETY: the system passes the exception being dispatched.
        unsafe { report_unhandled(info) };
        EXCEPTION_CONTINUE_SEARCH
    }
    // SAFETY: registers handlers that only read the exception they are
    // given; the title's own filter, once it sets one, takes the place of
    // ours and calls `report_unhandled` first.
    unsafe {
        AddVectoredExceptionHandler(0, Some(handler));
        SetUnhandledExceptionFilter(Some(filter));
    }
    #[cfg(feature = "diagnostics")]
    crate::tls_watch::install();
}

/// What the vectored handler reports as it happens.
const FATAL: [i32; 6] = [
    EXCEPTION_ACCESS_VIOLATION,
    EXCEPTION_ILLEGAL_INSTRUCTION,
    EXCEPTION_PRIV_INSTRUCTION,
    EXCEPTION_INT_DIVIDE_BY_ZERO,
    EXCEPTION_STACK_OVERFLOW,
    EXCEPTION_BREAKPOINT,
];

/// Console CPUs are Zen 2: titles use AMD-only instructions Intel CPUs
/// lack. Does their job instead: `clzero` (`0f 01 fc`) zeroes the 64-byte
/// line at `rax`; `monitorx`/`mwaitx` (`0f 01 fa`/`fb`) are wait hints, so
/// a spin loop around them works with mwaitx as a yield.
unsafe fn emulate_amd_only(info: *mut EXCEPTION_POINTERS) -> bool {
    // SAFETY: the system passes valid exception pointers; the faulting
    // instruction's bytes are readable, as the CPU just fetched them.
    unsafe {
        let record = &*(*info).ExceptionRecord;
        let context = &mut *(*info).ContextRecord;
        if record.ExceptionCode != EXCEPTION_ILLEGAL_INSTRUCTION {
            return false;
        }
        let code = context.Rip as *const u8;
        // Only bytes inside the faulting instruction's page are read: the next page may
        // not be mapped. (An instruction that runs on into a mapped one is
        // `console_insn::emulate`'s, which the handler asks first.)
        let room = 0x1000 - (context.Rip as usize & 0xfff);
        let mut bytes = [0u8; 32];
        let n = room.min(bytes.len());
        std::ptr::copy_nonoverlapping(code, bytes.as_mut_ptr(), n);
        match bytes.get(..n.min(3)).unwrap_or(&[]) {
            [0x0f, 0x01, 0xfc] => ((context.Rax & !63) as *mut u8).write_bytes(0, 64),
            [0x0f, 0x01, 0xfa] => {}
            [0x0f, 0x01, 0xfb] => std::thread::yield_now(),
            _ => {
                if let Some(pass) = clwb_loop(&bytes[..n]) {
                    // A whole write-back loop in one exception (see `clwb_loop`).
                    let limit = *gpr(context, pass.limit);
                    let base = gpr(context, pass.base);
                    *base = if *base <= limit {
                        base.wrapping_add(((limit - *base) / 64 + 1) * 64)
                    } else {
                        base.wrapping_add(64)
                    };
                    let flags = cmp_flags(*base, limit);
                    context.EFlags = context.EFlags & !CMP_FLAGS | flags;
                    context.Rip += pass.len as u64;
                    return true;
                }
                if n >= 15
                    && let Some(len) = clwb_len(bytes[..15].try_into().unwrap_or([0; 15]))
                {
                    // A write-back hint: the PC's memory is coherent, so it has nothing to do.
                    context.Rip += len as u64;
                    return true;
                }
                let Some(len) = sse4a(&bytes[..n], &mut context.Anonymous.FltSave.XmmRegisters) else {
                    return false;
                };
                context.Rip += len as u64;
                return true;
            }
        }
        context.Rip += 3;
    }
    true
}

/// `clwb m8` (`66 [rex] 0f ae /6`, a memory operand), which Intel CPUs before
/// Ice Lake lack: its length, or `None` for any other instruction.
fn clwb_len(code: [u8; 15]) -> Option<usize> {
    let at = if code[1] & 0xf0 == 0x40 { 2 } else { 1 };
    if code[0] != 0x66 || code[at] != 0x0f || code[at + 1] != 0xae {
        return None;
    }
    let modrm = code[at + 2];
    let (mode, rm) = (modrm >> 6, modrm & 7);
    if mode == 3 || (modrm >> 3) & 7 != 6 {
        return None;
    }
    let mut len = at + 3;
    let mut base = rm;
    if rm == 4 {
        base = code[len] & 7;
        len += 1;
    }
    len += match mode {
        0 if rm == 5 || (rm == 4 && base == 5) => 4,
        1 => 1,
        2 => 4,
        _ => 0,
    };
    Some(len)
}

/// A `clwb` write-back loop as the title's compilers build it, one cache line a
/// pass (`base` and `limit` any registers):
///
/// ```text
/// top: clwb [base]
///      add  base, 0x40
///      cmp  base, limit
///      jbe  top
/// ```
///
/// An exception costs about a microsecond and the title writes back whole
/// buffers this way while it loads, so the loop is done in one: `clwb` has
/// nothing to do on the PC, `base` ends past `limit` as the last pass leaves it.
struct ClwbLoop {
    base: u8,
    limit: u8,
    /// Bytes from `clwb` to the instruction after `jbe`.
    len: usize,
}

fn clwb_loop(code: &[u8]) -> Option<ClwbLoop> {
    // clwb [base]: 66 [40|41] 0f ae, ModRM mod 00, reg 6, no SIB or displacement.
    let (rex, at) = match code.get(1)? {
        0x40 | 0x41 => (code[1], 2),
        _ => (0, 1),
    };
    if *code.first()? != 0x66 || code.get(at..at + 2)? != [0x0f, 0xae] {
        return None;
    }
    let modrm = *code.get(at + 2)?;
    let rm = modrm & 7;
    if modrm >> 6 != 0 || (modrm >> 3) & 7 != 6 || rm == 4 || rm == 5 {
        return None;
    }
    let base = rm | (rex & 1) << 3;
    // add base, 0x40: REX.W(+B) 83 /0 ib.
    let add = at + 3;
    if *code.get(add..add + 4)? != [0x48 | base >> 3, 0x83, 0xc0 | (base & 7), 0x40] {
        return None;
    }
    // cmp base, limit: REX.W 39 /r with base in r/m.
    let cmp = add + 4;
    let &[cmp_rex @ 0x48..=0x4f, 0x39, cmp_modrm] = code.get(cmp..cmp + 3)? else {
        return None;
    };
    if cmp_modrm >> 6 != 3 || (cmp_modrm & 7 | (cmp_rex & 1) << 3) != base {
        return None;
    }
    let limit = (cmp_modrm >> 3) & 7 | (cmp_rex & 4) << 1;
    // jbe top.
    let jump = cmp + 3;
    let len = jump + 2;
    if *code.get(jump)? != 0x76 || i64::from(*code.get(jump + 1)? as i8) != -(len as i64) {
        return None;
    }
    (limit != base).then_some(ClwbLoop { base, limit, len })
}

/// The general register numbered `n` as instructions encode it.
fn gpr(context: &mut CONTEXT, n: u8) -> &mut u64 {
    match n & 15 {
        0 => &mut context.Rax,
        1 => &mut context.Rcx,
        2 => &mut context.Rdx,
        3 => &mut context.Rbx,
        4 => &mut context.Rsp,
        5 => &mut context.Rbp,
        6 => &mut context.Rsi,
        7 => &mut context.Rdi,
        8 => &mut context.R8,
        9 => &mut context.R9,
        10 => &mut context.R10,
        11 => &mut context.R11,
        12 => &mut context.R12,
        13 => &mut context.R13,
        14 => &mut context.R14,
        _ => &mut context.R15,
    }
}

/// The status flags `cmp a, b` leaves (CF, PF, AF, ZF, SF, OF) as `EFLAGS` bits.
fn cmp_flags(a: u64, b: u64) -> u32 {
    let r = a.wrapping_sub(b);
    u32::from(a < b)
        | u32::from((r as u8).count_ones().is_multiple_of(2)) << 2
        | (((a ^ b ^ r) >> 4) as u32 & 1) << 4
        | u32::from(r == 0) << 6
        | ((r >> 63) as u32) << 7
        | ((((a ^ b) & (a ^ r)) >> 63) as u32) << 11
}
const CMP_FLAGS: u32 = 0x8d5;

/// SSE4a's `extrq`/`insertq` (register forms, the only ones there are) at
/// the start of `code`, on the saved XMM registers; returns the
/// instruction's length.
fn sse4a(code: &[u8], xmm: &mut [M128A; 16]) -> Option<usize> {
    // `None` for an instruction the bytes do not hold whole.
    let b = |i: usize| code.get(i).copied();
    let prefix = b(0)?;
    let (rex, at) = if b(1)? & 0xf0 == 0x40 {
        (b(1)?, 2)
    } else {
        (0, 1)
    };
    if !matches!(prefix, 0x66 | 0xf2) || b(at)? != 0x0f || !matches!(b(at + 1)?, 0x78 | 0x79) {
        return None;
    }
    let modrm = b(at + 2)?;
    if modrm >> 6 != 3 {
        return None;
    }
    let dst = usize::from((modrm >> 3) & 7 | (rex & 4) << 1);
    let src = usize::from(modrm & 7 | (rex & 1) << 3);
    let immediate = b(at + 1)? == 0x78;
    let (fields, len) = if immediate {
        ((b(at + 3)?, b(at + 4)?), at + 5)
    } else {
        // extrq reads its fields from src's low half, insertq from its high.
        let f = if prefix == 0x66 { xmm[src].Low } else { xmm[src].High as u64 };
        ((f as u8, (f >> 8) as u8), at + 3)
    };
    let (n, at_bit) = (u32::from(fields.0 & 63), u32::from(fields.1 & 63));
    let bits = if n == 0 { 64 } else { n };
    let mask = if bits == 64 { u64::MAX } else { (1u64 << bits) - 1 };
    if prefix == 0x66 {
        // extrq: register form takes its fields from src, works on dst.
        if immediate && (modrm >> 3) & 7 != 0 {
            return None;
        }
        let target = if immediate { src } else { dst };
        xmm[target].Low = (xmm[target].Low >> at_bit) & mask;
    } else {
        let value = (xmm[src].Low & mask) << at_bit;
        xmm[dst].Low = xmm[dst].Low & !(mask << at_bit) | value;
    }
    Some(len)
}

pub(crate) unsafe extern "system" fn handler(info: *mut EXCEPTION_POINTERS) -> i32 {
    // an instruction of the console's CPU this one lacks: emulated, the title goes on
    // SAFETY: the system passes valid exception pointers.
    if unsafe { (*(*info).ExceptionRecord).ExceptionCode } == EXCEPTION_ILLEGAL_INSTRUCTION {
        // SAFETY: the faulting thread's context, for the exception being dispatched.
        let r = unsafe { crate::console_insn::emulate(&mut *(*info).ContextRecord) };
        if r != 0 {
            return r;
        }
    }
    // SAFETY: the system passes valid exception pointers.
    if unsafe { emulate_amd_only(info) } {
        return -1; // EXCEPTION_CONTINUE_EXECUTION
    }
    // SAFETY: as above.
    if FATAL.contains(&unsafe { (*(*info).ExceptionRecord).ExceptionCode }) {
        // SAFETY: as above.
        unsafe { report("first-chance exception", info, false) };
    }
    EXCEPTION_CONTINUE_SEARCH
}

/// For an unhandled-exception filter: reports the exception that is about
/// to end the process, and appends it to the crash log.
///
/// # Safety
/// `info` comes from the system, for an exception being dispatched.
pub unsafe fn report_unhandled(info: *const EXCEPTION_POINTERS) {
    // SAFETY: forwarded from the caller.
    unsafe { report("unhandled exception", info, true) };
}

/// The bytes at `at` as hex, as many as the longest x86 instruction (15),
/// but none past the end of `at`'s page: the next page may not be mapped.
/// For an instruction the CPU refused, they name it (`0f 01 fd` is
/// `rdpru`), which the address alone does not.
///
/// # Safety
/// `at`'s page is readable.
unsafe fn instruction_bytes(at: usize) -> String {
    let n = (0x1000 - (at & 0xfff)).min(15);
    // SAFETY: `n` bytes from `at` stay inside its page, which the caller
    // says is readable.
    let bytes = unsafe { std::slice::from_raw_parts(at as *const u8, n) };
    let hex: Vec<_> = bytes.iter().map(|b| format!("{b:02x}")).collect();
    hex.join(" ")
}

/// MSVC's code for a C++ `throw`, and its magic first parameter.
const CPP_EXCEPTION: i32 = 0xE06D_7363_u32 as i32;
const CPP_MAGIC: usize = 0x1993_0520;

/// What a C++ throw threw: the decorated name of its type, then its value
/// where that names the cause (an integer, e.g. an HRESULT; a standard
/// exception's message).
///
/// A rethrow (`throw;`) carries neither: it is raised with a null object and
/// a null `ThrowInfo`, which the handler that catches it takes from the
/// exception under way, so an uncaught one arrives here as it was raised.
///
/// # Safety
/// `p` are the parameters of a live MSVC throw (`p[0]` the magic).
unsafe fn thrown(p: &[usize]) -> String {
    if p[2] == 0 || p[3] == 0 {
        return "rethrow".into();
    }
    // SAFETY: the throw's ThrowInfo, its RVAs relative to `p[3]`: catchable
    // type array at +12 (count, then type RVAs), each type's descriptor at
    // +4, whose decorated name starts at +16; the object is at `p[1]`.
    unsafe {
        let rva = |at: usize| (at as *const u32).read_unaligned() as usize;
        let types = p[3] + rva(p[2] + 12);
        let name = |i: usize| {
            let descriptor = p[3] + rva(p[3] + rva(types + 4 + 4 * i) + 4);
            std::ffi::CStr::from_ptr((descriptor + 16) as *const std::ffi::c_char)
                .to_string_lossy()
        };
        let first = name(0);
        let value = match &*first {
            // int, unsigned, long (HRESULT), unsigned long
            ".H" | ".I" | ".J" | ".K" if p[1] != 0 => {
                format!(" = {:#010x}", (p[1] as *const u32).read_unaligned())
            }
            // std::exception keeps its message after the table pointer. The
            // base is at the displacement its catchable type gives (+8), not
            // always at the object's start; a virtual base (+12 is not -1)
            // is found through the object's own tables and left alone.
            _ if p[1] != 0 => match (0..rva(types)).find(|&i| name(i) == ".?AVexception@std@@") {
                Some(i) => {
                    let kind = p[3] + rva(types + 4 + 4 * i);
                    let (at, by_table) = (rva(kind + 8) as i32, rva(kind + 12) as i32);
                    let base = p[1].wrapping_add_signed(at as isize);
                    let message = if by_table < 0 {
                        (base as *const *const std::ffi::c_char).add(1).read_unaligned()
                    } else {
                        std::ptr::null()
                    };
                    if message.is_null() {
                        String::new()
                    } else {
                        format!(": {}", std::ffi::CStr::from_ptr(message).to_string_lossy())
                    }
                }
                None => String::new(),
            },
            _ => String::new(),
        };
        format!("{first}{value}")
    }
}

/// # Safety
/// See [`report_unhandled`].
unsafe fn report(what: &str, info: *const EXCEPTION_POINTERS, to_file: bool) {
    // SAFETY: the system passes valid exception pointers.
    let (record, context) = unsafe { (&*(*info).ExceptionRecord, &*(*info).ContextRecord) };
    let code = record.ExceptionCode;
    let at = record.ExceptionAddress as usize;
    let p = record.ExceptionInformation;
    let detail = if code == EXCEPTION_ACCESS_VIOLATION {
        let kind = match p[0] {
            0 => "read",
            1 => "write",
            _ => "execute",
        };
        format!(" ({kind} {:#x}: {})", p[1], memory_at(p[1]))
    } else if code == CPP_EXCEPTION && record.NumberParameters >= 4 && p[0] == CPP_MAGIC {
        // SAFETY: a live MSVC throw.
        format!(" (C++ {} thrown)", unsafe { thrown(&p) })
    } else if code == EXCEPTION_ILLEGAL_INSTRUCTION || code == EXCEPTION_PRIV_INSTRUCTION {
        // SAFETY: the CPU refused the instruction at `at`, so it fetched it.
        format!(" (code {})", unsafe { instruction_bytes(at) })
    } else {
        String::new()
    };
    // Printed line by line (a fault while unwinding must not lose the
    // lines before it), and kept for the file.
    let mut text = String::new();
    let mut line = |l: String| {
        eprintln!("{l}");
        text.push_str(&l);
        text.push('\n');
    };
    line(format!(
        "larp: {what} {:#010x} at {}{detail}",
        code as u32,
        locate(at)
    ));
    line(format!(
        "  rax {:#x} rbx {:#x} rcx {:#x} rdx {:#x} rsi {:#x} rdi {:#x} rsp {:#x} rbp {:#x}",
        context.Rax,
        context.Rbx,
        context.Rcx,
        context.Rdx,
        context.Rsi,
        context.Rdi,
        context.Rsp,
        context.Rbp
    ));
    line(format!(
        "  r8 {:#x} r9 {:#x} r10 {:#x} r11 {:#x} r12 {:#x} r13 {:#x} r14 {:#x} r15 {:#x}",
        context.R8,
        context.R9,
        context.R10,
        context.R11,
        context.R12,
        context.R13,
        context.R14,
        context.R15
    ));
    for (i, pc) in unwind(*context).into_iter().enumerate() {
        line(format!("  #{i:<2} {}", locate(pc as usize)));
    }
    // A breakpoint is a title assertion. One of them fires on a pointer
    // read from the thread's static block (the texture-request job's lists
    // at +0x188 to +0x1C8): the words
    // there say how wide the write that spoiled it was.
    if code as u32 == 0x8000_0003 {
        if let Some(index) = crate::tls::title_tls_index() {
            let array: usize;
            // SAFETY: the thread's TLS array pointer, a plain load.
            unsafe { std::arch::asm!("mov {}, gs:[0x58]", out(reg) array, options(nostack, readonly, preserves_flags)) };
            // SAFETY: the array has the title's slot; its block, if the
            // thread has one, is larger than the words read.
            let block = if array == 0 { 0 } else { unsafe { ((array + index as usize * 8) as *const usize).read() } };
            if block != 0 {
                // SAFETY: as above.
                let words: Vec<String> =
                    (0x180..0x1D0).step_by(8).map(|at| format!("{:#x}", unsafe { ((block + at) as *const u64).read() })).collect();
                line(format!("  the title's thread-local block at {block:#x}, +0x180 to +0x1c8: {}", words.join(" ")));
                #[cfg(feature = "diagnostics")]
                line(crate::tls_watch::at_assertion(block));
            }
        }
    }
    if to_file {
        let said = title_output();
        eprint!("{said}");
        text.push_str(&said);
        append_to_log(&text);
    }
}

/// Return addresses of the faulting thread's frames, from the faulting
/// instruction up, by the unwind data of each image (the Windows loader
/// registered it for title images too). Code without unwind data (our
/// thunks, leaf functions) is taken to have its return address at `rsp`.
pub(crate) fn unwind(context: CONTEXT) -> Vec<u64> {
    let (mut low, mut high) = (0, 0);
    // SAFETY: writes the current thread's stack bounds.
    unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
    let mut frames = Vec::with_capacity(MAX_FRAMES);
    unwind_into(context, low, high, &mut frames);
    frames
}

/// A `CONTEXT` at the 16-byte alignment the unwind and capture functions need.
#[repr(C, align(16))]
pub(crate) struct Aligned16(pub(crate) CONTEXT);

/// [`unwind`] for any thread of the process, its stack being `low..high`;
/// pushes no more than `MAX_FRAMES`, so it does not allocate when `frames`
/// has that capacity (another thread may be suspended holding the heap).
pub(crate) fn unwind_into(context: CONTEXT, low: usize, high: usize, frames: &mut Vec<u64>) {
    // `RtlVirtualUnwind` writes the context with 16-byte aligned stores, and
    // windows-sys declares `CONTEXT` without that alignment: a by-value copy on
    // the stack can land 8 bytes off and fault (seen in a debug build).
    let mut aligned = Aligned16(context);
    let context = &mut aligned.0;
    frames.push(context.Rip);
    while frames.len() < MAX_FRAMES {
        // Stop where reading the stack would fault inside this handler.
        let rsp = context.Rsp as usize;
        if rsp < low || rsp + 8 > high {
            break;
        }
        let mut image = 0;
        // SAFETY: looks up the function table entry covering `Rip`, if any.
        let entry = unsafe { RtlLookupFunctionEntry(context.Rip, &mut image, null_mut()) };
        if entry.is_null() {
            // SAFETY: `rsp` is inside this thread's stack.
            context.Rip = unsafe { (rsp as *const u64).read() };
            context.Rsp += 8;
        } else {
            let (mut data, mut frame) = (null_mut(), 0);
            // SAFETY: `entry` belongs to `image`; the context is our copy.
            unsafe {
                RtlVirtualUnwind(
                    UNW_FLAG_NHANDLER,
                    image,
                    context.Rip,
                    entry,
                    context,
                    &mut data,
                    &mut frame,
                    null_mut(),
                )
            };
        }
        if context.Rip == 0 {
            break;
        }
        frames.push(context.Rip);
    }
}

/// `module+rva`, or the bare address.
pub fn locate(address: usize) -> String {
    module_of(address).unwrap_or_else(|| format!("{address:#x}"))
}

fn module_of(address: usize) -> Option<String> {
    let mut module: HMODULE = std::ptr::null_mut();
    // SAFETY: looks up the module containing `address`; no reference taken.
    let found = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            address as *const u16,
            &mut module,
        )
    };
    if found == 0 {
        return None;
    }
    let mut path = [0u16; 260];
    // SAFETY: `module` is a loaded module; the buffer length is passed.
    let len = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) };
    let path = String::from_utf16_lossy(&path[..len as usize]);
    let name = path.rsplit('\\').next().unwrap_or(&path);
    Some(format!("{name}+{:#x}", address - module as usize))
}

/// What is at `address`, for an access violation there: nothing, memory
/// reserved but never committed, a guard page, or the protection the access
/// broke (with the module, for an image's pages). Each points at a different
/// cause: a wild pointer, an allocation whose commit failed, a stack
/// overrun, a write to code or constants.
fn memory_at(address: usize) -> String {
    use windows_sys::Win32::System::Memory::{
        MEM_FREE, MEM_IMAGE, MEM_RESERVE, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE,
        PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD,
        PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY, VirtualQuery,
    };
    // SAFETY: a zeroed MEMORY_BASIC_INFORMATION is valid.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: reads the address space's bookkeeping, not `address` itself.
    let n = unsafe { VirtualQuery(address as *const _, &mut info, size_of_val(&info)) };
    if n == 0 {
        // Above the process's address space: Windows reports a
        // non-canonical address as all ones.
        return "outside the address space".into();
    }
    let protect = match info.State {
        MEM_FREE => return "nothing mapped there".into(),
        MEM_RESERVE => return "reserved, never committed".into(),
        _ if info.Protect & PAGE_GUARD != 0 => return "a guard page".into(),
        _ => match info.Protect & 0xff {
            PAGE_NOACCESS => "no access".into(),
            PAGE_READONLY => "read-only".into(),
            PAGE_READWRITE => "read-write".into(),
            PAGE_WRITECOPY => "copy-on-write".into(),
            PAGE_EXECUTE => "execute-only".into(),
            PAGE_EXECUTE_READ => "read-execute".into(),
            PAGE_EXECUTE_READWRITE => "read-write-execute".into(),
            PAGE_EXECUTE_WRITECOPY => "copy-on-write, executable".into(),
            _ => format!("protection {:#x}", info.Protect),
        },
    };
    match module_of(address) {
        Some(module) if info.Type == MEM_IMAGE => format!("{protect}, in {module}"),
        _ => protect,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A module image as an MSVC throw describes it: `ThrowInfo` at +0x100,
    /// its catchable type array at +0x200, the types from +0x300 and their
    /// descriptors from +0x400 (64 bytes each). Each type: its decorated
    /// name and the displacement of that base in the thrown object.
    fn throw_image(types: &[(&str, i32)]) -> Vec<u8> {
        let mut image = vec![0u8; 0x1000];
        let mut put = |at: usize, v: u32| image[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(0x100 + 12, 0x200);
        put(0x200, types.len() as u32);
        for (i, &(_, mdisp)) in types.iter().enumerate() {
            let (kind, descriptor) = (0x300 + 0x20 * i, 0x400 + 0x40 * i);
            put(0x200 + 4 + 4 * i, kind as u32);
            put(kind + 4, descriptor as u32);
            put(kind + 8, mdisp as u32);
            put(kind + 12, u32::MAX); // pdisp -1: no virtual base
        }
        for (i, &(name, _)) in types.iter().enumerate() {
            let at = 0x400 + 0x40 * i + 16;
            image[at..at + name.len()].copy_from_slice(name.as_bytes());
        }
        image
    }

    fn parameters(image: &[u8], object: usize) -> [usize; 15] {
        let mut p = [0usize; 15];
        p[0] = CPP_MAGIC;
        p[1] = object;
        p[2] = image.as_ptr() as usize + 0x100;
        p[3] = image.as_ptr() as usize;
        p
    }

    #[test]
    fn thrown_integer_is_named_with_its_value() {
        let image = throw_image(&[(".J", 0)]);
        let value = 0x8007_000e_u32;
        let p = parameters(&image, &raw const value as usize);
        // SAFETY: the parameters describe the image and object above.
        assert_eq!(unsafe { thrown(&p) }, ".J = 0x8007000e");
    }

    #[test]
    fn thrown_standard_exception_is_named_with_its_message() {
        let image = throw_image(&[(".?AVruntime_error@std@@", 0), (".?AVexception@std@@", 0)]);
        let object: [usize; 3] = [0, c"out of cheese".as_ptr() as usize, 0];
        let p = parameters(&image, object.as_ptr() as usize);
        // SAFETY: as above.
        assert_eq!(unsafe { thrown(&p) }, ".?AVruntime_error@std@@: out of cheese");
    }

    /// A class whose `std::exception` base is not its first (Boost's
    /// `wrapexcept<E>` has `clone_base` ahead of `E`): the message pointer
    /// follows the table pointer of that base, not of the object.
    #[test]
    fn thrown_standard_exception_is_read_at_its_base() {
        let image = throw_image(&[(".?AVwrapped@@", 0), (".?AVexception@std@@", 8)]);
        let object: [usize; 4] = [0, 0, c"late base".as_ptr() as usize, 0];
        let p = parameters(&image, object.as_ptr() as usize);
        // SAFETY: as above.
        assert_eq!(unsafe { thrown(&p) }, ".?AVwrapped@@: late base");
    }

    /// A virtual `std::exception` base is found through the object's own
    /// tables, which the report does not walk.
    #[test]
    fn thrown_virtual_standard_exception_has_no_message() {
        let mut image = throw_image(&[(".?AVvirtual@@", 0), (".?AVexception@std@@", 0)]);
        image[0x320 + 12..0x320 + 16].copy_from_slice(&8u32.to_le_bytes()); // pdisp
        let object: [usize; 3] = [0, 1, 0];
        let p = parameters(&image, object.as_ptr() as usize);
        // SAFETY: as above.
        assert_eq!(unsafe { thrown(&p) }, ".?AVvirtual@@");
    }

    /// Runs `emulate_amd_only` for an illegal instruction at `rip`; gives
    /// what it answered and the context it left.
    fn illegal_at(rip: usize, set: impl FnOnce(&mut CONTEXT)) -> (bool, Aligned16) {
        use windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_RECORD;
        // SAFETY: zeroed is valid for both structures.
        let (mut record, mut context): (EXCEPTION_RECORD, Aligned16) = unsafe { std::mem::zeroed() };
        record.ExceptionCode = EXCEPTION_ILLEGAL_INSTRUCTION;
        record.ExceptionAddress = rip as *mut _;
        context.0.Rip = rip as u64;
        set(&mut context.0);
        let mut info = EXCEPTION_POINTERS { ExceptionRecord: &mut record, ContextRecord: &mut context.0 };
        // SAFETY: an exception as the system passes one, its code readable.
        let done = unsafe { emulate_amd_only(&mut info) };
        (done, context)
    }

    /// `code` at the very end of a page whose successor is not mapped.
    fn at_page_end(code: &[u8]) -> usize {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
        // SAFETY: two pages reserved, the first committed and written.
        unsafe {
            let pages = VirtualAlloc(std::ptr::null(), 0x2000, MEM_RESERVE, PAGE_READWRITE) as usize;
            assert_ne!(pages, 0);
            assert_ne!(VirtualAlloc(pages as *const _, 0x1000, MEM_COMMIT, PAGE_READWRITE) as usize, 0);
            let at = pages + 0x1000 - code.len();
            std::ptr::copy_nonoverlapping(code.as_ptr(), at as *mut u8, code.len());
            at
        }
    }

    /// The title's own trap (`ud2`) is two bytes and a page can end with it:
    /// nothing past the page may be read to tell it is not ours.
    #[test]
    fn an_illegal_instruction_at_a_page_s_end_is_not_read_past() {
        for code in [&[0x0f, 0x0b][..], &[0x06], &[0x0f, 0x01], &[0x66, 0x0f, 0x78]] {
            let rip = at_page_end(code);
            let (done, context) = illegal_at(rip, |_| {});
            assert!(!done, "{code:02x?}");
            assert_eq!(context.0.Rip, rip as u64);
        }
    }

    #[test]
    fn instructions_of_the_console_s_processor_are_done_in_place() {
        // clzero zeroes the line of rax.
        #[repr(C, align(64))]
        struct Lines([u8; 192]);
        let mut lines = Lines([0xEE; 192]);
        let within = lines.0.as_mut_ptr() as u64 + 64 + 9;
        let rip = at_page_end(&[0x0f, 0x01, 0xfc]);
        let (done, context) = illegal_at(rip, |c| c.Rax = within);
        assert!(done);
        assert_eq!(context.0.Rip, rip as u64 + 3);
        assert_eq!(context.0.Rax, within);
        assert!(lines.0[..64].iter().chain(&lines.0[128..]).all(|&b| b == 0xEE));
        assert!(lines.0[64..128].iter().all(|&b| b == 0));
        // monitorx and mwaitx are stepped over.
        for code in [[0x0f, 0x01, 0xfa], [0x0f, 0x01, 0xfb]] {
            let rip = at_page_end(&code);
            let (done, context) = illegal_at(rip, |_| {});
            assert!(done);
            assert_eq!(context.0.Rip, rip as u64 + 3);
        }
        // insertq xmm1, xmm2, 8, 16: xmm2's low byte into xmm1's bits 16-23.
        let rip = at_page_end(&[0xf2, 0x0f, 0x78, 0xca, 0x08, 0x10]);
        let (done, context) = illegal_at(rip, |c| {
            // SAFETY: the context's XMM registers.
            let xmm = unsafe { &mut c.Anonymous.FltSave.XmmRegisters };
            xmm[1].Low = 0x1111_1111_1111_1111;
            xmm[2].Low = 0xABCD;
        });
        assert!(done);
        assert_eq!(context.0.Rip, rip as u64 + 6);
        // SAFETY: as above.
        assert_eq!(unsafe { context.0.Anonymous.FltSave.XmmRegisters[1].Low }, 0x1111_1111_11CD_1111);
    }

    fn padded(code: &[u8]) -> [u8; 15] {
        let mut padded = [0x90; 15];
        padded[..code.len()].copy_from_slice(code);
        padded
    }

    #[test]
    fn a_write_back_hint_has_the_length_of_its_operand() {
        assert_eq!(clwb_len(padded(&[0x66, 0x0f, 0xae, 0x30])), Some(4)); // [rax]
        assert_eq!(clwb_len(padded(&[0x66, 0x0f, 0xae, 0x70, 0x08])), Some(5)); // [rax+8]
        assert_eq!(clwb_len(padded(&[0x66, 0x0f, 0xae, 0xb0, 0, 1, 0, 0])), Some(8)); // [rax+0x100]
        assert_eq!(clwb_len(padded(&[0x66, 0x0f, 0xae, 0x35, 0, 1, 0, 0])), Some(8)); // [rip+0x100]
        assert_eq!(clwb_len(padded(&[0x66, 0x0f, 0xae, 0x34, 0x24])), Some(5)); // [rsp]
        assert_eq!(clwb_len(padded(&[0x66, 0x0f, 0xae, 0x34, 0x25, 0, 1, 0, 0])), Some(9)); // [0x100]
        assert_eq!(clwb_len(padded(&[0x66, 0x0f, 0xae, 0x74, 0xc8, 0x08])), Some(6)); // [rax+rcx*8+8]
        assert_eq!(clwb_len(padded(&[0x66, 0x0f, 0xae, 0xb4, 0xc8, 0, 1, 0, 0])), Some(9)); // [rax+rcx*8+0x100]
        assert_eq!(clwb_len(padded(&[0x66, 0x41, 0x0f, 0xae, 0x30])), Some(5)); // [r8]
        assert_eq!(clwb_len(padded(&[0x66, 0x41, 0x0f, 0xae, 0x75, 0x00])), Some(6)); // [r13+0]
        // Others: clflushopt (/7), a register operand, no 66 (xsaveopt), other opcodes.
        assert_eq!(clwb_len(padded(&[0x66, 0x0f, 0xae, 0x38])), None);
        assert_eq!(clwb_len(padded(&[0x66, 0x0f, 0xae, 0xf0])), None);
        assert_eq!(clwb_len(padded(&[0x0f, 0xae, 0x30])), None);
        assert_eq!(clwb_len(padded(&[0x66, 0x0f, 0xaf, 0x30])), None);
    }

    /// `clwb [rcx]; add rcx, 0x40; cmp rcx, rdx; jbe` back to the `clwb`.
    const WRITE_BACK: [u8; 13] = [0x66, 0x0f, 0xae, 0x31, 0x48, 0x83, 0xc1, 0x40, 0x48, 0x39, 0xd1, 0x76, 0xf3];
    /// The same with r9 and r10.
    const WRITE_BACK_HIGH: [u8; 14] = [0x66, 0x41, 0x0f, 0xae, 0x31, 0x49, 0x83, 0xc1, 0x40, 0x4d, 0x39, 0xd1, 0x76, 0xf2];

    #[test]
    fn the_write_back_loop_is_told_by_its_four_instructions() {
        let pass = clwb_loop(&WRITE_BACK).unwrap();
        assert_eq!((pass.base, pass.limit, pass.len), (1, 2, 13));
        let pass = clwb_loop(&WRITE_BACK_HIGH).unwrap();
        assert_eq!((pass.base, pass.limit, pass.len), (9, 10, 14));
        // Cut short anywhere, it is not known to be the loop.
        for cut in 0..WRITE_BACK.len() {
            assert!(clwb_loop(&WRITE_BACK[..cut]).is_none(), "{cut}");
        }
        // Another step, another register added to or compared, a jump
        // elsewhere, another condition, a limit that is the base.
        for (at, byte) in [(7, 0x20), (6, 0xc2), (10, 0xd2), (12, 0xf4), (11, 0x72), (10, 0xc9), (3, 0x71), (3, 0x34)] {
            let mut other = WRITE_BACK;
            other[at] = byte;
            assert!(clwb_loop(&other).is_none(), "{at}: {byte:#x}");
        }
    }

    /// `cmp a, b` on this processor.
    fn processor_flags(a: u64, b: u64) -> u32 {
        let flags: u64;
        // SAFETY: a compare, and the flags read off the stack.
        unsafe { std::arch::asm!("cmp {a}, {b}", "pushfq", "pop {f}", a = in(reg) a, b = in(reg) b, f = out(reg) flags) };
        flags as u32 & CMP_FLAGS
    }

    #[test]
    fn compare_flags_are_the_processor_s() {
        let values = [0, 1, 0xF, 0x10, 0x80, 0xFF, 0x7FFF_FFFF_FFFF_FFFF, 0x8000_0000_0000_0000, u64::MAX];
        for a in values {
            for b in values {
                assert_eq!(cmp_flags(a, b), processor_flags(a, b), "cmp {a:#x}, {b:#x}");
            }
        }
    }

    #[test]
    fn a_write_back_loop_is_done_in_one_exception() {
        let page = at_page_end(&[0x90; 64]);
        // SAFETY: inside the page of `at_page_end`.
        unsafe { std::ptr::copy_nonoverlapping(WRITE_BACK.as_ptr(), page as *mut u8, WRITE_BACK.len()) };
        for (base, limit, after) in [
            (0x1000u64, 0x1000u64, 0x1040u64),
            (0x1000, 0x10FF, 0x1100),
            (0x1000, 0x1100, 0x1140),
            (0x1008, 0x1100, 0x1108),
            (0x2000, 0x1000, 0x2040),
        ] {
            let (done, context) = illegal_at(page, |c| {
                c.Rcx = base;
                c.Rdx = limit;
                c.EFlags = 0x202 | CMP_FLAGS;
            });
            assert!(done);
            let c = &context.0;
            assert_eq!((c.Rcx, c.Rdx, c.Rip), (after, limit, page as u64 + 13), "{base:#x} {limit:#x}");
            assert_eq!(c.EFlags, 0x202 | processor_flags(after, limit));
        }
        // A lone hint is stepped over.
        // SAFETY: as above.
        unsafe { std::ptr::copy_nonoverlapping([0x90u8; 13].as_ptr(), (page + 5) as *mut u8, 13) };
        let (done, context) = illegal_at(page + 1, |c| c.Rcx = 0x1000);
        assert!(!done);
        assert_eq!(context.0.Rip, page as u64 + 1);
        let (done, context) = illegal_at(page, |c| c.Rcx = 0x1000);
        assert!(done);
        assert_eq!((context.0.Rip, context.0.Rcx), (page as u64 + 4, 0x1000));
    }

    #[test]
    fn code_bytes_are_shown_up_to_the_page_s_end() {
        let at = at_page_end(&[0x0f, 0x01, 0xfd]);
        // SAFETY: the page is readable.
        unsafe {
            assert_eq!(instruction_bytes(at), "0f 01 fd");
            assert_eq!(instruction_bytes(at + 2), "fd");
            assert_eq!(instruction_bytes(at - 20).len(), 15 * 3 - 1);
        }
    }

    #[test]
    fn addresses_are_named_by_module_and_memory_by_its_state() {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, PAGE_NOACCESS, PAGE_READONLY, VirtualAlloc, VirtualProtect};
        // SAFETY: our own module's handle.
        let exe = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
        let here = addresses_are_named_by_module_and_memory_by_its_state as *const () as usize;
        let located = locate(here);
        let (name, offset) = located.rsplit_once("+0x").unwrap();
        assert!(name.to_ascii_lowercase().ends_with(".exe"), "{located}");
        assert!(!name.contains('\\'));
        assert_eq!(usize::from_str_radix(offset, 16).unwrap(), here - exe);
        assert_eq!(locate(0x10), "0x10");

        assert_eq!(memory_at(0x10), "nothing mapped there");
        assert_eq!(memory_at(usize::MAX), "outside the address space");
        let committed = at_page_end(&[0]) & !0xfff;
        assert_eq!(memory_at(committed), "read-write");
        assert_eq!(memory_at(committed + 0x1000), "reserved, never committed");
        // SAFETY: a page of ours.
        unsafe {
            let mut old = 0;
            VirtualProtect(committed as *const _, 0x1000, PAGE_READONLY, &mut old);
            assert_eq!(memory_at(committed + 8), "read-only");
            VirtualProtect(committed as *const _, 0x1000, PAGE_NOACCESS, &mut old);
            assert_eq!(memory_at(committed + 8), "no access");
            VirtualAlloc(committed as *const _, 0x1000, MEM_COMMIT, windows_sys::Win32::System::Memory::PAGE_READWRITE | windows_sys::Win32::System::Memory::PAGE_GUARD);
            assert_eq!(memory_at(committed + 8), "a guard page");
        }
        let in_exe = memory_at(here);
        assert!(in_exe.starts_with("read-execute, in ") && in_exe.contains("+0x"), "{in_exe}");
    }

    #[inline(never)]
    fn deep(n: u32) -> Vec<u64> {
        if n > 0 {
            let frames = deep(n - 1);
            std::hint::black_box(n);
            return frames;
        }
        use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureContext;
        // SAFETY: zeroed is a valid CONTEXT, filled for this thread.
        let mut context: Aligned16 = unsafe { std::mem::zeroed() };
        // SAFETY: captures the calling thread's context into an aligned one.
        unsafe { RtlCaptureContext(&mut context.0) };
        unwind(context.0)
    }

    #[test]
    fn a_stack_is_walked_by_its_unwind_data_and_no_further_than_asked() {
        let frames = deep(3);
        assert!(frames.len() >= 5 && frames.len() <= MAX_FRAMES, "{}", frames.len());
        // Each level returns to the same call in the level above it.
        assert!(frames[1] == frames[2] && frames[2] == frames[3] && frames[3] != frames[4], "{frames:x?}");
        assert!(frames.iter().all(|&pc| pc != 0));
        assert!(deep(100).len() == MAX_FRAMES);

        // A stack pointer outside the thread's stack ends the walk at once.
        // SAFETY: zeroed is a valid CONTEXT.
        let mut context: Aligned16 = unsafe { std::mem::zeroed() };
        context.0.Rip = 0x1234;
        context.0.Rsp = 0x10;
        assert_eq!(unwind(context.0), [0x1234]);
        let mut frames = Vec::with_capacity(MAX_FRAMES);
        let stack = [0x1111u64, 0x2222, 0, 0x4444];
        let (low, high) = (stack.as_ptr() as usize, stack.as_ptr() as usize + 32);
        context.0.Rsp = low as u64;
        // Code of no module is taken as a leaf: the return addresses up to a null one.
        unwind_into(context.0, low, high, &mut frames);
        assert_eq!(frames, [0x1234, 0x1111, 0x2222]);
        frames.clear();
        unwind_into(context.0, low, low + 12, &mut frames);
        assert_eq!(frames, [0x1234, 0x1111]);
    }

    /// `throw;` raises with a null object and a null `ThrowInfo` (the
    /// handler that catches it takes both from the exception under way).
    /// Uncaught, that record reaches the unhandled-exception filter.
    #[test]
    fn rethrow_has_no_type_to_read() {
        let mut p = [0usize; 15];
        p[0] = CPP_MAGIC;
        // SAFETY: nothing may be read through null parameters.
        assert_eq!(unsafe { thrown(&p) }, "rethrow");
    }
}
