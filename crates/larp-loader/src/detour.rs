//! Detours: our code in place of a title function, which stays callable.
//!
//! ```text
//! function:  jmp relay              ; E9 rel32, over its first instructions
//! relay:     jmp [rip+0]; <hook>    ; FF 25 00000000, imm64
//! original:  <the instructions the jump displaced>
//!            jmp [rip+0]; <function + their length>
//! ```
//!
//! The relay and the copy lie in a page of ours within reach of a 32-bit
//! jump of the function (as the TLS thunks do, `crate::tls`); the hook may
//! lie anywhere. Calling `original` runs the function as it was: no
//! register is touched on either way, and from the end of the displaced
//! instructions on the function's frame and unwind data are its own (a
//! stack walk from inside it passes through the hook's frame to the
//! title's caller). The copy itself has no unwind data: a walk of a thread
//! caught in those few instructions reads it as a leaf.
//!
//! shortcut: there is no instruction decoder here. The caller names the
//! displaced bytes (whole instructions, five bytes or more, from the
//! disassembly of the one build the hook is for), and they are compared
//! with the image before anything is written, so another build is refused
//! and not broken. A moved instruction needs one thing changed, a
//! RIP-relative displacement, and the caller says where those lie.
//! Relative branches and calls cannot be displaced, nor can instructions
//! another branch of the function jumps to.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, VirtualProtect};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// `jmp [rip+0]`, followed by the address.
const JUMP: [u8; 6] = [0xFF, 0x25, 0, 0, 0, 0];
const JUMP_LEN: usize = JUMP.len() + 8;
/// The most bytes a detour displaces: a five-byte jump can end inside an
/// instruction of up to fifteen.
const MAX_DISPLACED: usize = 19;
/// One detour's room in a page: the relay, the copy and the jump back.
const SLOT: usize = (JUMP_LEN + MAX_DISPLACED + JUMP_LEN).next_multiple_of(16);
const PAGE: usize = 0x1000;
/// How far from a function a page of an earlier detour may lie to serve it
/// too. A new page lies within 1 GiB (`crate::tls::near`), and a 32-bit
/// displacement reaches 2 GiB: the rest is for what the displaced
/// instructions address, elsewhere in the function's image.
const REACH: usize = 0x6000_0000;

/// Our pages and how much of each is used.
static PAGES: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

#[derive(Debug, thiserror::Error)]
pub enum DetourError {
    #[error("a detour displaces 5 to {MAX_DISPLACED} bytes and a patch as many as it replaces, not {0}")]
    Length(usize),
    #[error("a displacement at {0} is not inside the displaced bytes")]
    Displacement(usize),
    #[error("the code at {0:#x} is not the code the hook was written for")]
    OtherCode(usize),
    #[error("no free page near {0:#x}")]
    NoRoom(usize),
    #[error("{0:#x} is out of reach of a 32-bit displacement")]
    Reach(usize),
    #[error("the code at {0:#x} cannot be made writable")]
    Protect(usize),
}

