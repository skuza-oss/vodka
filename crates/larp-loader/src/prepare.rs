//! Turns a title's image into something the Windows loader maps but does
//! not run. Pure byte manipulation, so it is testable on any host.

use larp_pe::layout::{self, dir, dll_flags, file_flags};
use larp_pe::{ImageInfo, PeError};

#[derive(Debug, thiserror::Error)]
pub enum PrepareError {
    #[error(transparent)]
    Pe(#[from] PeError),
    #[error("cannot patch image: {0}")]
    Patch(&'static str),
}

/// A patched copy of an image plus everything we need from the original.
#[derive(Debug, Clone)]
pub struct PreparedImage {
    /// Parsed from the *original* bytes: imports, TLS callbacks and entry
    /// point as the title expects them.
    pub info: ImageInfo,
    /// The patched bytes to hand to the Windows loader.
    pub bytes: Vec<u8>,
    /// BLAKE3 of the original bytes: identifies the exact build.
    pub original_hash: blake3::Hash,
}

impl PreparedImage {
    /// File name for the patched copy, unique per original build.
    pub fn file_name(&self) -> String {
        format!("larp-image-{}.dll", &self.original_hash.to_hex()[..16])
    }
}

/// Produces the patched copy. The changes are:
///
/// * `IMAGE_FILE_DLL` set, entry point cleared: the OS maps it like a DLL
///   and calls nothing;
/// * import directory points to its empty terminator and the bound-import
///   directory is cleared: we bind the original slots using `info.imports`;
/// * TLS callback pointer cleared: the OS still allocates static TLS for
///   the image, but callbacks only run when we call them (after binding);
///   its base relocation is made a no-op so the 0 survives a rebase;
/// * `FORCE_INTEGRITY` cleared, checksum zeroed: the copy is unsigned.
pub fn prepare(original: &[u8]) -> Result<PreparedImage, PrepareError> {
    let info = ImageInfo::parse(original)?;
    let mut bytes = original.to_vec();

    let fh = layout::file_header_offset(&bytes).ok_or(PrepareError::Patch("no file header"))?;
    let opt =
        layout::optional_header_offset(&bytes).ok_or(PrepareError::Patch("no optional header"))?;

    let characteristics = info.characteristics | file_flags::DLL;
    write_u16(
        &mut bytes,
        fh + layout::FILE_HEADER_CHARACTERISTICS,
        characteristics,
    )?;
    write_u32(&mut bytes, opt + layout::OPT_ADDRESS_OF_ENTRY_POINT, 0)?;
    write_u32(&mut bytes, opt + layout::OPT_CHECKSUM, 0)?;
    let dll_characteristics = info.dll_characteristics & !dll_flags::FORCE_INTEGRITY;
    write_u16(
        &mut bytes,
        opt + layout::OPT_DLL_CHARACTERISTICS,
        dll_characteristics,
    )?;

    // Windows 10 assigns static TLS to the prepared DLL when its empty
    // import table is present. The parser has already walked one descriptor
    // per module up to the null terminator, regardless of the recorded Size.
    if let Some(at) = layout::data_directory_offset(&bytes, dir::IMPORT) {
        let rva = layout::read_u32(&bytes, at).ok_or(PrepareError::Patch("no import RVA"))?;
        if rva != 0 {
            let terminator = u32::try_from(info.imports.len())
                .ok()
                .and_then(|count| count.checked_mul(IMPORT_DESCRIPTOR_SIZE))
                .and_then(|offset| rva.checked_add(offset))
                .ok_or(PrepareError::Patch("import terminator RVA overflow"))?;
            write_u32(&mut bytes, at, terminator)?;
            write_u32(&mut bytes, at + 4, IMPORT_DESCRIPTOR_SIZE)?;
        }
    }
    if let Some(at) = layout::data_directory_offset(&bytes, dir::BOUND_IMPORT) {
        write(&mut bytes, at, &[0; layout::DATA_DIRECTORY_SIZE])?;
    }

    if let Some(tls) = &info.tls
        && tls.callbacks_va != 0
    {
        let at = info
            .rva_to_file_offset(tls.directory_rva)
            .ok_or(PrepareError::Patch("TLS directory is not file-backed"))?;
        write_u64(
            &mut bytes,
            at as usize + layout::TLS64_ADDRESS_OF_CALLBACKS,
            0,
        )?;
        // The field's base relocation would turn the 0 into `delta` whenever
        // the loader maps the copy away from its preferred base (Wine always
        // does for DYNAMIC_BASE images), and the loader then reads callbacks
        // from there. Make that entry a no-op.
        let field_rva = tls
            .directory_rva
            .checked_add(layout::TLS64_ADDRESS_OF_CALLBACKS as u32);
        for (entry, target) in dir64_relocations(&bytes, &info) {
            if Some(target) == field_rva {
                write_u16(&mut bytes, entry, 0)?; // IMAGE_REL_BASED_ABSOLUTE
            }
        }
    }

    Ok(PreparedImage {
        info,
        bytes,
        original_hash: blake3::hash(original),
    })
}

/// Size of an IMAGE_IMPORT_DESCRIPTOR in the PE file.
const IMPORT_DESCRIPTOR_SIZE: u32 = 20;

/// Every `IMAGE_REL_BASED_DIR64` base relocation: (file offset of its entry,
/// RVA it patches). Empty if the image has no readable relocation table.
fn dir64_relocations(bytes: &[u8], info: &ImageInfo) -> Vec<(usize, u32)> {
    const DIR64: u16 = 10;
    let mut out = Vec::new();
    let Some(d) = layout::data_directory_offset(bytes, dir::BASERELOC) else {
        return out;
    };
    let (Some(rva), Some(size)) = (layout::read_u32(bytes, d), layout::read_u32(bytes, d + 4))
    else {
        return out;
    };
    let Some(start) = info.rva_to_file_offset(rva).filter(|_| size != 0) else {
        return out;
    };
    let (mut at, end) = (start as usize, start as usize + size as usize);
    while at + 8 <= end {
        let (Some(page), Some(block)) =
            (layout::read_u32(bytes, at), layout::read_u32(bytes, at + 4))
        else {
            break;
        };
        let block = block as usize;
        if block < 8 || at + block > end {
            break;
        }
        for entry in (at + 8..at + block).step_by(2) {
            let Some(e) = bytes.get(entry..entry + 2) else {
                break;
            };
            let e = u16::from_le_bytes([e[0], e[1]]);
            // A sum past 4 GiB names nothing in an image.
            if e >> 12 == DIR64
                && let Some(target) = page.checked_add(u32::from(e & 0xFFF))
            {
                out.push((entry, target));
            }
        }
        at += block;
    }
    out
}

fn write_u16(bytes: &mut [u8], at: usize, v: u16) -> Result<(), PrepareError> {
    write(bytes, at, &v.to_le_bytes())
}
fn write_u32(bytes: &mut [u8], at: usize, v: u32) -> Result<(), PrepareError> {
    write(bytes, at, &v.to_le_bytes())
}
fn write_u64(bytes: &mut [u8], at: usize, v: u64) -> Result<(), PrepareError> {
    write(bytes, at, &v.to_le_bytes())
}
fn write(bytes: &mut [u8], at: usize, v: &[u8]) -> Result<(), PrepareError> {
    bytes
        .get_mut(at..at + v.len())
        .ok_or(PrepareError::Patch("header field outside of file"))?
        .copy_from_slice(v);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const IMAGE_BASE: u64 = 0x1_4000_0000;
    const OPT: usize = 0x58;
    /// `.data` is at RVA 0x2000 and file offset 0x600.
    const DATA: usize = 0x600;

    fn put(bytes: &mut [u8], at: usize, v: &[u8]) {
        bytes[at..at + v.len()].copy_from_slice(v);
    }
    fn u16_at(bytes: &[u8], at: usize) -> u16 {
        u16::from_le_bytes([bytes[at], bytes[at + 1]])
    }
    fn directory(bytes: &[u8], index: usize) -> (u32, u32) {
        let at = OPT + 112 + 8 * index;
        (layout::read_u32(bytes, at).unwrap(), layout::read_u32(bytes, at + 4).unwrap())
    }

    /// A small exe: one import (`KERNELX.dll!Foo`, IAT slot at 0x2050), a
    /// TLS directory at 0x2100 with one callback (0x1010), and a relocation
    /// block of page 0x2000 holding `relocations`.
    fn image(relocation_page: u32, relocations: &[u16]) -> Vec<u8> {
        let mut b = vec![0u8; 0xA00];
        put(&mut b, 0, b"MZ");
        put(&mut b, 0x3C, &0x40u32.to_le_bytes());
        put(&mut b, 0x40, b"PE\0\0");
        put(&mut b, 0x44, &0x8664u16.to_le_bytes());
        put(&mut b, 0x46, &2u16.to_le_bytes()); // sections
        put(&mut b, 0x54, &0xF0u16.to_le_bytes()); // optional header size
        put(&mut b, 0x56, &0x0022u16.to_le_bytes()); // executable, large address aware
        put(&mut b, OPT, &0x20Bu16.to_le_bytes());
        put(&mut b, OPT + 16, &0x1000u32.to_le_bytes()); // entry point
        put(&mut b, OPT + 24, &IMAGE_BASE.to_le_bytes());
        put(&mut b, OPT + 32, &0x1000u32.to_le_bytes()); // section alignment
        put(&mut b, OPT + 36, &0x200u32.to_le_bytes()); // file alignment
        put(&mut b, OPT + 56, &0x3000u32.to_le_bytes()); // size of image
        put(&mut b, OPT + 60, &0x400u32.to_le_bytes()); // size of headers
        put(&mut b, OPT + 64, &0xDEAD_BEEFu32.to_le_bytes()); // checksum
        put(&mut b, OPT + 68, &14u16.to_le_bytes()); // subsystem: xbox
        put(&mut b, OPT + 70, &0x01E0u16.to_le_bytes()); // high entropy, dynamic base, force integrity, nx
        put(&mut b, OPT + 108, &16u32.to_le_bytes());
        let mut dir = |index: usize, rva: u32, size: u32| {
            put(&mut b, OPT + 112 + 8 * index, &rva.to_le_bytes());
            put(&mut b, OPT + 112 + 8 * index + 4, &size.to_le_bytes());
        };
        dir(dir::IMPORT, 0x2000, 40);
        dir(dir::BASERELOC, 0x2200, 8 + 2 * relocations.len() as u32);
        dir(9, 0x2100, 40); // TLS
        dir(dir::BOUND_IMPORT, 0x2300, 8);
        let mut section = |i: usize, name: &[u8], rva: u32, size: u32, file: u32, flags: u32| {
            let at = OPT + 0xF0 + 40 * i;
            put(&mut b, at, name);
            put(&mut b, at + 8, &size.to_le_bytes());
            put(&mut b, at + 12, &rva.to_le_bytes());
            put(&mut b, at + 16, &size.to_le_bytes());
            put(&mut b, at + 20, &file.to_le_bytes());
            put(&mut b, at + 36, &flags.to_le_bytes());
        };
        section(0, b".text", 0x1000, 0x200, 0x400, 0x6000_0020);
        section(1, b".data", 0x2000, 0x400, 0x600, 0xC000_0040);
        // Import descriptor, then the null one.
        put(&mut b, DATA, &0x2040u32.to_le_bytes());
        put(&mut b, DATA + 12, &0x2060u32.to_le_bytes());
        put(&mut b, DATA + 16, &0x2050u32.to_le_bytes());
        put(&mut b, DATA + 0x40, &0x2070u64.to_le_bytes());
        put(&mut b, DATA + 0x50, &0x2070u64.to_le_bytes());
        put(&mut b, DATA + 0x60, b"KERNELX.dll\0");
        put(&mut b, DATA + 0x72, b"Foo\0");
        // TLS directory: template, index, callbacks.
        put(&mut b, DATA + 0x100 + 16, &(IMAGE_BASE + 0x2180).to_le_bytes());
        put(&mut b, DATA + 0x100 + 24, &(IMAGE_BASE + 0x2140).to_le_bytes());
        put(&mut b, DATA + 0x140, &(IMAGE_BASE + 0x1010).to_le_bytes());
        // Relocations.
        put(&mut b, DATA + 0x200, &relocation_page.to_le_bytes());
        put(&mut b, DATA + 0x204, &(8 + 2 * relocations.len() as u32).to_le_bytes());
        for (i, r) in relocations.iter().enumerate() {
            put(&mut b, DATA + 0x208 + 2 * i, &r.to_le_bytes());
        }
        b
    }

    /// DIR64 entries for the TLS index pointer, the TLS callbacks pointer
    /// and the callback itself, then padding.
    const RELOCATIONS: [u16; 4] = [0xA110, 0xA118, 0xA140, 0];

    #[test]
    fn prepared_copy_is_mapped_but_not_run() {
        let original = image(0x2000, &RELOCATIONS);
        let prepared = prepare(&original).unwrap();
        let b = &prepared.bytes;
        assert_eq!(b.len(), original.len());

        // What the title expects comes from the original.
        let info = &prepared.info;
        assert_eq!(info.entry_rva, 0x1000);
        assert_eq!(info.imports.len(), 1);
        assert_eq!(info.imports[0].dll, "KERNELX.dll");
        assert_eq!(info.imports[0].entries.len(), 1);
        assert_eq!(info.imports[0].entries[0].iat_slot_rva, 0x2050);
        assert_eq!(info.imports[0].entries[0].symbol.to_string(), "Foo");
        let tls = info.tls.as_ref().unwrap();
        assert_eq!((tls.directory_rva, tls.callback_rvas.as_slice()), (0x2100, &[0x1010][..]));
        assert!(info.has_relocations);

        // A DLL without an entry point, unsigned.
        assert_eq!(u16_at(b, 0x56), 0x2022);
        assert_eq!(layout::read_u32(b, OPT + 16), Some(0));
        assert_eq!(layout::read_u32(b, OPT + 64), Some(0));
        assert_eq!(u16_at(b, OPT + 70), 0x0160);
        // The import directory is its own null descriptor; nothing is bound.
        assert_eq!(directory(b, dir::IMPORT), (0x2014, 20));
        assert_eq!(directory(b, dir::BOUND_IMPORT), (0, 0));
        // No callbacks for the OS to call, at any base: the pointer is 0 and
        // its relocation does nothing. The other relocations stand.
        assert_eq!(layout::read_u64(b, DATA + 0x118), Some(0));
        let entries: Vec<u16> = (0..4).map(|i| u16_at(b, DATA + 0x208 + 2 * i)).collect();
        assert_eq!(entries, [0xA110, 0, 0xA140, 0]);
        assert_eq!(layout::read_u64(b, DATA + 0x110), Some(IMAGE_BASE + 0x2180));
        assert_eq!(directory(b, 9), (0x2100, 40));
        assert_eq!(directory(b, dir::BASERELOC), (0x2200, 16));

        // Nothing else changed.
        let changed: Vec<usize> = (0..b.len()).filter(|&i| b[i] != original[i]).collect();
        let allowed = [
            0x57..0x58,                                   // DLL flag
            OPT + 16..OPT + 20,                           // entry point
            OPT + 64..OPT + 68,                           // checksum
            OPT + 70..OPT + 71,                           // DllCharacteristics
            OPT + 112 + 8..OPT + 112 + 16,                // import directory
            OPT + 112 + 88..OPT + 112 + 96,               // bound import directory
            DATA + 0x118..DATA + 0x120,                   // TLS callbacks pointer
            DATA + 0x20A..DATA + 0x20C,                   // its relocation
        ];
        for at in changed {
            assert!(allowed.iter().any(|r| r.contains(&at)), "byte {at:#x} changed");
        }

        // The copy as the OS reads it: a DLL with no imports and no callbacks.
        let copy = ImageInfo::parse(b).unwrap();
        assert!(copy.is_dll());
        assert_eq!(copy.entry_rva, 0);
        assert!(copy.imports.is_empty());
        let tls = copy.tls.unwrap();
        assert_eq!((tls.callbacks_va, tls.callback_rvas.len()), (0, 0));

        assert_eq!(prepared.original_hash, blake3::hash(&original));
        let name = prepared.file_name();
        assert!(name.starts_with("larp-image-") && name.ends_with(".dll") && name.len() == 31);
    }

    #[test]
    fn image_without_tls_callbacks_keeps_its_relocations() {
        let mut original = image(0x2000, &RELOCATIONS);
        put(&mut original, DATA + 0x118, &0u64.to_le_bytes());
        let prepared = prepare(&original).unwrap();
        let entries: Vec<u16> = (0..4).map(|i| u16_at(&prepared.bytes, DATA + 0x208 + 2 * i)).collect();
        assert_eq!(entries, RELOCATIONS);
    }

    #[test]
    fn relocations_are_listed_by_file_offset_and_target() {
        let original = image(0x2000, &[0xA110, 0x3114, 0xA118, 0x0000, 0xAFF8]);
        let info = ImageInfo::parse(&original).unwrap();
        assert_eq!(
            dir64_relocations(&original, &info),
            [(DATA + 0x208, 0x2110), (DATA + 0x20C, 0x2118), (DATA + 0x210, 0x2FF8)]
        );
    }

    /// A block whose page is not one (no linker writes this): its entries
    /// name nothing in the image and must not overflow the sum.
    #[test]
    fn relocation_past_the_address_space_is_no_target() {
        let original = image(0xFFFF_FFFF, &RELOCATIONS);
        let info = ImageInfo::parse(&original).unwrap();
        assert_eq!(dir64_relocations(&original, &info), []);
        let prepared = prepare(&original).unwrap();
        assert_eq!(layout::read_u64(&prepared.bytes, DATA + 0x118), Some(0));
    }

    #[test]
    fn truncated_relocation_blocks_end_the_list() {
        // A block that claims more than the directory holds.
        let mut original = image(0x2000, &RELOCATIONS);
        put(&mut original, DATA + 0x204, &0x100u32.to_le_bytes());
        let info = ImageInfo::parse(&original).unwrap();
        assert_eq!(dir64_relocations(&original, &info), []);
        // A block smaller than its own header.
        put(&mut original, DATA + 0x204, &4u32.to_le_bytes());
        assert_eq!(dir64_relocations(&original, &info), []);
    }

    #[test]
    fn not_an_image_is_refused() {
        assert!(prepare(b"MZ").is_err());
        assert!(prepare(&[]).is_err());
    }
}
