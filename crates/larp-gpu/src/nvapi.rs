//! NVIDIA NVAPI CPU-Visible VRAM (CVV) heaps, for cards whose host offers
//! no D3D12 upload heaps in the card's memory.
//!
//! `D3D12_FEATURE_DATA_D3D12_OPTIONS16::GPUUploadHeapSupported` needs WDDM
//! 3.2 (Windows 11 24H2) on Ampere and later, and is reported false on
//! Turing (RTX 20, GTX 16) whatever the PCIe BAR1 aperture is. NVAPI CVV
//! (`NvAPI_D3D12_CreateHeap2` with `NV_D3D12_HEAP_FLAG_CPUVISIBLE_VIDMEM`,
//! driver R465 and later) is a CPU-mapped card-memory path of its own for
//! those cards once Resizable BAR (or `NvStrapsReBar` and the like) has
//! widened BAR1 past 256 MiB.
//!
//! Opt-in: the F10 menu's `nvapi_cvv` (`settings.ini`), which takes effect
//! at the next start, or `VODKA_CVV=1`. Off by default: `nvapi64.dll` is
//! not touched and nothing changes. Ported from `larpcity/larp` #104.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG};
use windows::Win32::Graphics::Direct3D12::{
    D3D12_CPU_PAGE_PROPERTY_WRITE_COMBINE, D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT, D3D12_HEAP_DESC,
    D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_CUSTOM, D3D12_MEMORY_POOL_L0,
    ID3D12Device, ID3D12Heap,
};
use windows::core::{GUID, Interface};

/// Function numbers from NVIDIA's `nvapi_interface.h`.
const ID_QUERY_CPU_VISIBLE_VIDMEM: u32 = 0x2632_2BC3;
const ID_CREATE_HEAP2: u32 = 0x924B_E9D6;

/// `NV_D3D12_HEAP_FLAG_CPUVISIBLE_VIDMEM` from `nvapi.h`.
const NV_D3D12_HEAP_FLAG_CPUVISIBLE_VIDMEM: u32 = 1;

/// The variable that fixes the option at the launch.
pub const ENV: &str = "VODKA_CVV";

/// Stock non-ReBAR Turing cards report 200-256 MiB of CVV: only a CVV
/// larger than that is a widened BAR1 aperture worth placing buffers in.
pub(crate) const MIN_EXPANDED_BAR_BYTES: u64 = 256 << 20;

/// Whether the option was asked for at the start (`settings.ini` / F10).
static ASKED: AtomicBool = AtomicBool::new(false);

/// The environment's word, read once.
static FROM_ENV: OnceLock<Option<bool>> = OnceLock::new();

/// What the probe found, for the F10 menu's line.
static STATUS: Mutex<Option<String>> = Mutex::new(None);

/// Whether CVV is asked for this run. The settings call this before the
/// device is made; the environment's word wins where it is given.
pub fn ask(on: bool) {
    ASKED.store(on, Ordering::Relaxed);
}

/// Whether the option is on: `VODKA_CVV` as a switch where it is set,
/// else the file's or the menu's value.
pub(crate) fn asked_for() -> bool {
    match *FROM_ENV.get_or_init(|| std::env::var_os(ENV).map(|_| env_word_on())) {
        Some(on) => on,
        None => ASKED.load(Ordering::Relaxed),
    }
}

/// The environment's switch, read as the layer's other switches are.
fn env_word_on() -> bool {
    word_on(std::env::var(ENV).ok().as_deref().map(str::trim))
}

/// [`env_word_on`] over a word already read: `1`, `on`, `true`, `yes` on;
/// `0`, `off`, `false`, `no` or nothing off; any other word on, with a
/// warning.
fn word_on(word: Option<&str>) -> bool {
    match word {
        Some(v) if v.eq_ignore_ascii_case("0")
            || v.eq_ignore_ascii_case("off")
            || v.eq_ignore_ascii_case("false")
            || v.eq_ignore_ascii_case("no")
            || v.is_empty() =>
        {
            false
        }
        Some(v)
            if v.eq_ignore_ascii_case("1")
                || v.eq_ignore_ascii_case("on")
                || v.eq_ignore_ascii_case("true")
                || v.eq_ignore_ascii_case("yes") =>
        {
            true
        }
        Some(_) => {
            tracing::warn!("{ENV}: not a switch word, read as on; use 1 or 0");
            true
        }
        None => false,
    }
}

