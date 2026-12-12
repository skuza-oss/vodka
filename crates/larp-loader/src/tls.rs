//! Static TLS of an executable mapped as a DLL.
//!
//! An exe always gets TLS index 0, so title code reaches its thread-local
//! block as `mov r64, gs:[0x58]` (the thread's TLS array) followed by
//! `[r64]`, without reading `_tls_index`. Mapped as a DLL, the image gets
//! another index. Every such load is turned into a call to a thunk that
//! yields `&array[index]` instead, and the image's `_tls_index` (which CRT
//! code does read, and adds to the array pointer) is set to 0.

use std::ffi::c_void;

use anyhow::{Result, bail};
use larp_pe::ImageInfo;
use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_READWRITE,
    VirtualAlloc, VirtualProtect,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

const SCN_MEM_EXECUTE: u32 = 0x2000_0000;
const TLS64_ADDRESS_OF_INDEX: usize = 16;
/// `mov r64, gs:[0x58]` is `65 REX 8B ModRM 25 58 00 00 00`.
const LOAD_LEN: usize = 9;
const THUNK_SIZE: usize = 32;

/// The TLS index the OS gave the title's image (`u32::MAX`: none yet).
static TITLE_INDEX: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);

/// The slot of the thread's TLS array that holds the title's static TLS
/// block (`gs:[0x58]` then `[index]`): what the title's `[gs:58h][0]`
/// reads once its loads are redirected. `None` before the image is mapped,
/// or if it has no static TLS.
pub fn title_tls_index() -> Option<u32> {
    let index = TITLE_INDEX.load(std::sync::atomic::Ordering::Relaxed);
    (index != u32::MAX).then_some(index)
}

/// Redirects the image's TLS-array loads if the OS gave it an index other
/// than 0. Returns the number of loads patched.
///
/// # Safety
/// `base` is the image `info` describes, mapped and not yet running.
pub(crate) unsafe fn redirect(base: usize, info: &ImageInfo) -> Result<usize> {
    let Some(tls) = &info.tls else { return Ok(0) };
    // SAFETY: the TLS directory and the index it points to are in the image;
    // the OS relocated the pointer and wrote the index.
    let index_at = unsafe {
        ((base + tls.directory_rva as usize + TLS64_ADDRESS_OF_INDEX) as *const usize).read()
    } as *mut u32;
    // SAFETY: as above.
    let index = unsafe { index_at.read() };
    TITLE_INDEX.store(index, std::sync::atomic::Ordering::Relaxed);
    if index == 0 {
        return Ok(0);
    }
    let thunks = thunks(near(base, info.size_of_image as usize)?, index)?;
    let mut patched = 0;
    for section in info
        .sections
        .iter()
        .filter(|s| s.characteristics & SCN_MEM_EXECUTE != 0)
    {
        let start = base + section.rva as usize;
        let len = section.virtual_size as usize;
        let mut old = 0;
        // SAFETY: the section is part of the mapped image.
        if unsafe { VirtualProtect(start as _, len, PAGE_EXECUTE_READWRITE, &mut old) } == 0 {
            bail!(
                "VirtualProtect(code) failed: {}",
                std::io::Error::last_os_error()
            );
        }
        // SAFETY: writable now, and no title code runs yet.
        let code = unsafe { std::slice::from_raw_parts_mut(start as *mut u8, len) };
        patched += patch(code, start, thunks);
        // SAFETY: restoring the protection we changed; flushing our own code.
        unsafe {
            VirtualProtect(start as _, len, old, &mut old);
            FlushInstructionCache(GetCurrentProcess(), start as _, len);
        }
    }
    // SAFETY: see `index_at`; `.data` is writable.
    unsafe { index_at.write(0) };
    tracing::debug!(index, patched, "static TLS: redirected");
    Ok(patched)
}

