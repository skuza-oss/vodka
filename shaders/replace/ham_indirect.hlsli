// HAM 1.1. Work in the current exposure domain, before temporal blending.
// A low diffuse signal is a proxy for shadow, not a visibility test.
float3 ham_shadow_fill(float3 light)
{
    float3 rgb = max(light, 0.0f);
    float y = dot(rgb, float3(0.2126f, 0.7152f, 0.0722f));
    float shadow = 1.0f - smoothstep(0.0f, 0.24f, y);
    float peak = max(rgb.r, max(rgb.g, rgb.b));
    // Require both blue and a green deficit. Avoid warming amber lamps.
    float violet = saturate((rgb.b - rgb.g) / max(peak, 1e-5f));
    float neutral = 0.70f * shadow * violet;
    // Preserve black and keep highlights unchanged. Don't apply to history.
    return lerp(rgb, y.xxx, neutral) + (0.32f * shadow * y).xxx;
}

// Reduce isolated positive outliers on rough surfaces only when reprojection
// has strong support. Never brighten dark samples or resample neighbors.
float3 ham_limit_glint(float3 current, float3 previous, float roughness, float confidence)
{
    float peak = max(current.r, max(current.g, current.b));
    float oldPeak = max(previous.r, max(previous.g, previous.b));
    float limit = 2.5f * max(oldPeak, 0.0f) + 0.12f;
    float excess = saturate((peak - limit) / max(peak, 1e-5f));
    float weight = smoothstep(0.35f, 0.85f, roughness) * smoothstep(0.4f, 0.9f, confidence);
    return current * (1.0f - 0.55f * weight * excess);
}

#if HAM_INTERIOR
// Only affect the current sample. Preserve luminance when neutralizing
// excess blue. A roughness mask keeps sharp reflections intact.
float3 ham_interior(float3 light, float strength, float fill)
{
    float3 rgb = max(light, 0.0f);
    float y = dot(rgb, float3(0.2126f, 0.7152f, 0.0722f));
    float peak = max(rgb.r, max(rgb.g, rgb.b));
    float blue = smoothstep(0.04f, 0.65f, (rgb.b - rgb.g) / max(peak, 1e-5f));
    float shadow = 1.0f - smoothstep(0.0f, 0.36f, y);
    return lerp(rgb, y.xxx, strength * blue) + (fill * shadow * y).xxx;
}
#endif
