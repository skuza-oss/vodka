//! Static samplers given to the host's driver in one order in every run.
//!
//! The driver gives each distinct static sampler a place in a table of the
//! device's when a root signature with it is made, first come first served,
//! and a compiled pipeline holds its samplers' places. So does its cached
//! blob (`super::blobs`), and the driver takes the blob in a later run
//! whatever the places are then: the pipeline samples through other samplers,
//! with no error. The pipeline workers' order differs from run to run, so a
//! first start was right and the next ones showed blocky shadows and dark
//! skin (larpcity/larp #1858, #3431; gamingwithhomie/larp #1554, #1607).
//!
//! Under Wine, vkd3d-proton's descriptor-heap path (its default on NVIDIA)
//! only describes a root signature's static samplers to the driver, which
//! gives a sampler its place when the first pipeline that samples through it
//! is compiled, so root signatures do not fix the places there. A blob or a
//! driver cache entry made with other places is compiled again: tens of
//! thousands of pipelines at every start (skuza-oss/vodka #3).
//!
//! So the title's 27 static samplers ([`TITLE`]) are made right after the
//! device, in the table's order, and kept ([`prime`]): on native Windows
//! (NVIDIA only) each in a root signature, under Wine (every GPU) each in a
//! compute pipeline of its own, followed there by those met outside
//! [`TITLE`] in earlier runs, in the order of a list kept beside the blobs
//! ([`list`]). The places are part of a blob's name ([`places`]): blobs
//! written before this are not read. A sampler met later gets a place of
//! this run's own, and so does the name; under Wine it is added to the list
//! and has its place from the next start on. Only VODKA's own blob names
//! change: the serialized root signatures stay byte for byte the same, so
//! the driver's own shader cache still serves what it holds, and pipelines
//! without static samplers, AMD and Intel on native Windows are as before.
//!
//! The Wine order is ported from larpcity/larp #1008 (GPL-3.0-or-later).

use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use larp_shader::emit::StaticSampler;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, IDXGIAdapter1, IDXGIFactory4};

mod list;

/// Filter, the three address modes, LOD bias (bits), anisotropy, comparison,
/// border, least and greatest LOD (bits).
type Words = [u32; 10];

/// Every static sampler of the title's shaders and of `shaders/replace`
/// (25 from larpcity/larp #1858 + 2 pixel-shader samplers from #3431).
/// Append only: an entry's index is its place, which blobs are named by.
const TITLE: [Words; 27] = [
    [0x15, 0x3, 0x3, 0x3, 0x0, 0x1, 0x1, 0x0, 0x0, 0x41400000],
    [0x15, 0x1, 0x1, 0x1, 0x0, 0x1, 0x1, 0x0, 0x0, 0x41400000],
    [0x0, 0x3, 0x3, 0x3, 0x0, 0x1, 0x1, 0x0, 0x0, 0x41400000],
    [0x14, 0x3, 0x3, 0x3, 0x0, 0x1, 0x1, 0x0, 0x0, 0x41400000],
    [0x95, 0x4, 0x4, 0x3, 0x0, 0x1, 0x4, 0x2, 0x0, 0x41400000],
    [0x15, 0x4, 0x4, 0x3, 0x0, 0x1, 0x1, 0x2, 0x0, 0x41400000],
    [0x15, 0x4, 0x4, 0x4, 0x0, 0x1, 0x1, 0x0, 0x0, 0x41400000],
    [0x0, 0x1, 0x1, 0x1, 0x0, 0x1, 0x1, 0x0, 0x0, 0x41400000],
    [0x95, 0x3, 0x3, 0x3, 0x0, 0x1, 0x4, 0x0, 0x0, 0x41400000],
    [0x14, 0x1, 0x1, 0x1, 0x0, 0x1, 0x1, 0x0, 0x0, 0x41400000],
    [0x55, 0x1, 0x1, 0x1, 0x0, 0x4, 0x1, 0x0, 0x0, 0x41400000],
    [0x0, 0x4, 0x4, 0x4, 0x0, 0x1, 0x1, 0x0, 0x0, 0x41400000],
    [0x15, 0x3, 0x1, 0x1, 0x0, 0x1, 0x1, 0x0, 0x0, 0x41400000],
    [0x14, 0x1, 0x1, 0x4, 0x0, 0x1, 0x1, 0x0, 0x0, 0x41400000],
    [0x55, 0x4, 0x4, 0x4, 0x0, 0x4, 0x1, 0x0, 0x0, 0x41400000],
    [0x14, 0x4, 0x4, 0x4, 0x0, 0x1, 0x1, 0x0, 0x0, 0x41400000],
    [0x55, 0x3, 0x3, 0x3, 0x0, 0x4, 0x1, 0x0, 0x0, 0x41400000],
    [0x55, 0x3, 0x3, 0x3, 0x0, 0x8, 0x1, 0x0, 0x0, 0x41400000],
    [0x55, 0x1, 0x1, 0x1, 0xbfc00000, 0x2, 0x1, 0x0, 0x0, 0x41400000],
    [0x15, 0x4, 0x4, 0x4, 0x0, 0x1, 0x1, 0x2, 0x0, 0x41400000],
    [0x15, 0x1, 0x1, 0x1, 0xbf000000, 0x1, 0x1, 0x0, 0x0, 0x41400000],
    [0x15, 0x3, 0x4, 0x1, 0x0, 0x1, 0x1, 0x0, 0x0, 0x41400000],
    [0x15, 0x4, 0x4, 0x1, 0x0, 0x1, 0x1, 0x0, 0x0, 0x41400000],
    [0x0, 0x4, 0x4, 0x1, 0x0, 0x1, 0x1, 0x0, 0x0, 0x41400000],
    [0x15, 0x3, 0x3, 0x1, 0x0, 0x1, 0x1, 0x0, 0x0, 0x41400000],
    // #3431: remaining two pixel-shader static samplers (linear mirror, point clamp/clamp/wrap)
    [0x15, 0x2, 0x2, 0x2, 0x0, 0x1, 0x1, 0x0, 0x0, 0x41400000],
    [0x0, 0x3, 0x3, 0x1, 0x0, 0x1, 0x1, 0x0, 0x0, 0x41400000],
];

