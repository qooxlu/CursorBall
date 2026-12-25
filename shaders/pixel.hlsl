float fluidGlow(float distance, float radius)
{
    return exp(-max(distance, 0.0) / max(radius * 0.48, 1.0)) *
           (1.0 - smoothstep(0.0, radius, distance));
}

float4 PSMain(VSOut inp) : SV_TARGET
{
    float masterOpacity = saturate(styleParams.w);
    if (masterOpacity <= 0.002)
    {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    // Instance zero draws the cursor and trail. Each spark shades only its own
    // small quad, with no particle loop in the full ribbon's pixel shader.
    [branch]
    if (inp.spark.x > 0.0)
    {
        float2 q = inp.pixPx;
        float radius = inp.spark.y;
        // Soft asymmetric dashes with a rounded highlight and a feathered wake.
        float2 axes = float2(inp.spark.x + radius, radius + 0.45);
        q.x += 0.18 * inp.spark.x;
        q.x *= q.x < 0.0 ? 1.08 : 0.94;
        float2 uv = q / axes;
        float core = 1.0 - smoothstep(0.0, 1.0, dot(uv, uv));
        float2 haloUV = q / (axes + 1.7 * radius);
        float halo = 1.0 - smoothstep(0.0, 1.0, dot(haloUV, haloUV));
        float alpha = (0.74 * core + 0.26 * halo) * inp.spark.z * masterOpacity * styleParams.x;
        float3 tint = lerp(trailEdgeColor.rgb, trailCoreColor.rgb, 0.48);
        float3 rgb = lerp(tint, float3(1,1,1), 0.28 + 0.65 * core);
        return float4(rgb * alpha, alpha);
    }

    float2 pix = inp.pixPx;
    float2 head = headState.xy;
    float morph = saturate(headState.z);
    float angle = headState.w;

    float cursorSize = geomParams.x * clickState.x;
    float rHead = geomParams.y;
    float dpi = geomParams.z;
    float showCursor = geomParams.w;

    float heat = variantParams.w;
    float fluidTime = slashParams.w;
    float trailPeakOpacity = saturate(styleParams.x * (1.0 + 1.1 * heat));
    float glowBoost = styleParams.y;
    int trailCount = (int)styleParams.z;

    int prevShape = (int)round(shapeState.x);
    int currShape = (int)round(shapeState.y);
    float shapeBlend = saturate(shapeState.z);
    float curveSpin = shapeState.w;

    int cursorStyle = (int)round(variantParams.x);
    int trailStyle  = (int)round(variantParams.y);
    float timeSec   = variantParams.z;

    float ca = cos(angle);
    float sa = sin(angle);
    float2 fwd = float2(ca, sa);

    float arrowCenterStyle = (cursorStyle >= 2) ? 0.0 : 1.0;
    float prevIsArrow = (prevShape == 0 || prevShape == 9) ? arrowCenterStyle : 0.0;
    float currIsArrow = (currShape == 0 || currShape == 9) ? arrowCenterStyle : 0.0;
    float arrowFactor = lerp(prevIsArrow, currIsArrow, shapeBlend);
    float textFactor = lerp(prevShape == 2 ? 1.0 : 0.0, currShape == 2 ? 1.0 : 0.0, shapeBlend);

    // ---------------------------------------------------------
    // 1. Evaluate unified cursor SDF + offset shadow SDF in a single [loop]
    // ---------------------------------------------------------
    float dCursor = 1e6;
    float dShadow = 1e6;
    float2 rel = pix - head;
    float maxCursorR = cursorSize * 1.55 + 10.0 * dpi;
    bool nearHead = (showCursor > 0.5) && (dot(rel, rel) <= maxCursorR * maxCursorR);
    float cursorPresence = nearHead ? (1.0 - smoothstep(0.08, 0.85 + 0.14 * textFactor, morph)) : 0.0;
    float rimPresence    = nearHead ? (1.0 - smoothstep(0.04, 0.62 + 0.32 * textFactor, morph)) : 0.0;

    [branch]
    if (nearHead)
    {
        float2 shadowOff = float2(0.0, 1.35 * dpi);
        int evalPasses = (cursorPresence > 0.005) ? 2 : 1;
        float sdfOut[2] = { 1e6, 1e6 };
        [loop]
        for (int p = 0; p < evalPasses; ++p)
        {
            float2 pRel = (p == 0) ? rel : (rel - shadowOff);
            sdfOut[p] = EvalUnifiedCursorSDF(
                pRel, cursorSize, rHead, angle, morph,
                prevShape, currShape, shapeBlend, curveSpin, cursorStyle, timeSec);
        }
        dCursor = sdfOut[0];
        dShadow = sdfOut[1];
    }

    // ---------------------------------------------------------
    // 2. Evaluate tapered comet / neon / osu beads / fluid vortex trail field
    // ---------------------------------------------------------
    float trailCoreAlpha = 0.0;
    // Zero on the centerline, one at the edge, independent of DPI and taper.
    float crossTrail = 1.0;
    float trailGlowAlpha = 0.0;
    float dTrailNear = 1e6;
    float trailNearAlpha = 0.0;
    float phaseSum = 0.0;
    float phaseWeight = 0.0;
    float blade = 0.0;

    float aaTrail = max(0.85, 0.95 * dpi);
    float glowScale = (trailStyle == 1) ? 2.15 : ((trailStyle == 4) ? 2.35 : ((trailStyle == 3) ? 0.85 : 1.35));
    float glowRadius = max(3.6 * dpi, rHead * glowScale);
    float dotWeight = showCursor * lerp(
        (prevShape == 0 || prevShape == 9) ? 1.0 : 0.0,
        (currShape == 0 || currShape == 9) ? 1.0 : 0.0, shapeBlend);
    float joinRadius = max(rHead, cursorSize * 0.26);

    float headInset = (showCursor > 0.5)
        ? (1.0 - smoothstep(0.24, 0.86, morph)) * (cursorSize * 0.40) * arrowFactor
        : 0.0;
    if (trailCount >= 2 && headInset > 0.01)
    {
        float totalChord = length(trailNodes[0].xy - trailNodes[min(trailCount - 1, 127)].xy);
        headInset = min(headInset, totalChord * 0.38);
    }
    float headRadScale = (showCursor > 0.5)
        ? lerp(0.58, 1.0, smoothstep(0.10, 0.65, morph))
        : 1.0;

    bool inTrailBox = (trailCount >= 2 && styleParams.x > 0.0) &&
                      (pix.x >= trailBounds.x && pix.x <= trailBounds.z &&
                       pix.y >= trailBounds.y && pix.y <= trailBounds.w);

    [branch]
    if (inTrailBox)
    {
        [branch]
        if (trailStyle == 2)
        {
            // Style 2: osu! cursor-trail glowing orb beads along spline
            int nBeads = min(trailCount, 128);
            [loop]
            for (int i = 0; i < nBeads; ++i)
            {
                float4 nd = trailNodes[i];
                if (slashParams.z > 0.0 && i + 1 < nBeads)
                {
                    float spine = sdSegment(pix, nd.xy, trailNodes[i + 1].xy);
                    blade = max(blade, BladeCoverage(spine, nd.z * 0.65, nd.w, dpi));
                }
                float beadR = nd.z * 1.05;
                float2 dp = pix - nd.xy;
                float maxR = beadR + glowRadius + aaTrail;
                if (abs(dp.x) > maxR || abs(dp.y) > maxR) continue;

                float dBead = length(dp) - beadR;
                crossTrail = min(crossTrail, (dBead + beadR) / max(beadR, 0.5));
                float cov = 1.0 - smoothstep(-aaTrail * 0.5, aaTrail * 1.1, dBead);
                trailCoreAlpha = max(trailCoreAlpha, cov * nd.w);

                float gCov = exp(-max(dBead, 0.0) / max(glowRadius * 0.52, 1.0)) *
                             (1.0 - smoothstep(0.0, glowRadius, dBead));
                trailGlowAlpha = max(trailGlowAlpha, gCov * nd.w);

                if (i < 3 && dBead < dTrailNear)
                {
                    dTrailNear = dBead;
                    trailNearAlpha = nd.w;
                }
            }
        }
        else
        {
            // Styles 0 (Comet), 1 (Neon), 3 (Minimal), 4 (Fluid Iridescent Vortex)
            int segCount = min(trailCount - 1, 127);
            float invSeg = 1.0 / max((float)segCount, 1.0);
            [loop]
            for (int i = 0; i < segCount; ++i)
            {
                float4 nA = trailNodes[i];
                float4 nB = trailNodes[i + 1];

                if (i == 0 && headInset > 0.01)
                {
                    nA.xy -= fwd * headInset;
                    nA.z *= headRadScale;
                }
                if (i == 0 && segCount > 1 && headInset > 0.01)
                {
                    nB.xy -= fwd * (headInset * 0.35);
                }

                float fluidPad = (trailStyle == 4) ? (rHead * 0.45) : 0.0;
                float maxR = max(nA.z, nB.z) + glowRadius + aaTrail + fluidPad;
                float2 segMin = min(nA.xy, nB.xy) - maxR;
                float2 segMax = max(nA.xy, nB.xy) + maxR;

                if (pix.x < segMin.x || pix.x > segMax.x || pix.y < segMin.y || pix.y > segMax.y)
                    continue;

                float2 ba = nB.xy - nA.xy;
                float2 pa = pix - nA.xy;
                float baLenSq = max(dot(ba, ba), 1e-5);
                float h = saturate(dot(pa, ba) / baLenSq);

                float rSeg = lerp(nA.z, nB.z, h);
                float aSeg = lerp(nA.w, nB.w, h);
                float2 perpVec = pa - ba * h;
                float dRaw = length(perpVec);
                if (slashParams.z > 0.0)
                    blade = max(blade, BladeCoverage(dRaw, rSeg, aSeg, dpi));

                float phase = 0.0;
                if (trailStyle == 4)
                {
                    // Analytical fluid curl-ripple along ribbon + iridescent phase
                    float sArc = ((float)i + h) * invSeg;
                    float wave = sin(sArc * 16.0 - fluidTime * 7.5 + dRaw * 0.14 / max(dpi, 0.5));
                    // Let ripples grow out of the dot, never inflate its leading cap.
                    float ripple = lerp(1.0, smoothstep(0.0, 2.0 * joinRadius, length(rel - perpVec)), dotWeight);
                    rSeg *= (1.0 + 0.24 * wave * ripple * (1.0 - sArc * 0.35));
                    phase = sArc * 5.2 + wave * ripple * 0.65;
                }

                float dSeg = dRaw - rSeg;
                crossTrail = min(crossTrail, dRaw / max(rSeg, 0.5));
                float cov = 1.0 - smoothstep(-aaTrail * 0.55, aaTrail * 0.95, dSeg);
                trailCoreAlpha = max(trailCoreAlpha, cov * aSeg);

                float glow = fluidGlow(dSeg, glowRadius) * aSeg;
                trailGlowAlpha = max(trailGlowAlpha, glow);
                // Outside the core many segments have zero coverage. Use the
                // glow itself to blend their phases instead of picking the last tie.
                float weight = glow * glow;
                phaseSum += phase * weight;
                phaseWeight += weight;

                if (i < 5 && dSeg < dTrailNear)
                {
                    dTrailNear = dSeg;
                    trailNearAlpha = aSeg;
                }
            }
        }
    }

    // ---------------------------------------------------------
    // 3. Blend the leading dot into the wake along the actual first segment.
    // ---------------------------------------------------------
    float fluidPhase = phaseSum / max(phaseWeight, 1e-6);
    if (dotWeight > 0.0 && inTrailBox)
    {
        // Clamped segment projection gives every pixel ahead of the pointer
        // the full radius of node zero. Only the dot should own that silhouette.
        float2 tail = trailNodes[1].xy - trailNodes[0].xy;
        float behind = dot(rel, tail) * rsqrt(max(dot(tail, tail), 1e-5));
        float radial = length(rel);
        float anchor = dotWeight * (1.0 - smoothstep(0.0, 1.5 * joinRadius, behind))
                     * (1.0 - smoothstep(joinRadius, joinRadius + glowRadius, radial));
        float dotGlow = fluidGlow(radial - dotRadius(cursorSize, rHead, morph), glowRadius);
        trailCoreAlpha *= 1.0 - anchor;
        trailGlowAlpha = lerp(trailGlowAlpha, dotGlow * trailNodes[0].w, anchor);
        fluidPhase *= 1.0 - anchor;
    }
    fluidPhase -= fluidTime * 2.8;

    float dFused = dCursor;
    if (nearHead && trailStyle != 2 && trailNearAlpha > 0.0)
    {
        float joined = smin(dCursor, dTrailNear, sin(morph * PI) * rHead * 0.38);
        float contact = trailCoreAlpha * (1.0 - smoothstep(0.0, joinRadius, dCursor));
        float joinWeight = smoothstep(0.0, 0.65, lerp(trailNearAlpha, contact, dotWeight))
                         * (1.0 - textFactor) * cursorPresence;
        dFused = lerp(dCursor, joined, joinWeight);
    }

    float aaCursor = max(0.62, 0.70 * dpi);
    float cursorCov = nearHead
        ? (1.0 - smoothstep(-aaCursor * 0.45, aaCursor * 0.85, dFused))
        : 0.0;

    // A short shutter can exhaust its samples before the cursor blooms back.
    // Keep the head through that interval. max() below avoids double opacity.
    float cursorBodyA = cursorCov * lerp(trailPeakOpacity, arrowFillColor.a, cursorPresence);
    float trailBodyA = trailCoreAlpha * trailPeakOpacity;

    float bodyA = saturate(max(trailBodyA, cursorBodyA));

    float3 dynamicTrailCore = trailCoreColor.rgb;
    float3 dynamicTrailEdge = trailEdgeColor.rgb;
    if (trailStyle == 4 && trailCoreColor.a > 0.5 && trailCoreColor.a < 1.5)
    {
        float3 irid = 0.56 + 0.44 * cos(fluidPhase + float3(0.0, 2.094, 4.188));
        dynamicTrailCore = lerp(trailCoreColor.rgb, irid, 0.78);
        dynamicTrailEdge = lerp(trailEdgeColor.rgb, saturate(irid * 1.15), 0.85);
        dynamicTrailEdge = lerp(
            arrowRimColor.rgb,
            dynamicTrailEdge,
            smoothstep(0.02, 0.38, morph));
    }

    // Expand the white center across the local ribbon as speed rises. Preserve
    // the theme on the shoulders instead of washing out the full silhouette.
    float profile = 1.0 - smoothstep(0.15 * heat, 0.32 + 0.68 * heat, crossTrail);
    float3 shoulders = lerp(dynamicTrailCore, dynamicTrailEdge, 0.32 * heat);
    float3 whiteHot = lerp(trailCoreColor.rgb, float3(1, 1, 1), 0.96);
    dynamicTrailCore = lerp(shoulders, whiteHot, heat * profile);
    dynamicTrailEdge = lerp(dynamicTrailEdge, arrowShadowColor.rgb, heat * 0.52);

    float gradT = saturate((rel.y + cursorSize * 0.35) / max(cursorSize * 1.1, 1.0));
    float3 restGradRGB = saturate(lerp(arrowFillColor.rgb * 1.04, arrowFillColor.rgb * 0.91, gradT));
    float colorMix = saturate(cursorCov * cursorPresence);
    float3 bodyRGB = lerp(dynamicTrailCore, restGradRGB, colorMix);

    float3 outRGB = float3(0.0, 0.0, 0.0);
    float outA = 0.0;

    // Layer A: Subtle trail outer contrast edge / luminous neon or fluid halo
    float haloBoost = (trailStyle == 1 || trailStyle == 4) ? (0.60 + glowBoost * 0.95) : (0.38 + glowBoost * 0.85);
    float trailHaloA = saturate(trailGlowAlpha * (trailEdgeColor.a * haloBoost + 0.32 * heat)
                                * trailPeakOpacity);
    if (trailHaloA > 0.0005)
    {
        outRGB = dynamicTrailEdge * trailHaloA;
        outA = trailHaloA;
    }

    // Layer B: Soft offset drop shadow + Skydive micro-aura under resting cursor shape
    [branch]
    if (nearHead && cursorPresence > 0.005)
    {
        float shadowBlur = 3.1 * dpi;
        float shadowCov = exp(-max(dShadow + 0.35 * dpi, 0.0) / max(shadowBlur * 0.55, 1.0)) *
                          (1.0 - smoothstep(-0.5 * dpi, shadowBlur * 1.5, dShadow));
        float sA = shadowCov * arrowShadowColor.a * cursorPresence;
        if (sA > 0.0005)
        {
            float3 sPremul = arrowShadowColor.rgb * sA;
            outRGB = sPremul + outRGB * (1.0 - sA);
            outA = sA + outA * (1.0 - sA);
        }

        float auraFade = cursorPresence * (0.22 + glowBoost * 0.85) *
                         (1.0 - smoothstep(0.08, 0.42, morph));
        if (auraFade > 0.01 && dFused < 8.0 * dpi)
        {
            float auraR = 5.5 * dpi;
            float auraCov = exp(-max(dFused, 0.0) / max(auraR * 0.45, 1.0)) *
                            (1.0 - smoothstep(0.0, auraR, dFused));
            float aA = auraCov * arrowRimColor.a * auraFade * 0.33;
            if (aA > 0.0005)
            {
                float3 auraColor = lerp(arrowRimColor.rgb, dynamicTrailEdge, saturate(trailHaloA));
                float3 aPremul = auraColor * aA;
                outRGB = aPremul + outRGB * (1.0 - aA);
                outA = aA + outA * (1.0 - aA);
            }
        }
    }

    // Layer C: Unified seamless body
    if (bodyA > 0.0005)
    {
        float3 bPremul = bodyRGB * bodyA;
        outRGB = bPremul + outRGB * (1.0 - bodyA);
        outA = bodyA + outA * (1.0 - bodyA);
    }

    [branch]
    if (slashParams.z > 0.0)
    {
        float4 light = SlashLight(rel, blade, rHead, dpi);
        light *= trailPeakOpacity;
        outRGB = light.rgb + outRGB * (1.0 - light.a);
        outA = light.a + outA * (1.0 - light.a);
    }

    // Layer D: Refined contrast rim around resting cursor shape
    // Boost rim width on slender shapes (IBeam / Cross) and high-contrast themes (Obsidian / Invert)
    // so dark stems stay razor-sharp against dark editor backgrounds.
    if (nearHead && rimPresence > 0.005)
    {
        float prevSlender = (prevShape == 2 || prevShape == 7) ? 1.0 : 0.0;
        float currSlender = (currShape == 2 || currShape == 7) ? 1.0 : 0.0;
        float slenderFactor = lerp(prevSlender, currSlender, shapeBlend);
        float highContrastBoost = smoothstep(0.92, 0.98, arrowRimColor.a);
        float rimWidth = (lerp(1.05, 1.52, slenderFactor) + 0.22 * highContrastBoost) * dpi;
        float outerExtend = (0.35 * slenderFactor + 0.20 * highContrastBoost) * dpi;
        float rimDistance = lerp(dCursor, dFused, dotWeight);
        float rimMask = smoothstep(-rimWidth - aaCursor, -rimWidth * 0.32, rimDistance) *
                        (1.0 - smoothstep(-aaCursor * 0.30, aaCursor * 0.72 + outerExtend, rimDistance));
        float rimA = rimMask * arrowRimColor.a * rimPresence;
        if (rimA > 0.0005)
        {
            float3 rPremul = arrowRimColor.rgb * rimA;
            outRGB = rPremul + outRGB * (1.0 - rimA);
            outA = rimA + outA * (1.0 - rimA);
        }
    }

    // Layer E: Subtle tactile click ripple
    float pulse = clickState.y;
    if (pulse > 0.001 && pulse < 0.999)
    {
        float ease = 1.0 - pow(1.0 - pulse, 3.0);
        float ringR = lerp(cursorSize * 0.22, cursorSize * 1.15, ease);
        float ringDist = abs(length(pix - clickState.zw) - ringR) - (0.75 * dpi);
        float ringCov = 1.0 - smoothstep(-0.6 * dpi, 0.9 * dpi, ringDist);
        float ringA = ringCov * (1.0 - pulse) * (1.0 - pulse) * 0.34;
        if (ringA > 0.0005)
        {
            float3 cPremul = trailCoreColor.rgb * ringA;
            outRGB = cPremul + outRGB * (1.0 - ringA);
            outA = ringA + outA * (1.0 - ringA);
        }
    }

    outRGB *= masterOpacity;
    outA = saturate(outA * masterOpacity);
    outRGB = min(max(outRGB, 0.0), outA);
    return float4(outRGB, outA);
}
