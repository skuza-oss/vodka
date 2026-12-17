// NoDXR experiment. AO estimates shelter, not wall visibility.
// Filter only blue-dominant sky light on upward-facing surfaces.
// Keep the diffuse probes, material color and exposure path independent.
float3 ham_filter_sky(float3 sky, float visibility, float normalZ)
{
    float excess = max(0.0f, sky.b - max(sky.r, sky.g));
    float blue = saturate(excess / max(sky.b, 1e-5f));
    float shelter = 1.0f - saturate(visibility);
    float weight = saturate(normalZ) * blue * (0.45f + 0.50f * shelter);
    float luma = dot(sky, float3(0.2126f, 0.7152f, 0.0722f));
    return lerp(sky, luma.xxx, weight);
}
