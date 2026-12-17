// Standalone D3D11 numerical check of the same HLSL helper used by FinalGather.
// Run from repository root. No title resources or game processes are involved.
#include <d3d11.h>
#include <d3dcompiler.h>
#include <wrl/client.h>
#include <cmath>
#include <iostream>

using Microsoft::WRL::ComPtr;
#define CHECK(expr) do { HRESULT hr = (expr); if (FAILED(hr)) { \
    std::cerr << #expr << " failed " << std::hex << hr << '\n'; return 1; } } while (0)

struct RGB {
    float r, g, b;
    float luma() const { return r * .2126f + g * .7152f + b * .0722f; }
};

int main() {
    constexpr UINT count = 16640 + 4096 + 256 + 256 + 8192;
    ComPtr<ID3D11Device> device;
    ComPtr<ID3D11DeviceContext> ctx;
    CHECK(D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, nullptr, 0,
                            D3D11_SDK_VERSION, &device, nullptr, &ctx));
    ComPtr<IDXGIDevice> dxgi;
    ComPtr<IDXGIAdapter> adapter;
    DXGI_ADAPTER_DESC info{};
    CHECK(device.As(&dxgi));
    CHECK(dxgi->GetAdapter(&adapter));
    CHECK(adapter->GetDesc(&info));
    std::wcout << info.Description << std::endl;
    ComPtr<ID3DBlob> code, errors;
    HRESULT status = D3DCompileFromFile(L"scripts/tests/ham_sky.hlsl", nullptr,
        D3D_COMPILE_STANDARD_FILE_INCLUDE, "main", "cs_5_0",
        D3DCOMPILE_WARNINGS_ARE_ERRORS | D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &code, &errors);
    if (errors) std::cerr << static_cast<const char*>(errors->GetBufferPointer());
    CHECK(status);
    ComPtr<ID3D11ComputeShader> shader;
    CHECK(device->CreateComputeShader(code->GetBufferPointer(), code->GetBufferSize(), nullptr, &shader));
    ComPtr<ID3D11Buffer> gpu, readback;
    D3D11_BUFFER_DESC desc{count * sizeof(RGB), D3D11_USAGE_DEFAULT, D3D11_BIND_UNORDERED_ACCESS,
                           0, D3D11_RESOURCE_MISC_BUFFER_STRUCTURED, sizeof(RGB)};
    CHECK(device->CreateBuffer(&desc, nullptr, &gpu));
    ComPtr<ID3D11UnorderedAccessView> uav;
    CHECK(device->CreateUnorderedAccessView(gpu.Get(), nullptr, &uav));
    desc = {count * sizeof(RGB), D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ, 0, 0};
    CHECK(device->CreateBuffer(&desc, nullptr, &readback));
    ctx->CSSetShader(shader.Get(), nullptr, 0);
    ctx->CSSetUnorderedAccessViews(0, 1, uav.GetAddressOf(), nullptr);
    ctx->Dispatch(count / 64, 1, 1);
    ctx->CopyResource(readback.Get(), gpu.Get());
    D3D11_MAPPED_SUBRESOURCE mapped{};
    CHECK(ctx->Map(readback.Get(), 0, D3D11_MAP_READ, 0, &mapped));
    auto out = static_cast<const RGB*>(mapped.pData);
    unsigned failures = 0, filtered = 0;
    for (UINT i = 0; i < 4096; ++i) {
        RGB in{float(i & 7), float((i >> 3) & 7), float((i >> 6) & 7)};
        RGB got = out[i];
        bool ok = std::abs(in.luma() - got.luma()) < 0.00001f;
        if (i >= 2048 && in.b > in.r && in.b > in.g) {
            ++filtered;
            ok &= got.b < in.b && got.b >= got.r && got.b >= got.g;
            if ((i & 1536) != 0) ok &= got.b > out[i - 512].b;
        } else {
            ok &= got.r == in.r && got.g == in.g && got.b == in.b;
        }
        if (!ok) ++failures;
    }
    for (UINT i = 4096; i < 8192; ++i) {
        RGB in{float(i & 15) / 15, float((i >> 4) & 15) / 15, float((i >> 8) & 15) / 15};
        RGB got = out[i];
        const auto valid = [](float x) { return x >= 0.0f && x <= 1.0f; };
        bool ok = valid(got.r) && valid(got.g) && valid(got.b);
        ok &= std::abs(in.r * got.g - in.g * got.r) < 1e-6f;
        ok &= std::abs(in.r * got.b - in.b * got.r) < 1e-6f;
        ok &= std::abs(in.b * got.g - in.g * got.b) < 1e-6f;
        if (!ok) ++failures;
    }
    for (UINT i = 8192; i < 8448; ++i) {
        RGB got = out[i];
        float x = float(i - 8192) / 255;
        bool ok = got.r == got.g && got.g == got.b;
        if (i == 8192) ok &= got.r == 0;
        else ok &= got.r > out[i - 1].r;
        if (x > 0 && x < 0.5f) ok &= got.r > x;
        if (x > 0.8f) ok &= got.r < x;
        if (i == 8447) ok &= std::abs(got.r - 0.95f) < 1e-6f;
        if (!ok) ++failures;
    }
    unsigned raised = 0, attenuated = 0;
    for (UINT i = 0; i < 4096; ++i) {
        RGB in{float(i & 15) / 32, float((i >> 4) & 15) / 32, float((i >> 8) & 15) / 32};
        RGB got = out[8448 + i];
        bool ok = got.luma() >= in.luma() - 1e-6f && got.luma() <= 1.32f * in.luma() + 1e-6f;
        if (in.luma() >= .24f || i == 0)
            ok &= got.r == in.r && got.g == in.g && got.b == in.b;
        if (in.luma() > 0 && in.luma() < .20f) {
            ++raised;
            ok &= got.luma() > in.luma();
            if (in.b > in.g) ok &= got.b - got.g < in.b - in.g;
        }
        RGB spec = out[12544 + i];
        ok &= spec.r >= .45f && spec.r <= 1.0f && spec.g == .5f * spec.r && spec.b == .25f * spec.r;
        if ((i & 15) >= 6 || ((i >> 4) & 15) <= 5 || (i >> 8) <= 6)
            ok &= spec.r == 1.0f;
        if ((i & 15) < 5 && ((i >> 4) & 15) >= 6 && (i >> 8) >= 7) {
            ++attenuated;
            ok &= spec.r < 1.0f;
        }
        if (!ok) ++failures;
    }
    for (UINT i = 0; i < 4096; ++i) {
        RGB in{float(i & 15) / 15, float((i >> 4) & 15) / 15, float((i >> 8) & 15) / 15};
        RGB got = out[16640 + i];
        const auto valid = [](float x) { return x >= 0.0f && x <= 1.0f; };
        bool ok = valid(got.r) && valid(got.g) && valid(got.b);
        ok &= std::abs(in.r * got.g - in.g * got.r) < 1e-6f;
        ok &= std::abs(in.r * got.b - in.b * got.r) < 1e-6f;
        ok &= std::abs(in.b * got.g - in.g * got.b) < 1e-6f;
        if (!ok) ++failures;
    }
    for (UINT i = 0; i < 256; ++i) {
        RGB got = out[20736 + i], edge = out[20992 + i];
        bool ok = got.r == got.g && got.g == got.b;
        ok &= i == 0 ? got.r == 0 : got.r > out[20736 + i - 1].r;
        if (i > 0 && i <= 64) ok &= got.r > 1.2f * out[8192 + i].r;
        if (i == 255) ok &= std::abs(got.r - 0.95f) < 1e-6f;
        const double t = std::fmin(1.0, std::fmax(0.0, (i / 255.0 - 0.025) / 0.115));
        const double expected = 0.42 * t * t * (3 - 2 * t);
        ok &= edge.r == 0 && std::abs(edge.g - expected) < 1e-6 && std::abs(edge.b - expected) < 1e-6;
        if (i < 6) ok &= edge.g == 0;
        if (i > 36) ok &= edge.g > 0.41f;
        if (!ok) {
            if (failures < 5 || i == 255)
                std::cerr << "gray " << i << " value " << got.r << " edge "
                          << edge.r << " " << edge.g << " " << edge.b << '\n';
            ++failures;
        }
    }
    for (UINT i = 0; i < 4096; ++i) {
        RGB in{float(i & 15) / 15, float((i >> 4) & 15) / 15, float(i >> 8) / 15};
        RGB diff = out[21248 + i], spec = out[25344 + i];
        bool ok = std::abs(spec.luma() - in.luma()) < 1e-5f;
        ok &= diff.luma() >= in.luma() - 1e-5f && diff.luma() <= 1.58f * in.luma() + 1e-5f;
        if (in.luma() > 0 && in.luma() < .18f) ok &= diff.luma() > 1.28f * in.luma();
        if (in.b <= in.g) {
            // GPU division by 15 may use a rounded reciprocal.
            ok &= std::abs(spec.r - in.r) < 1e-7f && std::abs(spec.g - in.g) < 1e-7f
                  && std::abs(spec.b - in.b) < 1e-7f;
            ok &= std::abs((diff.b - diff.g) - (in.b - in.g)) < 1e-5f;
        } else {
            ok &= diff.b - diff.g < in.b - in.g && spec.b - spec.g < in.b - in.g;
        }
        if (!ok) {
            if (failures < 5) std::cerr << i << " spec error " << spec.r-in.r << " " << spec.g-in.g
                << " " << spec.b-in.b << " diffuse " << diff.luma() << " input " << in.luma() << std::endl;
            ++failures;
        }
    }
    ctx->Unmap(readback.Get(), 0);
    std::wcout << count << L" samples, " << filtered << L" sky, " << raised << L" shadow checks, "
               << attenuated << L" glint checks, " << failures << L" failures\n";
    return failures ? 2 : 0;
}
