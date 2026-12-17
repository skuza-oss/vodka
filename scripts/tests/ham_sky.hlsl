#include "../../shaders/replace/ham_sky.hlsli"

#include "../../crates/larp-gpu/src/ham_sdr.hlsli"
#define HAM_INTERIOR 1
#include "../../shaders/replace/ham_indirect.hlsli"

RWStructuredBuffer<float3> output : register(u0);

[numthreads(64, 1, 1)]
void main(uint index : SV_DispatchThreadID)
{
    if (index >= 21248)
    {
        uint n = index - 21248;
        float3 rgb = float3(n & 15, (n >> 4) & 15, (n >> 8) & 15) / 15.0f;
        output[index] = n < 4096 ? ham_interior(rgb, 0.87f, 0.58f)
                                 : ham_interior(rgb, 0.68f, 0.0f);
        return;
    }
    if (index >= 16640)
    {
        uint n = index - 16640;
        float x = float(n & 255) / 255.0f;
        if (n < 4096)
            output[index] = ham_sdr_clear(float3(n & 15, (n >> 4) & 15, (n >> 8) & 15) / 15.0f);
        else if (n < 4352)
            output[index] = ham_sdr_clear(x.xxx);
        else
        {
            // Independent inputs like ddx/ddy in the pixel shader. FXC folds
            // abs(float2(-x, x)) to a signed pair for the same scalar x.
            float falling = (20992.0f - float(index)) / 255.0f;
            output[index] = float3(ham_edge_mix(float2(x, 0)), ham_edge_mix(float2(x, x)),
                                   ham_edge_mix(float2(falling, x)));
        }
        return;
    }
    if (index >= 8448)
    {
        uint i = index - 8448;
        if (i < 4096)
        {
            float3 light = float3(i & 15, (i >> 4) & 15, (i >> 8) & 15) / 32.0f;
            output[index] = ham_shadow_fill(light);
        }
        else
        {
            float3 light = float3(1.0f, 0.5f, 0.25f);
            float old = float(i & 15) / 15.0f;
            float roughness = float((i >> 4) & 15) / 15.0f;
            float confidence = float((i >> 8) & 15) / 15.0f;
            output[index] = ham_limit_glint(light, light * old, roughness, confidence);
        }
        return;
    }
    if (index >= 4096)
    {
        float3 color = float3(index & 15, (index >> 4) & 15, (index >> 8) & 15) / 15.0f;
        float gray = (index & 255) / 255.0f;
        output[index] = ham_sdr_curve(index >= 8192 ? gray.xxx : color);
        return;
    }
    // 8 levels per channel, four visibility values, two hemisphere extremes.
    float3 rgb = float3(index & 7, (index >> 3) & 7, (index >> 6) & 7);
    float visibility = ((index >> 9) & 3) / 3.0f;
    float normalZ = index >= 2048 ? 1.0f : -1.0f;
    output[index] = ham_filter_sky(rgb, visibility, normalZ);
}