/// Puts `hook` in place of the function at `target`, whose first bytes are
/// `displaced`, and stores in `original` what to call for the function as
/// it was (same signature), before the first call can reach the hook.
/// `rip_relative` holds the offsets in `displaced` of the 32-bit
/// displacements of RIP-relative operands. On an error the function is as
/// it was.
///
/// # Safety
/// `target` is the start of a function in mapped code whose first
/// `displaced.len()` bytes are whole instructions that no branch targets and
/// that hold no relative branch; `hook` has the function's signature and
/// lives as long as the process; no thread is executing those bytes (the
/// write over them is not atomic: detours go in before the title runs).
pub unsafe fn detour(
    target: usize,
    displaced: &[u8],
    rip_relative: &[usize],
    hook: usize,
    original: &AtomicUsize,
) -> Result<(), DetourError> {
    let len = displaced.len();
    if !(5..=MAX_DISPLACED).contains(&len) {
        return Err(DetourError::Length(len));
    }
    if let Some(&at) = rip_relative.iter().find(|&&at| at + 4 > len) {
        return Err(DetourError::Displacement(at));
    }
    // SAFETY: mapped code, by contract.
    if unsafe { std::slice::from_raw_parts(target as *const u8, len) } != displaced {
        return Err(DetourError::OtherCode(target));
    }
    let mut pages = PAGES.lock().unwrap_or_else(|e| e.into_inner());
    let serves = |&(page, used): &(usize, usize)| page.abs_diff(target) <= REACH && used + SLOT <= PAGE;
    let index = match pages.iter().position(serves) {
        Some(index) => index,
        None => {
            let page = crate::tls::near(target, 0).map_err(|_| DetourError::NoRoom(target))?;
            pages.push((page as usize, 0));
            pages.len() - 1
        }
    };
    let (page, used) = pages[index];
    let relay = page + used;
    let copy = relay + JUMP_LEN;

    let mut code = Vec::with_capacity(SLOT);
    code.extend_from_slice(&JUMP);
    code.extend_from_slice(&(hook as u64).to_le_bytes());
    code.extend_from_slice(displaced);
    for &at in rip_relative {
        // The operand is where it was; the instruction is not.
        let field = JUMP_LEN + at;
        let old = i32::from_le_bytes(code[field..field + 4].try_into().expect("four bytes"));
        let aimed = (target + at + 4).wrapping_add_signed(old as isize);
        let new = i32::try_from(aimed as i64 - (copy + at + 4) as i64)
            .map_err(|_| DetourError::Reach(aimed))?;
        code[field..field + 4].copy_from_slice(&new.to_le_bytes());
    }
    code.extend_from_slice(&JUMP);
    code.extend_from_slice(&((target + len) as u64).to_le_bytes());
    let jump = i32::try_from(relay as i64 - (target + 5) as i64)
        .map_err(|_| DetourError::Reach(relay))?;

    // SAFETY: our page, executable whenever a detour in it can run (other
    // slots of it may be running now); then the function's first bytes, by
    // contract, made writable for the jump and given their protection back.
    unsafe {
        let mut old = 0u32;
        if VirtualProtect(page as *const _, PAGE, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err(DetourError::Protect(page));
        }
        std::ptr::copy_nonoverlapping(code.as_ptr(), relay as *mut u8, code.len());
        VirtualProtect(page as *const _, PAGE, PAGE_EXECUTE_READ, &mut old);
        FlushInstructionCache(GetCurrentProcess(), relay as *const _, code.len());
        pages[index].1 = used + SLOT;
        original.store(copy, Ordering::Release);

        if VirtualProtect(target as *const _, len, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err(DetourError::Protect(target));
        }
        let entry = std::slice::from_raw_parts_mut(target as *mut u8, len);
        // The jump, and traps over what is left of the last instruction.
        entry[0] = 0xE9;
        entry[1..5].copy_from_slice(&jump.to_le_bytes());
        entry[5..].fill(0xCC);
        VirtualProtect(target as *const _, len, old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), target as *const _, len);
    }
    tracing::trace!(
        target = format_args!("{target:#x}"),
        relay = format_args!("{relay:#x}"),
        hook = format_args!("{hook:#x}"),
        "detour: placed"
    );
    Ok(())
}

/// The 32-bit displacement that takes a five-byte jump or call at `target`
/// to `hook`: to the hook itself where it is in reach, else to a relay
/// (`jmp [rip+0]; <hook>`) in a page of ours near `target`.
fn reach(target: usize, hook: usize) -> Result<i32, DetourError> {
    let aim = |to: usize| i32::try_from(to as i64 - (target + 5) as i64).ok();
    if let Some(jump) = aim(hook) {
        return Ok(jump);
    }
    let mut pages = PAGES.lock().unwrap_or_else(|e| e.into_inner());
    let serves = |&(page, used): &(usize, usize)| page.abs_diff(target) <= REACH && used + SLOT <= PAGE;
    let index = match pages.iter().position(serves) {
        Some(index) => index,
        None => {
            let page = crate::tls::near(target, 0).map_err(|_| DetourError::NoRoom(target))?;
            pages.push((page as usize, 0));
            pages.len() - 1
        }
    };
    let (page, used) = pages[index];
    let relay = page + used;
    let jump = aim(relay).ok_or(DetourError::Reach(relay))?;
    let mut code = Vec::with_capacity(JUMP_LEN);
    code.extend_from_slice(&JUMP);
    code.extend_from_slice(&(hook as u64).to_le_bytes());
    // SAFETY: our page, executable whenever a detour in it can run.
    unsafe {
        let mut old = 0u32;
        if VirtualProtect(page as *const _, PAGE, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err(DetourError::Protect(page));
        }
        std::ptr::copy_nonoverlapping(code.as_ptr(), relay as *mut u8, code.len());
        VirtualProtect(page as *const _, PAGE, PAGE_EXECUTE_READ, &mut old);
        FlushInstructionCache(GetCurrentProcess(), relay as *const _, code.len());
    }
    pages[index].1 = used + SLOT;
    Ok(jump)
}

