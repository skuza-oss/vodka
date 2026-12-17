// Local-light visibility only. The original ray runs last and supplies all
// non-visibility outputs, including hit metadata. The extra directions must
// never terminate the original ray or allocate additional atlas slots.
uint local_shadow_seed(uint seed, uint tap)
{
    // Opposite and quarter turns around the center of the two 8-bit axes.
    // Keep the high bits used by the original ray generator.
    uint x = seed & 255u;
    uint y = (seed >> 8u) & 255u;
    uint high = seed & 0xffff0000u;
    if (tap == 0u) return seed ^ 0xffffu;
    if (tap == 1u) return high | (255u - y) | (x << 8u);
    if (tap == 2u) return high | y | ((255u - x) << 8u);
    return seed;
}

void local_shadow_limit(inout float x, inout float y, float projectedUnit)
{
    // Limit excessive footprints in projection space. Scale both axes equally
    // and keep at least 12% of the original radius for very large emitters.
    float major = max(x, y);
    if (isfinite(projectedUnit) && projectedUnit > 1e-7f && major > 0.0f)
    {
        float ratio = clamp(projectedUnit * 12.0f / major, 0.12f, 1.0f);
        x *= ratio;
        y *= ratio;
    }
}

void local_shadow_add(float visibility, inout float sum, inout uint count)
{
    if (isfinite(visibility) && visibility >= 0.0f && visibility <= 1.0f)
    {
        sum += visibility;
        ++count;
    }
}

// The original ray runs last. Preserve its bits (including invalid sentinels)
// if a probe exited early or any visibility was invalid.
uint local_shadow_resolve(uint original, float sum, uint count)
{
    return count == 4u ? asuint(saturate(0.25f * sum)) : original;
}

// A measured pixel takes the current value, without temporal smoothing,
// even if only the original ray survived. Untraced pixels keep their history path.
static const float LOCAL_SHADOW_CURRENT_WEIGHT = 1.0f;