/// Part of the name of every blob with static samplers ([`places`]). Bumped
/// when a release must pass over earlier blobs with static samplers on native
/// Windows NVIDIA without touching serialized root signatures or the driver's
/// own shader cache.
const GENERATION: u32 = 1;

/// How the driver is given a sampler for it to take its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Method {
    /// In a root signature (native Windows, NVIDIA).
    RootSignature,
    /// In a compute pipeline that samples through it (Wine).
    Pipeline,
}

/// This run's order, set by [`prime`] where the order matters (NVIDIA on
/// native Windows, every GPU under Wine).
struct Order {
    /// How the samplers are given to the driver.
    method: Method,
    /// The samplers in the places every run gives them: [`TITLE`] on native
    /// Windows, [`TITLE`] then the list under Wine ([`every_run`]).
    every_run: Vec<Words>,
    /// The order as read at the start, refused ones included: a sampler in
    /// it is never listed again.
    read: Vec<Words>,
    /// What [`identity`] says under Wine.
    identity: Vec<u8>,
    /// Whether newly met samplers are added to the list: under Wine with the
    /// order whole. After a refusal a sampler added would sit past the
    /// refused one and never get a place.
    listing: bool,
    made: Mutex<Made>,
}

/// The samplers made, by place, and what they were made in: kept, so that
/// the driver keeps the places.
struct Made {
    samplers: Vec<Words>,
    _roots: Vec<ID3D12RootSignature>,
    _pipelines: Vec<ID3D12PipelineState>,
}

// SAFETY: D3D12 objects are free-threaded; these are only held.
unsafe impl Send for Made {}

static ORDER: OnceLock<Order> = OnceLock::new();

/// Makes the samplers in their order. Called right after the device is
/// made, before anything else has a static sampler.
pub(crate) fn prime(device: &ID3D12Device) {
    let Some(method) = method(crate::host::on_wine(), || nvidia(device)) else {
        return;
    };
    let read = every_run(&match method {
        Method::RootSignature => Vec::new(),
        Method::Pipeline => list::read(),
    });
    let began = Instant::now();
    let mut made = Made { samplers: Vec::new(), _roots: Vec::new(), _pipelines: Vec::new() };
    for (at, w) in read.iter().enumerate() {
        let Err(e) = made.make(device, w, method) else {
            continue;
        };
        match method {
            Method::RootSignature => {
                tracing::warn!(error = %e, sampler = ?w, "static samplers: one was refused, pipelines with any are not kept");
                // No sampler made has a known place: every one met gets
                // this run's own ([`places_in`]).
                set_order(method, TITLE.to_vec(), Vec::new(), read, false, made);
            }
            Method::Pipeline if at < TITLE.len() => {
                // Under Wine places taken in another order only cost
                // compiles, never wrong sampling: names without places.
                tracing::warn!(error = %e, sampler = ?w, "static samplers: one of the title's was refused, the order is not kept this run");
            }
            Method::Pipeline => {
                tracing::warn!(error = %e, sampler = ?w, "static samplers: a listed one was refused, the order ends before it this run");
                let kept = read[..at].to_vec();
                set_order(method, kept.clone(), kept, read, false, made);
            }
        }
        return;
    }
    tracing::info!(
        samplers = read.len(),
        ?method,
        ms = began.elapsed().as_millis() as u64,
        "static samplers: made first, in a fixed order"
    );
    set_order(method, read.clone(), read.clone(), read, method == Method::Pipeline, made);
}

