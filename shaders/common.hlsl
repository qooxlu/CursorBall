cbuffer FrameCB : register(b0)
{
    float4 viewportOriginSize; // xy = monitor origin (virtual px), zw = monitor size (px)
    float4 quadCorners01;      // xy = OBB/AABB corner 0 (local px), zw = corner 1 (local px)
    float4 quadCorners23;      // xy = OBB/AABB corner 2 (local px), zw = corner 3 (local px)
    float4 trailBounds;        // xy = trail min local px, zw = trail max local px
    float4 headState;          // xy = head local px, z = velocity morph [0..1], w = arrowAngle (rad)
    float4 geomParams;         // x = cursorSizePx, y = trailHeadRadiusPx, z = dpiScale, w = showCursor (0 or 1)
    float4 clickState;         // x = clickScale, y = clickPulse [0..1], zw = clickPos local px
    float4 styleParams;        // x = trailPeakOpacity, y = glowBoost, z = trailCount, w = masterOpacity [0..1]
    float4 shapeState;         // x = prevShape, y = currShape, z = shapeBlend [0..1], w = curveSpin [-1..1]
    float4 variantParams;      // x = cursorStyle (0..3), y = trailStyle (0..4), z = timeSec, w = speed heat [0..1]

    float4 arrowFillColor;     // rgba
    float4 arrowRimColor;      // rgba
    float4 arrowShadowColor;   // rgba
    float4 trailCoreColor;     // rgb = trail color, a = color mode (fixed/rainbow/random: 0/1/2)
    float4 trailEdgeColor;     // rgba
    float4 slashParams;        // xy = unit tangent, z = blade intensity, w = fluid animation time

    float4 trailNodes[128];    // xy = local px, z = radius px, w = normalized alpha [0..1]
    float4 sparkSegments[32];  // xy = center, zw = half-length vector
    float4 sparkStyles[32];    // x = radius, y = fading brightness
};

static const float PI = 3.14159265359;

struct VSOut
{
    float4 posH  : SV_POSITION;
    float2 pixPx : TEXCOORD0;
    nointerpolation float3 spark : TEXCOORD1; // half-length, radius, brightness
};
