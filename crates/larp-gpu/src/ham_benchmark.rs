use crate::host::{compile, offline_host, root_signature_from_params};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{Interface, s};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const FRAMES: u32 = 300;

const SHADER: &str = r#"
float4 VSMain(uint id : SV_VertexID) : SV_Position {
    return float4(
        float(id & 1) * 4.0 - 1.0,
        float(id >> 1) * 4.0 - 1.0,
        0.0, 1.0
    );
}

float4 PSMain(float4 pos : SV_Position) : SV_Target {
    float2 uv = pos.xy / float2(1280.0, 720.0);
    float v = sin(uv.x * 40.0) * cos(uv.y * 40.0);
    return float4(uv.x, uv.y, v * 0.5 + 0.5, 1.0);
}
"#;

pub fn ham_gpu_benchmark() -> Result<(), String> {
    println!("\n=== HAM VODKA LITE GPU BENCHMARK v0.1 ===");

    run_benchmark().map_err(|e| e.to_string())
}

fn run_benchmark() -> windows::core::Result<()> {
    let host = offline_host().ok_or_else(windows::core::Error::empty)?;

    let device = &host.device;

    println!("D3D12: OK");
    println!("Resolution: {}x{}", WIDTH, HEIGHT);
    println!("Render passes: {}", FRAMES);
    println!("Ray Tracing: OFF");
    println!("FSR: OFF");

    let vs = compile(SHADER, s!("VSMain"), s!("vs_5_1"))?;
    let ps = compile(SHADER, s!("PSMain"), s!("ps_5_1"))?;

    println!("Shaders: OK");

    let root = root_signature_from_params(device, &[])?;

    unsafe {
        let code = |bytes: &[u8]| D3D12_SHADER_BYTECODE {
            pShaderBytecode: bytes.as_ptr().cast(),
            BytecodeLength: bytes.len(),
        };

        let mut blend = D3D12_BLEND_DESC::default();

        blend.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
            SrcBlend: D3D12_BLEND_ONE,
            DestBlend: D3D12_BLEND_ZERO,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ONE,
            DestBlendAlpha: D3D12_BLEND_ZERO,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            LogicOp: D3D12_LOGIC_OP_NOOP,
            RenderTargetWriteMask: 15,
            ..Default::default()
        };

        let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            VS: code(&vs),
            PS: code(&ps),
            BlendState: blend,
            SampleMask: u32::MAX,

            RasterizerState: D3D12_RASTERIZER_DESC {
                FillMode: D3D12_FILL_MODE_SOLID,
                CullMode: D3D12_CULL_MODE_NONE,
                DepthClipEnable: true.into(),
                ..Default::default()
            },

            DepthStencilState: D3D12_DEPTH_STENCIL_DESC {
                DepthEnable: false.into(),
                DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ZERO,
                DepthFunc: D3D12_COMPARISON_FUNC_ALWAYS,
                ..Default::default()
            },

            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,

            NumRenderTargets: 1,

            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },

            ..Default::default()
        };

        desc.RTVFormats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;

        let pipeline: ID3D12PipelineState = device.CreateGraphicsPipelineState(&desc)?;

        println!("Graphics Pipeline: OK");

        let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
            Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
            ..Default::default()
        })?;

        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };

        let texture_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: WIDTH as u64,
            Height: HEIGHT,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..Default::default()
        };

        let mut texture: Option<ID3D12Resource> = None;

        device.CreateCommittedResource(
            &heap,
            D3D12_HEAP_FLAG_NONE,
            &texture_desc,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            None,
            &mut texture,
        )?;

        let texture = texture.ok_or_else(windows::core::Error::empty)?;

        let rtv_heap: ID3D12DescriptorHeap =
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                NumDescriptors: 1,
                ..Default::default()
            })?;

        let rtv = rtv_heap.GetCPUDescriptorHandleForHeapStart();

        device.CreateRenderTargetView(&texture, None, rtv);

        println!("Render Target: OK");

        let allocator: ID3D12CommandAllocator =
            device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;

        let list: ID3D12GraphicsCommandList =
            device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, &pipeline)?;

        list.SetGraphicsRootSignature(&root);
        list.SetPipelineState(&pipeline);

        list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);

        list.OMSetRenderTargets(1, Some(&rtv), false, None);

        list.RSSetViewports(&[D3D12_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: WIDTH as f32,
            Height: HEIGHT as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        }]);

        list.RSSetScissorRects(&[RECT {
            left: 0,
            top: 0,
            right: WIDTH as i32,
            bottom: HEIGHT as i32,
        }]);

        for _ in 0..FRAMES {
            list.ClearRenderTargetView(rtv, &[0.0, 0.0, 0.0, 1.0], None);

            list.DrawInstanced(3, 1, 0, 0);
        }

        list.Close()?;

        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;

        println!("Running benchmark...");

        let start = Instant::now();

        queue.ExecuteCommandLists(&[Some(list.cast()?)]);

        queue.Signal(&fence, 1)?;

        loop {
            let completed = fence.GetCompletedValue();

            if completed == u64::MAX {
                device.GetDeviceRemovedReason()?;
                return Err(windows::core::Error::empty());
            }

            if completed >= 1 {
                break;
            }

            if start.elapsed() > Duration::from_secs(30) {
                println!("ERROR: GPU timeout");
                std::process::exit(1);
            }

            std::thread::sleep(Duration::from_millis(1));
        }

        device.GetDeviceRemovedReason()?;

        let elapsed = start.elapsed().as_secs_f64();
        let passes_per_second = FRAMES as f64 / elapsed;
        let average_ms = elapsed * 1000.0 / FRAMES as f64;

        println!("\n=== BENCHMARK RESULTS ===");
        println!("Resolution: {}x{}", WIDTH, HEIGHT);
        println!("Completed passes: {}", FRAMES);
        println!("Total time: {:.3} seconds", elapsed);
        println!("Average pass time: {:.3} ms", average_ms);
        println!("Render passes/sec: {:.2}", passes_per_second);
        println!("GPU execution: OK");
        println!("=========================");
    }

    Ok(())
}