/// Puts `hook` in place of the function at `target` for good: the
/// function's entry jumps to the hook (directly, or through a relay in a
/// page of ours when the hook is out of a 32-bit jump's reach) and nothing
/// that can run the function as it was is kept. `entry` names the
/// function's first bytes, compared with the image before anything is
/// written, so another build is refused and not broken. On an error the
/// function is as it was.
///
/// The bytes the jump covers are never run again, so unlike [`detour`]'s
/// they may hold a relative call or branch, or a RIP-relative operand. What
/// is still required: `entry` is whole instructions of five bytes or more
/// (the jump's five, with traps over the rest of the last), no thread is
/// inside them while they are written, and the function is at least as long
/// as the jump.
///
/// # Safety
/// `target` is the start of a function in mapped code, at least five bytes
/// long, whose first bytes are `entry`; `hook` has the function's signature
/// and does all the function did that its callers rely on, and lives as long
/// as the process; no thread is executing those bytes (replacements go in
/// before the title runs).
pub unsafe fn replace(target: usize, entry: &[u8], hook: usize) -> Result<(), DetourError> {
    let len = entry.len();
    if !(5..=MAX_DISPLACED).contains(&len) {
        return Err(DetourError::Length(len));
    }
    // SAFETY: mapped code, by contract.
    if unsafe { std::slice::from_raw_parts(target as *const u8, len) } != entry {
        return Err(DetourError::OtherCode(target));
    }
    let jump = reach(target, hook)?;
    // SAFETY: the function's first bytes, by contract, made writable for the
    // jump and given their protection back.
    unsafe {
        let mut old = 0u32;
        if VirtualProtect(target as *const _, len, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err(DetourError::Protect(target));
        }
        let bytes = std::slice::from_raw_parts_mut(target as *mut u8, len);
        bytes[0] = 0xE9;
        bytes[1..5].copy_from_slice(&jump.to_le_bytes());
        bytes[5..].fill(0xCC);
        VirtualProtect(target as *const _, len, old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), target as *const _, len);
    }
    tracing::trace!(
        target = format_args!("{target:#x}"),
        hook = format_args!("{hook:#x}"),
        "replacement: placed"
    );
    Ok(())
}

/// Makes the call at `target` (the five bytes `old`: `E8` and a 32-bit
/// displacement) call `hook` in place of the function it named; the
/// arguments and the return are the instruction's own, so `hook` has the
/// signature of the function it stands in for at this one site. On an error
/// the code is as it was.
///
/// # Safety
/// `target` is a direct call in mapped code whose bytes are `old`; `hook`
/// may be called there and lives as long as the process; no thread is
/// executing those bytes (they go in before the title runs).
pub unsafe fn call_site(target: usize, old: &[u8; 5], hook: usize) -> Result<(), DetourError> {
    if old[0] != 0xE8 {
        return Err(DetourError::OtherCode(target));
    }
    // SAFETY: mapped code, by contract.
    if unsafe { std::slice::from_raw_parts(target as *const u8, 5) } != old {
        return Err(DetourError::OtherCode(target));
    }
    let to = reach(target, hook)?;
    let mut new = [0xE8u8; 5];
    new[1..].copy_from_slice(&to.to_le_bytes());
    // SAFETY: as this function's contract.
    unsafe { patch(target, old, &new) }
}

/// `len` zeroed, writable bytes of ours that a 32-bit displacement in code
/// near `target` reaches, for a table of the title's moved out of its
/// image ([`patch`] then aims the instructions that address it). Never
/// freed.
pub fn near_data(target: usize, len: usize) -> Result<usize, DetourError> {
    crate::tls::near_block(target, 0, len).map(|p| p as usize).map_err(|_| DetourError::NoRoom(target))
}

