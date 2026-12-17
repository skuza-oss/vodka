// SDR code values, after the title's tonemapping. A common RGB gain
// preserves hue and leaves black at zero. The peak bounds the output.
float3 ham_sdr_curve(float3 rgb)
{
    float peak = saturate(max(rgb.r, max(rgb.g, rgb.b)));
    float low = 1.0f - peak;
    low *= low;
    float gain = 1.0f + 0.75f * low * low - 0.05f * smoothstep(0.55f, 1.0f, peak);
    return rgb * gain;
}

// Additional lift rolls off before the highlights. Keep a common gain
// across channels, including at the dark end of a saturated gradient.
float3 ham_sdr_clear(float3 rgb)
{
    float peak = saturate(max(rgb.r, max(rgb.g, rgb.b)));
    float low = 1.0f - peak;
    low *= low;
    return ham_sdr_curve(rgb) + rgb * (0.95f * low * low);
}

// Blend along diagonal edges only. Axis-aligned lines and flat patches
// should not lose contrast. The factor never exceeds 0.42.
float ham_edge_mix(float2 gradient)
{
    float2 g = abs(gradient);
    return 0.42f * smoothstep(0.025f, 0.14f, min(g.x, g.y));
}
