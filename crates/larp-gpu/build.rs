//! Compiles D3D12 Memory Allocator and the layer's two C functions over it (`d3d12ma/`), for
//! `src/texheap.rs`. Only a Windows target has D3D12.

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=d3d12ma");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // MinGW-w64 rather than MSVC.
    let gnu = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu");
    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++17")
        // Avoid MSVC 17.10+ constexpr std::mutex ABI break (0xc0000005 in MSVCP140.dll!_Mtx_lock
        // on machines with Visual C++ Redistributable < 14.40).
        .define("_DISABLE_CONSTEXPR_MUTEX_CONSTRUCTOR", None)
        .include("d3d12ma")
        .file("d3d12ma/D3D12MemAlloc.cpp")
        .file("d3d12ma/shim.cpp")
        .warnings(false)
        // MinGW-w64: libstdc++ goes into the program, which would otherwise start only with a
        // libstdc++-6.dll on PATH, and with whichever one is first there. (MSVC's C++ runtime
        // is linked as before.)
        .cpp_link_stdlib_static(gnu);
    let compiler = build.get_compiler();
    build.compile("larp_d3d12ma");
    if gnu {
        link_mingw_uuid(&compiler);
    }
}

/// D3D12MA compares interface IDs with `IID_IUnknown`, a symbol of the COM GUID library. Under
/// MSVC the Windows SDK headers ask the linker for `uuid.lib` themselves (`/DEFAULTLIB`); GCC
/// ignores that request, so a MinGW-w64 (windows-gnu) build links that toolchain's `libuuid.a`
/// here. The compiler that built D3D12MA says where its own copy is, so the library always
/// matches it (MSYS2 UCRT64 or MINGW64, a custom install folder, a cross compiler); rustc has
/// to find a static library itself, so its folder goes on the search path.
fn link_mingw_uuid(compiler: &cc::Tool) {
    let output = compiler
        .to_command()
        .arg("-print-file-name=libuuid.a")
        .output()
        .unwrap_or_else(|e| panic!("{} did not start: {e}", compiler.path().display()));
    let printed = String::from_utf8_lossy(&output.stdout);
    let library = Path::new(printed.trim());
    // (GCC prints the bare name back when it has no such file.)
    assert!(
        output.status.success() && library.is_absolute() && library.is_file(),
        "{} has no libuuid.a (printed {:?}): install MinGW-w64's CRT with the compiler \
         (MSYS2: mingw-w64-ucrt-x86_64-gcc), or run scripts/build-deps.ps1 -Toolchain gnu",
        compiler.path().display(),
        printed.trim()
    );
    let folder = library.parent().expect("a file has a folder");
    println!("cargo:rustc-link-search=native={}", folder.display());
    println!("cargo:rustc-link-lib=static=uuid");
}
