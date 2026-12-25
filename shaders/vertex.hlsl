VSOut VSMain(uint vid : SV_VertexID, uint instance : SV_InstanceID)
{
    VSOut o;
    float2 pix;
    if (instance == 0u)
    {
        if (vid == 0u)      pix = quadCorners01.xy;
        else if (vid == 1u) pix = quadCorners01.zw;
        else if (vid == 2u) pix = quadCorners23.xy;
        else                pix = quadCorners23.zw;
        o.pixPx = pix;
        o.spark = 0.0;
    }
    else
    {
        float4 seg = sparkSegments[instance - 1u];
        float2 style = sparkStyles[instance - 1u].xy;
        float halfLen = max(length(seg.zw), 0.001);
        float2 axis = seg.zw / halfLen;
        float2 corner = float2((vid & 1u) ? 1 : -1, (vid & 2u) ? 1 : -1);
        float2 offset = corner * (float2(halfLen, 0) + 3.0 * style.x + 1.0);
        pix = seg.xy + axis * offset.x + float2(-axis.y, axis.x) * offset.y;
        o.pixPx = offset;
        o.spark = float3(halfLen, style);
    }

    float2 ndc;
    ndc.x = (pix.x / viewportOriginSize.z) * 2.0 - 1.0;
    ndc.y = 1.0 - (pix.y / viewportOriginSize.w) * 2.0;

    o.posH = float4(ndc, 0.0, 1.0);
    return o;
}
