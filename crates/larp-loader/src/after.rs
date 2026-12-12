//! Something of ours done right after one call in the title's code returns,
//! whatever the function called takes and returns.
//!
//! The call (`E8 rel32`) is aimed at a stub that names the site and jumps
//! to a thunk. The thunk keeps the return address aside, puts its own
//! second half in its place and jumps to the function the title called,
//! which so runs with the argument registers (rcx, rdx, r8, r9, r10, xmm0
//! to xmm3) and the stack exactly as the title set them. When it returns, the thunk calls what was asked for, with the
//! first argument (rcx) the function was called with, and returns to the
//! title with the function's rax and xmm0. While the function runs, a walk
//! of the thread's stack is wrong above it: the address it returns to is
//! no function's.

use std::cell::RefCell;
use std::sync::Mutex;

use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_READWRITE, VirtualAlloc, VirtualProtect};

use crate::detour::{DetourError, call_site};

/// A site: the function its call named, and what runs after it (with the
/// call's rcx and the site's cookie).
#[derive(Clone, Copy)]
struct Site {
    callee: usize,
    after: fn(usize, usize),
    cookie: usize,
}

static SITES: Mutex<Vec<Site>> = Mutex::new(Vec::new());

thread_local! {
    /// The calls under way on this thread: site, return address, rcx.
    static UNDER_WAY: RefCell<Vec<(usize, usize, usize)>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn enter(site: usize, back: usize, first: usize) -> usize {
    UNDER_WAY.with_borrow_mut(|calls| calls.push((site, back, first)));
    SITES.lock().unwrap_or_else(|e| e.into_inner())[site].callee
}

extern "C" fn leave() -> usize {
    let (site, back, first) = UNDER_WAY.with_borrow_mut(|calls| calls.pop()).expect("a call that was entered");
    let site = SITES.lock().unwrap_or_else(|e| e.into_inner())[site];
    (site.after)(first, site.cookie);
    back
}

unsafe extern "C" {
    fn larp_after_thunk();
}

std::arch::global_asm!(
    "
    .globl larp_after_thunk
    .def larp_after_thunk; .scl 2; .type 32; .endef
larp_after_thunk:
    push rcx
    push rdx
    push r8
    push r9
    sub rsp, 0x68
    movups [rsp + 0x20], xmm0
    movups [rsp + 0x30], xmm1
    movups [rsp + 0x40], xmm2
    movups [rsp + 0x50], xmm3
    mov [rsp + 0x60], r10
    mov r8, rcx
    mov rdx, [rsp + 0x88]
    mov rcx, r11
    call {enter}
    movups xmm0, [rsp + 0x20]
    movups xmm1, [rsp + 0x30]
    movups xmm2, [rsp + 0x40]
    movups xmm3, [rsp + 0x50]
    mov r10, [rsp + 0x60]
    add rsp, 0x68
    pop r9
    pop r8
    pop rdx
    pop rcx
    lea r11, [rip + 2f]
    mov [rsp], r11
    jmp rax
2:
    sub rsp, 0x40
    mov [rsp + 0x20], rax
    movups [rsp + 0x28], xmm0
    call {leave}
    mov r11, rax
    mov rax, [rsp + 0x20]
    movups xmm0, [rsp + 0x28]
    add rsp, 0x40
    jmp r11
    ",
    enter = sym enter,
    leave = sym leave,
);

/// Makes the call at `target` (the bytes `old`, `E8 rel32`) run `after`
/// when the function it names has returned, with the rcx that function
/// was called with and `cookie`.
///
/// # Safety
/// `target` is a call instruction of mapped title code with the bytes
/// `old`; the function it names returns to its caller (no jump out past
/// it, no exception through it); no title code runs yet.
pub unsafe fn call_after(target: usize, old: &[u8; 5], after: fn(usize, usize), cookie: usize) -> Result<(), DetourError> {
    const STUB: usize = 24;
    let callee = (target + 5).wrapping_add_signed(i32::from_le_bytes([old[1], old[2], old[3], old[4]]) as isize);
    let site = {
        let mut sites = SITES.lock().unwrap_or_else(|e| e.into_inner());
        sites.push(Site { callee, after, cookie });
        sites.len() - 1
    };
    // `mov r11, site; mov rax, thunk; jmp rax`, in a page of its own.
    let mut code = [0xCCu8; STUB];
    code[..2].copy_from_slice(&[0x49, 0xBB]);
    code[2..10].copy_from_slice(&(site as u64).to_le_bytes());
    code[10..12].copy_from_slice(&[0x48, 0xB8]);
    code[12..20].copy_from_slice(&(larp_after_thunk as *const () as u64).to_le_bytes());
    code[20..22].copy_from_slice(&[0xFF, 0xE0]);
    // SAFETY: a fresh allocation of ours, written and then made executable;
    // the call is replaced as `call_site` requires, by contract.
    unsafe {
        let stub = VirtualAlloc(std::ptr::null(), STUB, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) as usize;
        if stub == 0 {
            return Err(DetourError::NoRoom(target));
        }
        std::ptr::copy_nonoverlapping(code.as_ptr(), stub as *mut u8, STUB);
        let mut was = 0u32;
        VirtualProtect(stub as *const _, STUB, PAGE_EXECUTE_READ, &mut was);
        call_site(target, old, stub)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use windows_sys::Win32::System::Memory::PAGE_EXECUTE_READWRITE;

    static NOTED: AtomicUsize = AtomicUsize::new(0);
    static TIMES: AtomicUsize = AtomicUsize::new(0);

    fn note(first: usize, cookie: usize) {
        NOTED.store(first << 16 | cookie, Ordering::SeqCst);
        TIMES.fetch_add(1, Ordering::SeqCst);
    }

    /// The function called keeps its arguments (six of them: two on the
    /// stack) and its result; ours runs once it returned, with its first
    /// argument and the cookie.
    #[test]
    fn ours_runs_after_the_function_returned() {
        // A caller that passes its six arguments on, and the callee behind
        // it, which adds them up.
        let mut code = vec![
            0x48, 0x83, 0xEC, 0x38, // sub rsp, 0x38
            0x48, 0x8B, 0x44, 0x24, 0x60, // mov rax, [rsp+0x60] (the caller's fifth)
            0x48, 0x89, 0x44, 0x24, 0x20, // mov [rsp+0x20], rax
            0x48, 0x8B, 0x44, 0x24, 0x68, // mov rax, [rsp+0x68] (its sixth)
            0x48, 0x89, 0x44, 0x24, 0x28, // mov [rsp+0x28], rax
        ];
        let call = code.len();
        code.extend([0xE8, 0x05, 0, 0, 0]); // call callee
        code.extend([0x48, 0x83, 0xC4, 0x38, 0xC3]); // add rsp, 0x38; ret
        code.extend([
            0x48, 0x8D, 0x04, 0x11, // lea rax, [rcx + rdx]
            0x4C, 0x01, 0xC0, // add rax, r8
            0x4C, 0x01, 0xC8, // add rax, r9
            0x48, 0x03, 0x44, 0x24, 0x28, // add rax, [rsp+0x28]
            0x48, 0x03, 0x44, 0x24, 0x30, // add rax, [rsp+0x30]
            0xC3,
        ]);
        // SAFETY: a fresh allocation of ours, filled with the code above.
        let page = unsafe {
            let page = VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) as usize;
            assert_ne!(page, 0);
            std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len());
            page
        };
        // SAFETY: the code above takes six integers and returns one.
        let f: extern "system" fn(usize, usize, usize, usize, usize, usize) -> usize = unsafe { std::mem::transmute(page) };
        assert_eq!(f(1, 20, 300, 4000, 50000, 600000), 654321);
        assert_eq!(TIMES.load(Ordering::SeqCst), 0);

        let old: [u8; 5] = code[call..call + 5].try_into().unwrap();
        // SAFETY: the call above; its function returns to it.
        unsafe {
            assert!(call_after(page, &old, note, 0).is_err());
            call_after(page + call, &old, note, 0xBEEF).unwrap();
        }
        assert_eq!(f(1, 20, 300, 4000, 50000, 600000), 654321);
        assert_eq!(NOTED.load(Ordering::SeqCst), 1 << 16 | 0xBEEF);
        assert_eq!(f(7, 0, 0, 0, 0, 0), 7);
        assert_eq!(NOTED.load(Ordering::SeqCst), 7 << 16 | 0xBEEF);
        assert_eq!(TIMES.load(Ordering::SeqCst), 2);
    }
}