/// Notes what the probe found, for the F10 menu.
pub(crate) fn note_status(text: impl Into<String>) {
    *STATUS.lock().unwrap_or_else(|e| e.into_inner()) = Some(text.into());
}

/// The line the F10 menu shows for the option.
pub fn status() -> String {
    if let Some(s) = STATUS.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return s.clone();
    }
    if asked_for() { "enabled (waiting for the card's answer)".to_owned() } else { "off (default)".to_owned() }
}

/// `NV_HEAP_PARAMS_V1` from `nvapi.h`.
#[repr(C)]
struct NvHeapParams {
    version: u32,
    nv_heap_flags: u32,
}

/// `MAKE_NVAPI_VERSION(NV_HEAP_PARAMS_V1, 1)`.
const NV_HEAP_PARAMS_VER1: u32 = (size_of::<NvHeapParams>() as u32) | (1 << 16);

const _: () = assert!(size_of::<NvHeapParams>() == 8);
const _: () = assert!(NV_HEAP_PARAMS_VER1 == 0x0001_0008);

type QueryCvvFn = unsafe extern "C" fn(*mut c_void, *mut u64, *mut u64) -> i32;
type CreateHeap2Fn =
    unsafe extern "C" fn(*mut c_void, *const D3D12_HEAP_DESC, *const NvHeapParams, *const GUID, *mut *mut c_void) -> i32;

/// The two NVIDIA entry points this module calls, looked up once.
struct Api {
    query_cvv: QueryCvvFn,
    create_heap2: CreateHeap2Fn,
}

/// NVAPI's `nvapi_QueryInterface`, which [`crate::reflex`] already loads
/// and initialises, and the two CVV functions behind it. `None` where the
/// driver has neither (not NVIDIA, or older than R465).
fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        let query = match crate::reflex::interface() {
            Ok(query) => query,
            Err(e) => {
                tracing::warn!("NVAPI CVV: {e}");
                return None;
            }
        };
        // SAFETY: NVAPI's export by a function's number; each pointer is
        // null-checked before it is taken as the signature `nvapi.h` gives
        // that function.
        unsafe {
            let query_cvv = query(ID_QUERY_CPU_VISIBLE_VIDMEM);
            let create_heap2 = query(ID_CREATE_HEAP2);
            if query_cvv.is_null() || create_heap2.is_null() {
                tracing::warn!("NVAPI CVV: the driver has no CVV entry points (needs R465 or later)");
                return None;
            }
            Some(Api {
                query_cvv: std::mem::transmute::<*mut c_void, QueryCvvFn>(query_cvv),
                create_heap2: std::mem::transmute::<*mut c_void, CreateHeap2Fn>(create_heap2),
            })
        }
    })
    .as_ref()
}

/// `size` rounded up to D3D12's placement alignment, at least one step.
fn heap_size_bytes(size: u64) -> Option<u64> {
    size.max(1).checked_next_multiple_of(u64::from(D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT))
}

/// Whether a CVV total is a BAR1 wider than 256 MiB (Resizable BAR or an
/// equivalent such as `NvStrapsReBar`), not the stock aperture.
pub(crate) fn has_expanded_bar(total: u64) -> bool {
    total > MIN_EXPANDED_BAR_BYTES
}

