// Only one UAV survives constant folding. Use the same resolve as all six ray sites.
#include "local_shadow_sampling.hlsli"

RWByteAddressBuffer shadowPassed : register(u0);
RWByteAddressBuffer shadowFailed : register(u1);

[numthreads(1, 1, 1)]
void main()
{
    uint mean = local_shadow_resolve(asuint(1.0f), 0.0f + 0.25f + 0.5f + 1.0f, 4u);
    // Three valid taps and a rejected visibility must keep the original ray.
    float sum = 2.25f;
    uint count = 3u;
    local_shadow_add(-1.0f, sum, count);
    uint fallback = local_shadow_resolve(asuint(0.25f), sum, count);
    uint invalid = local_shadow_resolve(0xffffffffu, 0.0f, 0u);
    if (LOCAL_SHADOW_CURRENT_WEIGHT == 1.0f && mean == asuint(0.4375f) &&
        fallback == asuint(0.25f) && invalid == 0xffffffffu)
        shadowPassed.Store(0, mean);
    else
        shadowFailed.Store(0, fallback);
}
