// Run from the repository root. Validate PSO creation only, never dispatch
// a kernel without the title's resources. The test signature is a superset
// of the miss kernels' PSV bindings, not the title's per-program signature.
#include <windows.h>
#include <d3d12.h>
#include <dxgi1_6.h>
#include <wrl/client.h>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <vector>

using Microsoft::WRL::ComPtr;
namespace fs = std::filesystem;
extern "C" {
__declspec(dllexport) extern const UINT D3D12SDKVersion = 620;
__declspec(dllexport) extern const char* D3D12SDKPath = ".\\D3D12\\";
}

int main(int argc, char** argv) {
    const bool baseline = argc == 2 && std::string(argv[1]) == "--baseline";
    const bool probes = argc == 2 && std::string(argv[1]) == "--probes";
    const bool sky = argc == 2 && std::string(argv[1]) == "--sky";
    const bool temporal = argc == 2 && std::string(argv[1]) == "--temporal";
    const bool indirect = argc == 2 && std::string(argv[1]) == "--indirect";
    const bool interior = argc == 2 && std::string(argv[1]) == "--interior";
    const bool combined = argc == 2 && std::string(argv[1]) == "--combined";
    if (argc > 1 && !baseline && !probes && !sky && !temporal && !indirect && !combined && !interior) return 8;
    ComPtr<IDXGIFactory4> factory;
    if (FAILED(CreateDXGIFactory1(IID_PPV_ARGS(&factory)))) return 1;
    ComPtr<ID3D12Device> device;
    for (UINT i = 0; ; ++i) {
        ComPtr<IDXGIAdapter1> adapter;
        if (FAILED(factory->EnumAdapters1(i, &adapter))) return 2;
        DXGI_ADAPTER_DESC1 desc{};
        if (FAILED(adapter->GetDesc1(&desc)) || desc.VendorId != 0x10de) continue;
        std::wcout << desc.Description << std::endl;
        if (FAILED(D3D12CreateDevice(adapter.Get(), D3D_FEATURE_LEVEL_12_0, IID_PPV_ARGS(&device)))) return 3;
        break;
    }
    D3D12_ROOT_PARAMETER params[10]{};
    params[0].ParameterType = D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;
    params[0].Constants = {0, 0, 44};
    UINT index = 1;
    for (UINT slot : {252u, 253u, 255u}) {
        params[index].ParameterType = D3D12_ROOT_PARAMETER_TYPE_SRV;
        params[index++].Descriptor = {slot, 1};
    }
    if (baseline) {
        for (UINT slot : {248u, 249u, 250u}) {
            params[index].ParameterType = D3D12_ROOT_PARAMETER_TYPE_SRV;
            params[index++].Descriptor = {slot, 1};
        }
        for (UINT slot : {248u, 249u, 254u}) {
            params[index].ParameterType = D3D12_ROOT_PARAMETER_TYPE_UAV;
            params[index++].Descriptor = {slot, 1};
        }
    }
    D3D12_STATIC_SAMPLER_DESC samplers[4]{};
    for (UINT i = 0; i < 4; ++i) {
        auto& s = samplers[i];
        s.ShaderRegister = i;
        s.AddressU = s.AddressV = s.AddressW = D3D12_TEXTURE_ADDRESS_MODE_CLAMP;
        s.MaxAnisotropy = 1;
        s.ComparisonFunc = D3D12_COMPARISON_FUNC_ALWAYS;
        s.MaxLOD = D3D12_FLOAT32_MAX;
    }
    D3D12_ROOT_SIGNATURE_DESC desc{index, params, 4, samplers,
        D3D12_ROOT_SIGNATURE_FLAG_CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED |
        D3D12_ROOT_SIGNATURE_FLAG_SAMPLER_HEAP_DIRECTLY_INDEXED};
    ComPtr<ID3DBlob> blob, error;
    if (FAILED(D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &blob, &error))) return 4;
    ComPtr<ID3D12RootSignature> root;
    if (FAILED(device->CreateRootSignature(0, blob->GetBufferPointer(), blob->GetBufferSize(),
                                          IID_PPV_ARGS(&root)))) return 5;
    int passed = 0, failed = 0;
    std::vector<fs::path> files;
    if (indirect) {
        for (const auto dir : {"target/ham8/sky", "target/ham11/fill", "target/ham11/glint", "target/ham11/combined"})
            files.push_back(fs::path(dir) / "ham-no-dxr" / "34fb51b8a0312e82.compute.dxil");
    } else if (temporal) {
        for (const auto dir : {"target/ham8/sky", "target/ham10/temporal"})
            files.push_back(fs::path(dir) / "ham-no-dxr" / "34fb51b8a0312e82.compute.dxil");
    } else if (probes || sky) {
        const auto modes = sky ? std::vector<std::string>{"sky", "control", "nosky"}
                               : std::vector<std::string>{"balanced", "lean"};
        for (const auto& mode : modes) {
            for (auto name : {"2dc364df5d3278b8.compute.dxil", "940c2635dc1312f4.compute.dxil"})
                files.push_back(fs::path(sky ? "target/ham8" : "target/ham7") / mode / "ham-no-dxr" / name);
        }
    } else {
        auto dir = interior ? "target/ham20/interior/ham-no-dxr" :
                   combined ? "target/ham11/combined/ham-no-dxr" :
                   baseline ? "target/ham/shader-replace" : "target/ham6/ham-no-dxr";
        for (auto& file : fs::directory_iterator("shaders/replace")) {
            if (file.path().extension() == ".views")
                files.push_back(fs::path(dir) / file.path().filename().replace_extension(".dxil"));
        }
        if ((combined || interior) && files.size() != 64) return 9;
    }
    for (const auto& name : files) {
        std::ifstream input(name, std::ios::binary);
        std::vector<char> dxil((std::istreambuf_iterator<char>(input)), {});
        if (dxil.empty()) return 6;
        D3D12_COMPUTE_PIPELINE_STATE_DESC pso{};
        pso.pRootSignature = root.Get();
        pso.CS = {dxil.data(), dxil.size()};
        ComPtr<ID3D12PipelineState> pipeline;
        HRESULT result = device->CreateComputePipelineState(&pso, IID_PPV_ARGS(&pipeline));
        if (FAILED(result)) {
            std::cerr << name << " HRESULT " << std::hex << result << std::endl;
            ++failed;
        } else {
            ++passed;
        }
    }
    std::wcout << passed << " created, " << failed << " failed" << std::endl;
    return passed && !failed ? 0 : 7;
}