/// Sets this run's [`Order`], with `samplers` those made by place.
fn set_order(method: Method, every_run: Vec<Words>, samplers: Vec<Words>, read: Vec<Words>, listing: bool, mut made: Made) {
    made.samplers = samplers;
    let identity = identity_of(&every_run);
    let _ = ORDER.set(Order { method, every_run, read, identity, listing, made: Mutex::new(made) });
}

/// How the samplers are given to the driver: in pipelines under Wine on
/// every GPU, in root signatures on native Windows with NVIDIA's driver;
/// `None` where the order is not kept.
fn method(wine: bool, nvidia: impl FnOnce() -> bool) -> Option<Method> {
    if wine { Some(Method::Pipeline) } else { nvidia().then_some(Method::RootSignature) }
}

/// The order every run starts with: [`TITLE`], then those of `listed` not in
/// it, each once, in their order.
fn every_run(listed: &[Words]) -> Vec<Words> {
    let mut order = TITLE.to_vec();
    for w in listed {
        if !order.contains(w) {
            order.push(*w);
        }
    }
    order
}

/// What the name of a blob takes besides its root signature: the places of
/// its samplers. Empty without samplers and where the order does not matter.
/// For a sampler not in this run's order the place is this run's own, and
/// so is the name: a later run never reads the blob; under Wine it is listed
/// for the next start. Call before the root signature is made.
pub(crate) fn places(device: &ID3D12Device, samplers: &[StaticSampler]) -> Vec<u8> {
    let Some(order) = ORDER.get().filter(|_| !samplers.is_empty()) else {
        return Vec::new();
    };
    // Held while the met ones are made and listed: a sampler's index in
    // `list` is the place the driver gives it, and the list file has one
    // writer in this process.
    let mut made = order.made.lock().unwrap_or_else(|e| e.into_inner());
    let Made { samplers: list, _roots: roots, _pipelines: pipelines } = &mut *made;
    let mut accepted = Vec::new();
    let name = places_in(
        &order.every_run,
        list,
        samplers,
        || {
            RUN_OWN.set(true);
            run()
        },
        |w| match make(roots, pipelines, device, w, order.method) {
            Ok(()) => accepted.push(*w),
            Err(e) => tracing::warn!(error = %e, "static samplers: refused"),
        },
    );
    if order.listing {
        // A refused one is never listed, so that a later start does not stop
        // its order at it.
        let unlisted: Vec<Words> = accepted.into_iter().filter(|w| !order.read.contains(w)).collect();
        if !unlisted.is_empty() {
            tracing::info!(
                samplers = unlisted.len(),
                "static samplers: added to the list, their pipelines keep their names from the next start on"
            );
            list::append(&unlisted);
        }
    }
    name
}

thread_local! {
    /// A name [`places`] made on this thread since [`take_run_own`] holds
    /// this run's own number.
    static RUN_OWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a name [`places`] made on this thread since the last call holds
/// this run's own number: its blob is never read in a later run, which must
/// not pass the pipeline over for it (`super::manifest`).
pub(crate) fn take_run_own() -> bool {
    RUN_OWN.replace(false)
}

/// What [`places`] puts in this run's names, for the identity of the
/// pipelines' warm manifest (`super::manifest`): nothing where the order does
/// not matter, the places of [`TITLE`] when [`prime`] made it whole on
/// native Windows, this run's own places when it refused one there, and the
/// order with the list's samplers under Wine ([`identity_of`]).
pub(crate) fn identity() -> &'static [u8] {
    let Some(order) = ORDER.get() else {
        return b"unordered";
    };
    if order.method == Method::Pipeline {
        return &order.identity;
    }
    let made = order.made.lock().unwrap_or_else(|e| e.into_inner());
    if made.samplers.starts_with(&TITLE) {
        b"title places"
    } else {
        b"this run's places"
    }
}