/// The card memory `device` lets the CPU map through NVAPI, in bytes, asked
/// once per process. `None` where the option is off, the driver has no CVV
/// or reports none.
pub(crate) fn cpu_visible_vidmem(device: &ID3D12Device) -> Option<u64> {
    static TOTAL: OnceLock<Option<u64>> = OnceLock::new();
    *TOTAL.get_or_init(|| {
        if !asked_for() {
            return None;
        }
        let api = api()?;
        let mut total = 0u64;
        let mut free = 0u64;
        // SAFETY: a live device, and two writable out-parameters of the
        // kinds `NvAPI_D3D12_QueryCpuVisibleVidmem` writes.
        let status = unsafe { (api.query_cvv)(device.as_raw(), &raw mut total, &raw mut free) };
        if status != 0 || total == 0 {
            tracing::warn!(status, total, "NVAPI CVV: NvAPI_D3D12_QueryCpuVisibleVidmem found nothing");
            return None;
        }
        tracing::info!(total_mib = total >> 20, free_mib = free >> 20, "NVAPI CVV: the card memory the CPU maps");
        Some(total)
    })
}

/// A heap of `size` bytes in the card's memory that the CPU writes through
/// the bus, by `NvAPI_D3D12_CreateHeap2`: `CUSTOM` + `WRITE_COMBINE` + `L0`
/// takes the `NV_D3D12_HEAP_FLAG_CPUVISIBLE_VIDMEM` flag, and buffers
/// placed in it take UAV and the common state.
pub(crate) fn create_cpu_visible_heap(device: &ID3D12Device, size: u64) -> windows::core::Result<ID3D12Heap> {
    let api = api().ok_or_else(|| windows::core::Error::from(E_FAIL))?;
    let bytes = heap_size_bytes(size).ok_or_else(|| windows::core::Error::from(E_INVALIDARG))?;
    let desc = D3D12_HEAP_DESC {
        SizeInBytes: bytes,
        Properties: D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_CUSTOM,
            CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_COMBINE,
            MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
            ..Default::default()
        },
        Alignment: u64::from(D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT),
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    };
    let params = NvHeapParams { version: NV_HEAP_PARAMS_VER1, nv_heap_flags: NV_D3D12_HEAP_FLAG_CPUVISIBLE_VIDMEM };
    let iid = ID3D12Heap::IID;
    let mut raw: *mut c_void = std::ptr::null_mut();
    // SAFETY: a live device; `desc`, `params` and `iid` outlive the call. On
    // success NVAPI gives an owning `ID3D12Heap`, which `from_raw` adopts.
    let status =
        unsafe { (api.create_heap2)(device.as_raw(), &raw const desc, &raw const params, &raw const iid, &raw mut raw) };
    if status != 0 || raw.is_null() {
        tracing::warn!(status, bytes, "NVAPI CVV: NvAPI_D3D12_CreateHeap2 failed");
        return Err(windows::core::Error::from(E_FAIL));
    }
    // SAFETY: a non-null owning `ID3D12Heap` from the call above.
    Ok(unsafe { ID3D12Heap::from_raw(raw) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heap_params_layout_and_version_match_nvapi() {
        assert_eq!(size_of::<NvHeapParams>(), 8);
        assert_eq!(NV_HEAP_PARAMS_VER1, 0x0001_0008);
    }

    #[test]
    fn expanded_bar_requires_more_than_256_mib() {
        assert!(!has_expanded_bar(0));
        assert!(!has_expanded_bar(200 << 20));
        assert!(!has_expanded_bar(256 << 20));
        assert!(has_expanded_bar((256 << 20) + 1));
        assert!(has_expanded_bar(16 << 30));
    }

    #[test]
    fn heap_size_rounds_up_to_placement_alignment() {
        let align = u64::from(D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT);
        assert_eq!(heap_size_bytes(0), Some(align));
        assert_eq!(heap_size_bytes(1), Some(align));
        assert_eq!(heap_size_bytes(4096), Some(align));
        assert_eq!(heap_size_bytes(align), Some(align));
        assert_eq!(heap_size_bytes(align + 1), Some(2 * align));
        assert_eq!(heap_size_bytes(u64::MAX), None);
    }

    #[test]
    fn the_switch_words_read_as_the_layer_reads_them() {
        assert!(word_on(Some("1")));
        assert!(word_on(Some("on")));
        assert!(word_on(Some("TRUE")));
        assert!(!word_on(Some("0")));
        assert!(!word_on(Some("off")));
        assert!(!word_on(Some("")));
        assert!(!word_on(None));
    }
}