/// Rewrites each `mov r64, gs:[0x58]` in `code` (at address `at`) as
/// `call thunks[r]; nop4`. `thunks` must be within 2 GiB of `code`.
fn patch(code: &mut [u8], at: usize, thunks: usize) -> usize {
    let mut count = 0;
    let mut i = 0;
    while i + LOAD_LEN <= code.len() {
        let c = &code[i..i + LOAD_LEN];
        let rex = c[1];
        let reg = usize::from((c[3] >> 3) & 7) | if rex & 4 != 0 { 8 } else { 0 };
        // shortcut: a byte match, not a decode. In the title all
        // 53,246 hits are instruction starts and none is missed (checked
        // against a full disassembly); decode .text if a title shows one.
        if c[0] == 0x65
            && (rex == 0x48 || rex == 0x4C)
            && c[2] == 0x8B
            && c[3] & 0xC7 == 0x04
            && c[4..] == [0x25, 0x58, 0, 0, 0]
            && reg != 4
        {
            let rel = (thunks + reg * THUNK_SIZE) as i64 - (at + i + 5) as i64;
            code[i] = 0xE8;
            code[i + 1..i + 5].copy_from_slice(&(rel as i32).to_le_bytes());
            code[i + 5..i + 9].copy_from_slice(&[0x0F, 0x1F, 0x40, 0x00]);
            count += 1;
            i += LOAD_LEN;
        } else {
            i += 1;
        }
    }
    count
}

/// Fills `block` with one thunk per register: `mov r, gs:[0x58];
/// lea r, [r + index * 8]; ret` (flags untouched, like the load it replaces).
fn thunks(block: *mut u8, index: u32) -> Result<usize> {
    let disp = (index * 8).to_le_bytes();
    for reg in 0..16u8 {
        let (r, low) = (reg >> 3, reg & 7);
        let mut code = vec![0x65, 0x48 | r << 2, 0x8B, low << 3 | 4, 0x25, 0x58, 0, 0, 0];
        code.extend([0x48 | r << 2 | r, 0x8D, 0x80 | low << 3 | low]);
        if low == 4 {
            code.push(0x24); // SIB: [r12 + disp32]
        }
        code.extend(disp);
        code.push(0xC3);
        // SAFETY: `block` holds 16 thunks and is still writable.
        unsafe {
            std::ptr::copy_nonoverlapping(
                code.as_ptr(),
                block.add(usize::from(reg) * THUNK_SIZE),
                code.len(),
            )
        };
    }
    let mut old = 0;
    // SAFETY: `block` is our allocation of one page.
    if unsafe { VirtualProtect(block as _, 4096, PAGE_EXECUTE_READ, &mut old) } == 0 {
        bail!(
            "VirtualProtect(TLS thunks) failed: {}",
            std::io::Error::last_os_error()
        );
    }
    Ok(block as usize)
}

/// One writable page within `rel32` reach of `[base, base + size)`. Leaked:
/// title code calls into it for the life of the process (these thunks, and
/// the blocks of `crate::detour`).
pub(crate) fn near(base: usize, size: usize) -> Result<*mut u8> {
    near_block(base, size, 4096)
}