/// [`identity`] for the order `every_run` under Wine: the samplers past
/// [`TITLE`] are part of it, so a list changed between runs is another one.
fn identity_of(every_run: &[Words]) -> Vec<u8> {
    let mut identity = b"title places".to_vec();
    for w in every_run.get(TITLE.len()..).unwrap_or_default() {
        identity.extend(w.iter().flat_map(|v| v.to_le_bytes()));
    }
    identity
}

fn places_in(
    every_run: &[Words],
    made: &mut Vec<Words>,
    samplers: &[StaticSampler],
    run: impl Fn() -> u128,
    mut unlisted: impl FnMut(&Words),
) -> Vec<u8> {
    let mut places = Vec::with_capacity(samplers.len());
    for s in samplers {
        let w = words(s);
        let place = made.iter().position(|m| *m == w).unwrap_or_else(|| {
            tracing::warn!(sampler = ?w, "static samplers: one not in the list, its pipelines are compiled at every start");
            unlisted(&w);
            made.push(w);
            made.len() - 1
        });
        places.push((place as u32, (every_run.get(place) != Some(&w)).then(&run)));
    }
    encode(&places)
}

fn encode(places: &[(u32, Option<u128>)]) -> Vec<u8> {
    if places.is_empty() {
        return Vec::new();
    }
    let mut name = b"sampler places".to_vec();
    name.extend(GENERATION.to_le_bytes());
    for &(place, run) in places {
        name.extend(place.to_le_bytes());
        if let Some(run) = run {
            name.extend(run.to_le_bytes());
        }
    }
    name
}

fn run() -> u128 {
    static RUN: OnceLock<u128> = OnceLock::new();
    *RUN.get_or_init(|| std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_nanos()) ^ u128::from(std::process::id()) << 96)
}

fn nvidia(device: &ID3D12Device) -> bool {
    // SAFETY: plain calls on live objects.
    unsafe {
        CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0))
            .and_then(|f| f.EnumAdapterByLuid::<IDXGIAdapter1>(device.GetAdapterLuid()))
            .and_then(|a| a.GetDesc1())
            .is_ok_and(|d| d.VendorId == 0x10de)
    }
}

fn words(s: &StaticSampler) -> Words {
    let [u, v, w] = s.address;
    [
        s.filter,
        u,
        v,
        w,
        s.mip_lod_bias.to_bits(),
        s.max_anisotropy,
        s.comparison,
        s.border,
        s.min_lod.to_bits(),
        s.max_lod.to_bits(),
    ]
}

impl Made {
    /// Gives the driver `w` by `method`, and keeps what it was made in.
    fn make(&mut self, device: &ID3D12Device, w: &Words, method: Method) -> windows::core::Result<()> {
        make(&mut self._roots, &mut self._pipelines, device, w, method)
    }
}

/// Gives the driver `w` by `method`, and keeps what it was made in.
fn make(
    roots: &mut Vec<ID3D12RootSignature>,
    pipelines: &mut Vec<ID3D12PipelineState>,
    device: &ID3D12Device,
    w: &Words,
    method: Method,
) -> windows::core::Result<()> {
    match method {
        Method::RootSignature => roots.push(root_with(device, w)?),
        Method::Pipeline => {
            let (root, pipeline) = pipeline_with(device, w)?;
            roots.push(root);
            pipelines.push(pipeline);
        }
    }
    Ok(())
}

/// `w` as the host is given it, at `s0`, seen by every stage.
fn sampler_desc(w: &Words) -> D3D12_STATIC_SAMPLER_DESC {
    D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER(w[0] as i32),
        AddressU: D3D12_TEXTURE_ADDRESS_MODE(w[1] as i32),
        AddressV: D3D12_TEXTURE_ADDRESS_MODE(w[2] as i32),
        AddressW: D3D12_TEXTURE_ADDRESS_MODE(w[3] as i32),
        MipLODBias: f32::from_bits(w[4]),
        MaxAnisotropy: w[5],
        ComparisonFunc: D3D12_COMPARISON_FUNC(w[6] as i32),
        BorderColor: D3D12_STATIC_BORDER_COLOR(w[7] as i32),
        MinLOD: f32::from_bits(w[8]),
        MaxLOD: f32::from_bits(w[9]),
        ShaderRegister: 0,
        RegisterSpace: 0,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    }
}