/// Writes `new` over the bytes `old` of title code at `target` (whole
/// instructions of the same length). On an error the code is as it was.
///
/// # Safety
/// `target` is mapped code whose bytes `old` are whole instructions, and
/// `new` is code that may stand there; no thread is executing those bytes
/// (patches go in before the title runs).
pub unsafe fn patch(target: usize, old: &[u8], new: &[u8]) -> Result<(), DetourError> {
    let len = old.len();
    if len == 0 || new.len() != len {
        return Err(DetourError::Length(new.len()));
    }
    // SAFETY: mapped code, by contract; made writable for the write and
    // given its protection back.
    unsafe {
        if std::slice::from_raw_parts(target as *const u8, len) != old {
            return Err(DetourError::OtherCode(target));
        }
        let mut before = 0u32;
        if VirtualProtect(target as *const _, len, PAGE_EXECUTE_READWRITE, &mut before) == 0 {
            return Err(DetourError::Protect(target));
        }
        std::ptr::copy_nonoverlapping(new.as_ptr(), target as *mut u8, len);
        VirtualProtect(target as *const _, len, before, &mut before);
        FlushInstructionCache(GetCurrentProcess(), target as *const _, len);
    }
    Ok(())
}

/// Puts `stub` (position-independent code that ends in `ret` and leaves
/// every register the title's code at `target` still needs) in a page of
/// ours near `target` and writes a call to it over the instructions `old`
/// there (whole instructions, five bytes or more; what is left of them
/// becomes no-ops). The stub does what `old` did, and more. On an error the
/// code is as it was.
///
/// # Safety
/// `target` is mapped code whose bytes `old` are whole instructions that no
/// branch enters but at their first; `stub` may run in their place; no
/// thread is executing those bytes (stubs go in before the title runs).
pub unsafe fn call_stub(target: usize, old: &[u8], stub: &[u8]) -> Result<(), DetourError> {
    if !(5..=MAX_DISPLACED).contains(&old.len()) {
        return Err(DetourError::Length(old.len()));
    }
    if stub.len() > SLOT {
        return Err(DetourError::Length(stub.len()));
    }
    let at = {
        let mut pages = PAGES.lock().unwrap_or_else(|e| e.into_inner());
        let serves = |&(page, used): &(usize, usize)| page.abs_diff(target) <= REACH && used + SLOT <= PAGE;
        let index = match pages.iter().position(serves) {
            Some(index) => index,
            None => {
                let page = crate::tls::near(target, 0).map_err(|_| DetourError::NoRoom(target))?;
                pages.push((page as usize, 0));
                pages.len() - 1
            }
        };
        let (page, used) = pages[index];
        // SAFETY: our page, executable whenever code in it can run.
        unsafe {
            let mut was = 0u32;
            if VirtualProtect(page as *const _, PAGE, PAGE_EXECUTE_READWRITE, &mut was) == 0 {
                return Err(DetourError::Protect(page));
            }
            std::ptr::copy_nonoverlapping(stub.as_ptr(), (page + used) as *mut u8, stub.len());
            VirtualProtect(page as *const _, PAGE, PAGE_EXECUTE_READ, &mut was);
            FlushInstructionCache(GetCurrentProcess(), (page + used) as *const _, stub.len());
        }
        pages[index].1 = used + SLOT;
        page + used
    };
    let to = i32::try_from(at as i64 - (target + 5) as i64).map_err(|_| DetourError::Reach(at))?;
    let mut new = vec![0x90u8; old.len()];
    new[0] = 0xE8;
    new[1..5].copy_from_slice(&to.to_le_bytes());
    // SAFETY: as this function's contract.
    unsafe { patch(target, old, &new) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, VirtualAlloc};

    /// A page of code standing for a title's, far from our own: `code` at
    /// its start, executable.
    fn title_code(code: &[u8]) -> usize {
        // SAFETY: a fresh allocation of ours, filled with `code`.
        unsafe {
            let page = VirtualAlloc(std::ptr::null(), PAGE, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) as usize;
            assert_ne!(page, 0);
            std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len());
            let mut old = 0;
            assert_ne!(VirtualProtect(page as *const _, PAGE, PAGE_EXECUTE_READ, &mut old), 0);
            page
        }
    }

    fn protection(at: usize) -> u32 {
        use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
        // SAFETY: asks about an address into a local.
        unsafe {
            let mut m: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            assert_ne!(VirtualQuery(at as *const _, &mut m, size_of_val(&m)), 0);
            m.Protect
        }
    }

    /// `fn(x: u32) -> u32`: the word at +0x40 of its page plus `x`. Its first
    /// instruction is RIP-relative: `lea rax, [rip + 0x39]`.
    const ADD_TABLE: [u8; 12] = [0x48, 0x8D, 0x05, 0x39, 0, 0, 0, 0x8B, 0x00, 0x01, 0xC8, 0xC3];

    fn add_table(word: u32) -> usize {
        let mut code = [0u8; 0x44];
        code[..12].copy_from_slice(&ADD_TABLE);
        code[0x40..].copy_from_slice(&word.to_le_bytes());
        title_code(&code)
    }

    type F = extern "system" fn(u32) -> u32;
    fn f(at: usize) -> F {
        // SAFETY: the tests' functions take and return a u32.
        unsafe { std::mem::transmute(at) }
    }

    static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
    extern "system" fn hook(x: u32) -> u32 {
        f(ORIGINAL.load(Ordering::Acquire))(x) + 1000
    }
    extern "system" fn other(x: u32) -> u32 {
        x * 2
    }

    #[test]
    fn a_detoured_function_runs_the_hook_and_stays_callable() {
        let target = add_table(300);
        assert_eq!(f(target)(7), 307);
        // SAFETY: the function above; its first instruction is 7 bytes with
        // a RIP-relative field at 3, and nothing else runs it.
        unsafe { detour(target, &ADD_TABLE[..7], &[3], hook as *const () as usize, &ORIGINAL) }.unwrap();
        assert_eq!(f(target)(7), 1307);
        // The copy still reads the table where it is.
        assert_eq!(f(ORIGINAL.load(Ordering::Acquire))(7), 307);
        assert_eq!(protection(target), PAGE_EXECUTE_READ);
        // SAFETY: the function's first bytes.
        let entry = unsafe { std::slice::from_raw_parts(target as *const u8, 12) };
        assert_eq!(entry[0], 0xE9);
        assert_eq!(entry[5..7], [0xCC, 0xCC]);
        assert_eq!(entry[7..], ADD_TABLE[7..]);
    }

    #[test]
    fn a_detour_is_refused_before_anything_is_written() {
        let target = add_table(1);
        let original = AtomicUsize::new(0);
        let hook = hook as *const () as usize;
        // SAFETY: nothing is written on these errors.
        unsafe {
            assert!(matches!(detour(target, &ADD_TABLE[..4], &[], hook, &original), Err(DetourError::Length(4))));
            assert!(matches!(detour(target, &[0x90; 20], &[], hook, &original), Err(DetourError::Length(20))));
            assert!(matches!(detour(target, &ADD_TABLE[..7], &[4], hook, &original), Err(DetourError::Displacement(4))));
            let mut wrong = ADD_TABLE;
            wrong[1] = 0x8B;
            assert!(matches!(detour(target, &wrong[..7], &[3], hook, &original), Err(DetourError::OtherCode(_))));
            assert_eq!(std::slice::from_raw_parts(target as *const u8, 12), ADD_TABLE);
        }
        assert_eq!(original.load(Ordering::Relaxed), 0);
        assert_eq!(f(target)(1), 2);
    }

    #[test]
    fn a_replaced_function_is_the_hook() {
        let target = add_table(5);
        // SAFETY: the function above, which nothing else runs.
        unsafe {
            assert!(matches!(replace(target, &ADD_TABLE[..3], other as *const () as usize), Err(DetourError::Length(3))));
            assert!(matches!(replace(target, &[0x90; 7], other as *const () as usize), Err(DetourError::OtherCode(_))));
            replace(target, &ADD_TABLE[..7], other as *const () as usize).unwrap();
        }
        assert_eq!(f(target)(21), 42);
        assert_eq!(protection(target), PAGE_EXECUTE_READ);
    }

    /// `sub rsp, 0x28; call +5; add rsp, 0x28; ret; nop; mov eax, ecx; ret`:
    /// a function that calls the identity behind it.
    const CALLER: [u8; 18] =
        [0x48, 0x83, 0xEC, 0x28, 0xE8, 0x06, 0, 0, 0, 0x48, 0x83, 0xC4, 0x28, 0xC3, 0x90, 0x89, 0xC8, 0xC3];

    #[test]
    fn a_call_site_calls_the_hook() {
        let code = title_code(&CALLER);
        assert_eq!(f(code)(21), 21);
        let old: [u8; 5] = CALLER[4..9].try_into().unwrap();
        // SAFETY: the call above, which nothing else runs.
        unsafe {
            assert!(matches!(call_site(code + 9, &[0x48, 0x83, 0xC4, 0x28, 0xC3], 0), Err(DetourError::OtherCode(_))));
            assert!(matches!(call_site(code + 4, &[0xE8, 7, 0, 0, 0], 0), Err(DetourError::OtherCode(_))));
            call_site(code + 4, &old, other as *const () as usize).unwrap();
        }
        assert_eq!(f(code)(21), 42);
        assert_eq!(protection(code), PAGE_EXECUTE_READ);
    }

    #[test]
    fn a_far_hook_is_reached_through_a_relay() {
        // No hook lies at these addresses: only the displacements are read.
        let target = title_code(&CALLER) + 4;
        for hook in [target.wrapping_add(3 << 30), target.wrapping_sub(3 << 30)] {
            let jump = reach(target, hook).unwrap();
            let relay = (target + 5).wrapping_add_signed(jump as isize);
            // SAFETY: a relay of a page of ours.
            let bytes = unsafe { std::slice::from_raw_parts(relay as *const u8, JUMP_LEN) };
            assert_eq!(bytes[..6], JUMP);
            assert_eq!(bytes[6..], (hook as u64).to_le_bytes());
        }
        let near = target + 0x1000;
        assert_eq!(reach(target, near).unwrap(), 0x1000 - 5);
    }

    #[test]
    fn a_patch_replaces_only_the_code_it_was_written_for() {
        let code = title_code(&CALLER);
        // SAFETY: code of ours that nothing runs.
        unsafe {
            assert!(matches!(patch(code, &[], &[]), Err(DetourError::Length(0))));
            assert!(matches!(patch(code, &CALLER[..4], &[0x90; 5]), Err(DetourError::Length(5))));
            assert!(matches!(patch(code, &[0x90; 4], &[0x90; 4]), Err(DetourError::OtherCode(_))));
            assert_eq!(std::slice::from_raw_parts(code as *const u8, 18), CALLER);
            // The callee's `mov eax, ecx` becomes `xor eax, eax`.
            patch(code + 15, &CALLER[15..17], &[0x31, 0xC0]).unwrap();
        }
        assert_eq!(f(code)(21), 0);
        assert_eq!(protection(code), PAGE_EXECUTE_READ);
    }

    #[test]
    fn a_stub_runs_in_place_of_the_instructions_it_covers() {
        // `mov eax, ecx; add eax, 1; add eax, 2; ret`.
        let body = [0x89, 0xC8, 0x83, 0xC0, 0x01, 0x83, 0xC0, 0x02, 0xC3];
        let code = title_code(&body);
        assert_eq!(f(code)(10), 13);
        // `mov eax, ecx; add eax, 0x64; ret` for the first two instructions.
        let stub = [0x89, 0xC8, 0x83, 0xC0, 0x64, 0xC3];
        // SAFETY: the code above, which nothing else runs.
        unsafe {
            assert!(matches!(call_stub(code, &body[..2], &stub), Err(DetourError::Length(2))));
            assert!(matches!(call_stub(code, &body[..5], &[0x90; SLOT + 1]), Err(DetourError::Length(_))));
            call_stub(code, &body[..5], &stub).unwrap();
        }
        assert_eq!(f(code)(10), 112);
    }

    #[test]
    fn near_data_is_in_reach_and_zeroed() {
        let target = title_code(&[]);
        let data = near_data(target, 0x3000).unwrap();
        assert!(data.abs_diff(target) < 1 << 31);
        // SAFETY: bytes of ours.
        assert!(unsafe { std::slice::from_raw_parts(data as *const u8, 0x3000) }.iter().all(|&b| b == 0));
    }
}