/// `len` writable, zeroed bytes within `rel32` reach of `[base, base +
/// size)`, leaked like [`near`]'s page.
pub(crate) fn near_block(base: usize, size: usize, len: usize) -> Result<*mut u8> {
    const GRANULE: usize = 0x1_0000;
    // The search spans 1 GiB each side, so every call site stays in reach.
    if size >= 1 << 30 {
        bail!("image too large for a page of ours within rel32 reach");
    }
    let above = (base + size).next_multiple_of(GRANULE);
    for k in 0..(1usize << 14) {
        for hint in [
            base.checked_sub(len.next_multiple_of(GRANULE) + k * GRANULE),
            Some(above + k * GRANULE),
        ] {
            let Some(hint) = hint else { continue };
            // SAFETY: a fresh allocation at a free address, or null.
            let p = unsafe {
                VirtualAlloc(
                    hint as *const c_void,
                    len,
                    MEM_COMMIT | MEM_RESERVE,
                    PAGE_READWRITE,
                )
            };
            if !p.is_null() {
                return Ok(p.cast());
            }
        }
    }
    bail!("no free page near the image")
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_x86::{Code, Decoder, DecoderOptions, Register};

    /// `mov r64, gs:[0x58]` for the register numbered `reg`.
    fn load(reg: u8) -> [u8; LOAD_LEN] {
        [0x65, 0x48 | (reg >> 3) << 2, 0x8B, (reg & 7) << 3 | 4, 0x25, 0x58, 0, 0, 0]
    }

    fn executable(code: &[u8]) -> *mut u8 {
        // SAFETY: a fresh allocation of ours.
        let page = unsafe {
            VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE)
        } as *mut u8;
        assert!(!page.is_null());
        // SAFETY: the page holds `code`.
        unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), page, code.len()) };
        page
    }

    #[test]
    fn every_load_becomes_a_call_to_its_register_s_thunk() {
        let (at, thunks) = (0x7FF6_0000_1000usize, 0x7FF6_4000_0000usize);
        let mut code = Vec::new();
        for reg in 0..16u8 {
            code.push(0x90);
            code.extend(load(reg));
        }
        let before = code.clone();
        assert_eq!(patch(&mut code, at, thunks), 15);
        for reg in 0..16usize {
            let i = reg * 10 + 1;
            assert_eq!(code[i - 1], 0x90);
            if reg == 4 {
                // rsp cannot be loaded through a call.
                assert_eq!(code[i..i + LOAD_LEN], before[i..i + LOAD_LEN]);
                continue;
            }
            let mut decoder = Decoder::with_ip(64, &code[i..i + LOAD_LEN], (at + i) as u64, DecoderOptions::NONE);
            let call = decoder.decode();
            assert_eq!(call.code(), Code::Call_rel32_64);
            assert_eq!(call.near_branch_target(), (thunks + reg * THUNK_SIZE) as u64, "register {reg}");
            let nop = decoder.decode();
            assert_eq!((nop.code(), nop.len()), (Code::Nop_rm32, 4));
        }
    }

    #[test]
    fn a_call_backwards_reaches_thunks_below_the_code() {
        let (at, thunks) = (0x7FF6_4000_0000usize, 0x7FF6_0000_1000usize);
        let mut code = load(1).to_vec();
        assert_eq!(patch(&mut code, at, thunks), 1);
        let call = Decoder::with_ip(64, &code, at as u64, DecoderOptions::NONE).decode();
        assert_eq!(call.near_branch_target(), (thunks + THUNK_SIZE) as u64);
    }

    #[test]
    fn other_loads_are_left_alone() {
        let others: [&[u8]; 6] = [
            &[0x65, 0x48, 0x8B, 0x04, 0x25, 0x60, 0, 0, 0], // gs:[0x60], the PEB
            &[0x65, 0x48, 0x8B, 0x04, 0x25, 0x58, 0, 0, 1], // gs:[0x1000058]
            &[0x64, 0x48, 0x8B, 0x04, 0x25, 0x58, 0, 0, 0], // fs
            &[0x65, 0x8B, 0x04, 0x25, 0x58, 0, 0, 0, 0x90], // 32-bit load
            &[0x65, 0x48, 0x89, 0x04, 0x25, 0x58, 0, 0, 0], // a store
            &[0x65, 0x4A, 0x8B, 0x04, 0x25, 0x58, 0, 0, 0], // gs:[r12 + 0x58]
        ];
        for other in others {
            let mut code = other.to_vec();
            assert_eq!(patch(&mut code, 0x1000, 0x2000), 0, "{other:02x?}");
            assert_eq!(code, other);
        }
        // Cut short by the end of the section.
        let mut code = load(0)[..LOAD_LEN - 1].to_vec();
        assert_eq!(patch(&mut code, 0x1000, 0x2000), 0);
        assert_eq!(patch(&mut [], 0x1000, 0x2000), 0);
    }

    #[test]
    fn thunks_yield_the_slot_of_the_index_in_each_register() {
        let block = near(executable(&[]) as usize, 4096).unwrap();
        let index = 37;
        let base = thunks(block, index).unwrap();
        for reg in 0..16usize {
            // SAFETY: a thunk of the block just filled.
            let bytes = unsafe { std::slice::from_raw_parts((base + reg * THUNK_SIZE) as *const u8, THUNK_SIZE) };
            let mut decoder = Decoder::with_ip(64, bytes, 0, DecoderOptions::NONE);
            let load = decoder.decode();
            assert_eq!(load.code(), Code::Mov_r64_rm64);
            assert_eq!(load.op0_register().number(), reg);
            assert!(load.op0_register().is_gpr64());
            assert_eq!(load.memory_segment(), Register::GS);
            assert_eq!((load.memory_base(), load.memory_index()), (Register::None, Register::None));
            assert_eq!(load.memory_displacement64(), 0x58);
            let lea = decoder.decode();
            assert_eq!(lea.code(), Code::Lea_r64_m);
            assert_eq!(lea.op0_register(), load.op0_register());
            assert_eq!((lea.memory_base(), lea.memory_index()), (load.op0_register(), Register::None));
            assert_eq!(lea.memory_displacement64(), u64::from(index) * 8);
            assert_eq!(decoder.decode().code(), Code::Retnq);
        }
    }

    /// The patched load run for real: rax, r12 (whose thunk needs a SIB byte)
    /// and r13 (whose thunk cannot do without a displacement).
    #[test]
    fn patched_loads_run_and_yield_the_indexed_slot() {
        let array: usize;
        // SAFETY: the thread's TLS array pointer, a plain load.
        unsafe { std::arch::asm!("mov {}, gs:[0x58]", out(reg) array, options(nostack, readonly, preserves_flags)) };
        let mut code = Vec::new();
        let mut entries = Vec::new();
        for reg in [0u8, 12, 13] {
            entries.push(code.len());
            if reg != 0 {
                code.extend([0x41, 0x50 | (reg & 7)]); // push
            }
            code.extend(load(reg));
            if reg != 0 {
                code.extend([0x4C, 0x89, 0xC0 | (reg & 7) << 3]); // mov rax, reg
                code.extend([0x41, 0x58 | (reg & 7)]); // pop
            }
            code.push(0xC3);
        }
        let page = executable(&code);
        let index = 5;
        let thunks = thunks(near(page as usize, 4096).unwrap(), index).unwrap();
        // SAFETY: the page holds `code`, which nothing runs yet.
        let patched = patch(unsafe { std::slice::from_raw_parts_mut(page, code.len()) }, page as usize, thunks);
        assert_eq!(patched, 3);
        for entry in entries {
            // SAFETY: a function of the page, taking nothing and returning rax.
            let f: extern "system" fn() -> usize = unsafe { std::mem::transmute(page.add(entry)) };
            assert_eq!(f(), array + index as usize * 8);
        }
    }

    #[test]
    fn near_blocks_are_zeroed_writable_and_in_reach() {
        let base = executable(&[]) as usize;
        for len in [1usize, 4096, 0x2_0000] {
            let block = near_block(base, 4096, len).unwrap();
            assert!((block as usize).abs_diff(base) < 1 << 31);
            // SAFETY: `len` bytes of ours.
            let bytes = unsafe { std::slice::from_raw_parts_mut(block, len) };
            assert!(bytes.iter().all(|&b| b == 0));
            bytes.fill(0xA5);
        }
        assert!(near_block(base, 1 << 30, 4096).is_err());
    }
}