/// A root signature with the one static sampler `w`.
fn root_with(device: &ID3D12Device, w: &Words) -> windows::core::Result<ID3D12RootSignature> {
    let sampler = sampler_desc(w);
    let desc = D3D12_ROOT_SIGNATURE_DESC { NumStaticSamplers: 1, pStaticSamplers: &sampler, ..Default::default() };
    // SAFETY: the description points at `sampler`, which lives through the
    // call; the blob is read before it is released.
    unsafe {
        let mut blob: Option<ID3DBlob> = None;
        D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
        let blob = blob.ok_or_else(windows::core::Error::empty)?;
        let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
        device.CreateRootSignature(0, bytes)
    }
}

/// [`pipeline_with`]'s shaders: one samples through `s0`, the other compares
/// through it (for a sampler with a comparison filter); either writes what it
/// read, so that the compiler keeps the sampler.
const SAMPLE_SOURCE: &str = r"
Texture2D<float4> t : register(t0);
RWByteAddressBuffer o : register(u0);
SamplerState s : register(s0);
[numthreads(1, 1, 1)]
void main() { o.Store(0, asuint(t.SampleLevel(s, float2(0.5, 0.5), 0.0).x)); }
";
const COMPARE_SOURCE: &str = r"
Texture2D<float> t : register(t0);
RWByteAddressBuffer o : register(u0);
SamplerComparisonState s : register(s0);
[numthreads(1, 1, 1)]
void main() { o.Store(0, asuint(t.SampleCmpLevelZero(s, float2(0.5, 0.5), 0.5))); }
";

/// The code of [`pipeline_with`]'s shader, compiled once per process.
fn sampling_code(compare: bool) -> Option<&'static [u8]> {
    static SAMPLE: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    static COMPARE: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    let (cell, source) = if compare { (&COMPARE, COMPARE_SOURCE) } else { (&SAMPLE, SAMPLE_SOURCE) };
    cell.get_or_init(|| {
        crate::host::compile(source, windows::core::s!("main"), windows::core::s!("cs_5_1"))
            .inspect_err(|e| tracing::warn!(error = %e, compare, "static samplers: the pipelines' shader did not compile"))
            .ok()
    })
    .as_deref()
}

