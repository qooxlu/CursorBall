float BladeCoverage(float distancePx, float radius, float alpha, float dpi)
{
    // Soft center and feathered shoulders follow the local trail width. Keep a
    // subpixel floor only at the thin end of the taper.
    float width = max(0.42 * dpi, radius * lerp(0.32, 0.97, slashParams.z));
    float profile = 1.0 - smoothstep(0.0, width + 0.35, distancePx);
    return profile * sqrt(saturate(alpha));
}

// Round the leading edge inside the cursor. Only the trailing half stretches
// along the tangent, merging back into the curved spline's highlight.
float4 SlashLight(float2 rel, float blade, float radius, float dpi)
{
    float2 axis = slashParams.xy;
    float along = dot(rel, axis);
    float across = dot(rel, float2(-axis.y, axis.x));
    float scale = min(radius, 7.0 * dpi);
    float2 q = float2(along / (along < 0.0 ? 1.85 : 0.84), across / 0.63) / scale;
    float d2 = dot(q, q);
    float highlight = 1.0 - smoothstep(0.0, 1.0, d2);
    float glow = 1.0 - smoothstep(0.0, 2.2, d2);
    float core = max(blade, highlight);
    float a = (0.86 * core + 0.14 * glow) * slashParams.z;
    float3 rgb = lerp(trailCoreColor.rgb, float3(1,1,1), 0.30 + 0.65 * core);
    return float4(rgb * a, a);
}