/// A compute pipeline that samples through the one static sampler `w`, and
/// its root signature: under vkd3d-proton the driver gives `w` its place
/// when it compiles it. Never run.
fn pipeline_with(device: &ID3D12Device, w: &Words) -> windows::core::Result<(ID3D12RootSignature, ID3D12PipelineState)> {
    // The filter's reduction type (bits 7-8) is D3D12_FILTER_REDUCTION_TYPE_COMPARISON.
    let compare = (w[0] >> 7) & 3 == 1;
    let code = sampling_code(compare).ok_or_else(windows::core::Error::empty)?;
    let sampler = sampler_desc(w);
    let range = D3D12_DESCRIPTOR_RANGE1 {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: 1,
        BaseShaderRegister: 0,
        RegisterSpace: 0,
        Flags: D3D12_DESCRIPTOR_RANGE_FLAG_NONE,
        OffsetInDescriptorsFromTableStart: 0,
    };
    let params = [
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 { NumDescriptorRanges: 1, pDescriptorRanges: &range },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                Descriptor: D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: 0, RegisterSpace: 0, Flags: D3D12_ROOT_DESCRIPTOR_FLAG_NONE },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
    ];
    let desc = D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
        Version: D3D_ROOT_SIGNATURE_VERSION_1_1,
        Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 {
            Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 {
                NumParameters: params.len() as u32,
                pParameters: params.as_ptr(),
                NumStaticSamplers: 1,
                pStaticSamplers: &sampler,
                ..Default::default()
            },
        },
    };
    // SAFETY: the descriptions point at locals that live through the calls;
    // the blob is read in full before it is released; the pipeline's
    // description borrows `root` without a reference of its own, and `root`
    // outlives the call.
    unsafe {
        let mut blob: Option<ID3DBlob> = None;
        D3D12SerializeVersionedRootSignature(&desc, &mut blob, None)?;
        let blob = blob.ok_or_else(windows::core::Error::empty)?;
        let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
        let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
        let pipeline_desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        };
        let pipeline = device.CreateComputePipelineState(&pipeline_desc)?;
        Ok((root, pipeline))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sampler(w: &Words) -> StaticSampler {
        StaticSampler {
            filter: w[0],
            address: [w[1], w[2], w[3]],
            mip_lod_bias: f32::from_bits(w[4]),
            max_anisotropy: w[5],
            comparison: w[6],
            border: w[7],
            min_lod: f32::from_bits(w[8]),
            max_lod: f32::from_bits(w[9]),
        }
    }

    #[test]
    fn the_titles_samplers_are_distinct() {
        let distinct: std::collections::HashSet<_> = TITLE.iter().collect();
        assert_eq!(distinct.len(), TITLE.len());
    }

    #[test]
    fn places_lookup_encodes_title_and_unlisted_with_generation() {
        use std::cell::Cell;
        let root = b"a serialized root signature".as_slice();
        let named = |places: &[u8]| super::super::blobs::name("compute", &[root, places].concat(), &[b"code"], "");
        let tag = |places: &[u32]| {
            let mut bytes = b"sampler places".to_vec();
            bytes.extend(GENERATION.to_le_bytes());
            places.iter().for_each(|p| bytes.extend(p.to_le_bytes()));
            bytes
        };
        let run_id = 0x0123_4567_89ab_cdef_0011_2233_4455_6677u128;
        let runs = Cell::new(0);
        let run = || {
            runs.set(runs.get() + 1);
            run_id
        };
        let made_now = Cell::new(0);
        let mut made = TITLE.to_vec();

        for (i, w) in TITLE.iter().enumerate() {
            let now = places_in(&TITLE, &mut made, &[sampler(w)], run, |_| made_now.set(made_now.get() + 1));
            assert_eq!(now, tag(&[i as u32]));
        }
        let two = places_in(&TITLE, &mut made, &[sampler(&TITLE[3]), sampler(&TITLE[5])], run, |_| unreachable!());
        assert_eq!(two, tag(&[3, 5]));
        assert_eq!((runs.get(), made_now.get(), made.len()), (0, 0, TITLE.len()));

        let mut other = TITLE[0];
        other[4] = 0.25f32.to_bits();
        let first = places_in(&TITLE, &mut made, &[sampler(&TITLE[2]), sampler(&other)], run, |w| {
            assert_eq!(*w, other);
            made_now.set(made_now.get() + 1);
        });
        let mut own = tag(&[2, TITLE.len() as u32]);
        own.extend(run_id.to_le_bytes());
        assert_eq!(first, own);
        assert_eq!((runs.get(), made_now.get(), made.len(), made[TITLE.len()]), (1, 1, TITLE.len() + 1, other));
        assert!(places_in(&TITLE, &mut made, &[], run, |_| unreachable!()).is_empty());
        assert_eq!(named(&[]), super::super::blobs::name("compute", root, &[b"code"], ""));
    }

    /// A sampler outside [`TITLE`], told apart by its least LOD.
    fn other(n: u32) -> Words {
        [0x15, 3, 3, 3, 0, 1, 1, 0, n, 0x4140_0000]
    }

    #[test]
    fn every_run_is_the_title_then_the_lists_others_each_once() {
        assert_eq!(every_run(&[]), TITLE);
        // A list may hold the title's samplers too, in the order met.
        let listed = [other(1), TITLE[3], other(2), TITLE[0], other(1)];
        assert_eq!(every_run(&listed), [&TITLE[..], &[other(1), other(2)]].concat());
    }

    #[test]
    fn a_listed_sampler_has_its_place_from_the_start_of_every_run() {
        let order = every_run(&[other(1), other(2)]);
        let mut made = order.clone();
        let name = places_in(&order, &mut made, &[sampler(&other(2)), sampler(&TITLE[4])], || unreachable!(), |_| unreachable!());
        let mut expected = b"sampler places".to_vec();
        expected.extend(GENERATION.to_le_bytes());
        expected.extend((TITLE.len() as u32 + 1).to_le_bytes());
        expected.extend(4u32.to_le_bytes());
        assert_eq!(name, expected);
        assert_eq!(made, order);
    }

    #[test]
    fn wine_orders_on_every_gpu_native_windows_on_nvidia_only() {
        assert_eq!(method(true, || false), Some(Method::Pipeline));
        assert_eq!(method(true, || true), Some(Method::Pipeline));
        assert_eq!(method(false, || true), Some(Method::RootSignature));
        assert_eq!(method(false, || false), None);
    }

    #[test]
    fn the_wine_identity_is_the_orders() {
        assert_eq!(identity_of(&every_run(&[])), b"title places");
        let one = identity_of(&every_run(&[other(1)]));
        assert_ne!(one, b"title places");
        assert_ne!(one, identity_of(&every_run(&[other(2)])));
        assert_ne!(one, identity_of(&every_run(&[other(1), other(2)])));
    }
}
