// 11/12: keep the hotspot in the palm. Curl each finger toward its
// knuckle instead of cross-fading two silhouettes with different lengths.
float sdGrabShape(float2 rel, float L, float grip)
{
    float2 p = rel / max(L, 1.0);
    float palm = sdRoundedBox(p - float2(0.025, 0.120), float2(0.315, 0.250), 0.145);
    float index = sdSegment(p, float2(-0.207, 0.030),
                            lerp(float2(-0.264, -0.382), float2(-0.222, -0.213), grip)) - 0.074;
    float middle = sdSegment(p, float2(-0.045, 0.025),
                             lerp(float2(-0.065, -0.465), float2(-0.061, -0.242), grip)) - 0.078;
    float ring = sdSegment(p, float2(0.114, 0.030),
                           lerp(float2(0.135, -0.409), float2(0.101, -0.230), grip)) - 0.075;
    float little = sdSegment(p, float2(0.250, 0.080),
                             lerp(float2(0.302, -0.278), float2(0.247, -0.188), grip)) - 0.069;
    float fingers = min(min(index, middle), min(ring, little));
    float hand = smin(palm, fingers, 0.058);
    // Fold the thumb behind the fingers before the knuckles close.
    // Both ends finish inside the palm, with no exposed thumb seam.
    float tuck = smoothstep(0.08, 0.93, grip);
    float2 thumbTip = lerp(float2(-0.443, -0.118), float2(-0.107, 0.017), tuck);
    float2 thumbBase = float2(-0.175, 0.219);
    float thumb = sdSegment(p, thumbBase, thumbTip) - 0.095;
    hand = smin(hand, thumb, 0.078);

    float curl = smoothstep(0.30, 1.0, grip);
    float groove1 = length(float2(p.x + 0.149, max(0.0, p.y + 0.142)));
    float groove2 = length(float2(p.x - 0.023, max(0.0, p.y + 0.161)));
    float groove3 = length(float2(p.x - 0.183, max(0.0, p.y + 0.109)));
    hand = max(hand, 0.008 - min(groove1, min(groove2, groove3)) - 0.125 * (1.0 - curl));
    return hand * L;
}

// -------------------------------------------------------------------------
// Individual analytical 2D SDF shapes (all in screen-relative coords rel = pix - head)
// -------------------------------------------------------------------------

// 0a: OpenAI Skydive inspired rounded stemless dart (bevel-centroid morph)
float sdSkydiveDart(float2 rel, float L, float rHead, float angle, float morph, float curveSpin)
{
    float ca = cos(angle);
    float sa = sin(angle);
    float2 fwd = float2(ca, sa);
    float2 side = float2(-sa, ca);
    float2 pLocal = float2(dot(rel, fwd), dot(rel, side));

    float mWing   = smoothstep(0.06, 0.80, morph);
    float mLen    = smoothstep(0.08, 0.88, morph);
    float mCorner = smoothstep(0.18, 0.88, morph);
    float mMerge  = smoothstep(0.32, 0.96, morph);

    float baseTipR = L * 0.100;
    float baseW    = L * 0.435;

    float midPulse = sin(saturate(morph) * PI);
    float targetHeadR = rHead * (1.0 - 0.12 * midPulse);
    float rCorner = lerp(baseTipR, targetHeadR, mCorner);

    float pivotX = lerp(-L * 0.40, 0.0, mMerge);
    float ax     = lerp(-baseTipR, pivotX, mLen);
    float backX  = lerp(-(L - baseTipR), pivotX, mLen);
    float halfW  = lerp(max(baseW - baseTipR, 0.5), 0.0, pow(mWing, 0.85));

    float asym = clamp(curveSpin, -1.0, 1.0) * midPulse * 0.18;
    float halfWPos = max(halfW * (1.0 + asym), 0.0);
    float halfWNeg = max(halfW * (1.0 - asym), 0.0);
    float backXPos = backX + asym * L * 0.08;
    float backXNeg = backX - asym * L * 0.08;

    float2 A = float2(ax, 0.0);
    float dSeg = sdSegment(pLocal, A, float2(backX, 0.0)) - rCorner;

    float dTri;
    if (halfW <= 0.15 || abs(ax - backX) <= 0.15)
    {
        dTri = dSeg;
    }
    else
    {
        float2 B = float2(backXPos, halfWPos);
        float2 C = float2(backXNeg, -halfWNeg);
        float triRaw = sdTriangle(pLocal, A, B, C) - rCorner;
        float wBlend = smoothstep(0.15, 1.0, halfW);
        dTri = lerp(dSeg, triRaw, wBlend);
    }

    float notchFade = 1.0 - smoothstep(0.05, 0.52, morph);
    if (notchFade > 0.001)
    {
        float notchPush = (1.0 - notchFade) * L * 0.72;
        float2 notchCenter = float2(-(L * 1.18 + notchPush), 0.0);
        float notchR = L * 0.39;
        float dNotch = length(pLocal - notchCenter) - notchR;
        float kNotch = L * 0.09;
        dTri = smax(dTri, -dNotch, kNotch);
    }

    return dTri;
}

// 0b: Classic modern pointed arrow with refined short stem
float sdClassicArrow(float2 rel, float L, float rHead, float angle, float morph, float curveSpin)
{
    float ca = cos(angle);
    float sa = sin(angle);
    float2 fwd = float2(ca, sa);
    float2 side = float2(-sa, ca);
    float2 pLocal = float2(dot(rel, fwd), dot(rel, side));

    float mWing   = smoothstep(0.06, 0.78, morph);
    float mLen    = smoothstep(0.08, 0.88, morph);
    float mCorner = smoothstep(0.18, 0.88, morph);
    float mMerge  = smoothstep(0.32, 0.96, morph);

    float baseTipR = L * 0.055;
    float headLen  = L * 0.82;
    float baseW    = L * 0.385;

    float midPulse = sin(saturate(morph) * PI);
    float targetHeadR = rHead * (1.0 - 0.12 * midPulse);
    float rCorner = lerp(baseTipR, targetHeadR, mCorner);

    float pivotX = lerp(-L * 0.38, 0.0, mMerge);
    float ax     = lerp(-baseTipR, pivotX, mLen);
    float backX  = lerp(-(headLen - baseTipR), pivotX, mLen);
    float halfW  = lerp(max(baseW - baseTipR, 0.5), 0.0, pow(mWing, 0.85));
    float asym = clamp(curveSpin, -1.0, 1.0) * midPulse * 0.15;

    float dSeg = sdSegment(pLocal, float2(ax, 0.0), float2(backX, 0.0)) - rCorner;
    float dTri = dSeg;
    if (halfW > 0.15 && abs(ax - backX) > 0.15)
    {
        float2 A = float2(ax, 0.0);
        float2 B = float2(backX, max(halfW * (1.0 + asym), 0.0));
        float2 C = float2(backX, -max(halfW * (1.0 - asym), 0.0));
        float triRaw = sdTriangle(pLocal, A, B, C) - rCorner;
        dTri = lerp(dSeg, triRaw, smoothstep(0.15, 1.0, halfW));
    }

    float stemVis = 1.0 - smoothstep(0.04, 0.54, morph);
    if (stemVis > 0.01)
    {
        float stemEnd = lerp(backX, -(L * 1.12), stemVis);
        float stemR = L * 0.088 * stemVis;
        float dStem = sdSegment(pLocal, float2(backX * 0.78, 0.0), float2(stemEnd, 0.0)) - stemR;
        dTri = smin(dTri, dStem, 0.045 * L * stemVis);
    }

    return dTri;
}

// 0c: osu! inspired luminous precision ring + center dot
float sdOsuCursor(float2 rel, float L, float rHead, float morph)
{
    float dist = length(rel);
    float ringR = L * 0.40;
    float ringT = L * 0.078;
    float dRing = abs(dist - ringR) - ringT;
    float dDot  = dist - (L * 0.105);
    float dRest = min(dRing, dDot);

    if (morph <= 0.001) return dRest;
    float midPulse = sin(saturate(morph) * PI);
    float targetHeadR = rHead * (1.0 - 0.12 * midPulse);
    float dBall = dist - targetHeadR;
    return lerp(dRest, dBall, smoothstep(0.06, 0.82, morph));
}

// 0d: Minimalist floating orb
float dotRadius(float L, float rHead, float morph)
{
    float pulse = sin(saturate(morph) * PI);
    return lerp(L * 0.26, rHead * (1.0 - 0.10 * pulse), smoothstep(0.05, 0.85, morph));
}

float sdDotCursor(float2 rel, float L, float rHead, float angle, float morph)
{
    float ca = cos(angle);
    float sa = sin(angle);
    float2 fwd = float2(ca, sa);
    float2 side = float2(-sa, ca);
    float2 pLocal = float2(dot(rel, fwd), dot(rel, side));

    float midPulse = sin(saturate(morph) * PI);
    float rCur = dotRadius(L, rHead, morph);
    float stretch = midPulse * L * 0.24;
    return sdSegment(pLocal, float2(0.0, 0.0), float2(-stretch, 0.0)) - rCur;
}

float sdArrowShape(float2 rel, float L, float rHead, float angle, float morph, float curveSpin, int cursorStyle)
{
    [branch]
    switch (cursorStyle)
    {
    case 1:  return sdClassicArrow(rel, L, rHead, angle, morph, curveSpin);
    case 2:  return sdOsuCursor(rel, L, rHead, morph);
    case 3:  return sdDotCursor(rel, L, rHead, angle, morph);
    default: return sdSkydiveDart(rel, L, rHead, angle, morph, curveSpin);
    }
}

// 1: Pointing hand. The index fingertip marks the click hotspot.
float sdHandShape(float2 rel, float L)
{
    float2 p = rel / max(L, 1.0);
    float index = sdSegment(p, float2(0.0, 0.078), float2(0.0, 0.51)) - 0.078;
    float middle = sdSegment(p, float2(0.15, 0.32), float2(0.15, 0.57)) - 0.074;
    float ring = sdSegment(p, float2(0.29, 0.38), float2(0.29, 0.58)) - 0.073;
    float little = sdSegment(p, float2(0.42, 0.45), float2(0.42, 0.60)) - 0.068;
    float palm = sdRoundedBox(p - float2(0.19, 0.61), float2(0.30, 0.22), 0.15);
    float thumb = sdSegment(p, float2(-0.015, 0.67), float2(-0.218, 0.463)) - 0.083;
    float fingers = min(min(index, middle), min(ring, little));
    return smin(smin(palm, fingers, 0.035), thumb, 0.052) * L;
}

// 2: Retract the serifs, then shorten and thicken the stem at the text hotspot.
// At full speed all three capsules coincide with the trail head.
float sdIBeamShape(float2 rel, float L, float rHead, float morph)
{
    float close = smoothstep(0.0, 0.96, morph);
    float halfH = 0.40 * L * (1.0 - close);
    float serifW = 0.18 * L * (1.0 - smoothstep(0.0, 0.68, morph));
    float thick = lerp(0.044 * L, rHead, smoothstep(0.12, 0.96, morph));

    float dStem = sdSegment(rel, float2(0.0, -halfH), float2(0.0, halfH)) - thick;
    float dTop  = sdSegment(rel, float2(-serifW, -halfH), float2(serifW, -halfH)) - (thick * 0.92);
    float dBot  = sdSegment(rel, float2(-serifW,  halfH), float2(serifW,  halfH)) - (thick * 0.92);

    return smin(dStem, min(dTop, dBot), 0.032 * L * (1.0 - close));
}

// Rounded chevron and shaft shared by the resize and move cursors.
float sdDirectionArrow(float2 p, float L)
{
    float2 tip = float2(0.46 * L, 0.0);
    float2 wing = float2(0.28, 0.17) * L;
    float shaft = sdSegment(p, float2(0.0, 0.0), tip);
    float head = sdSegment(float2(p.x, abs(p.y)), tip, wing);
    return min(shaft, head) - 0.048 * L;
}

// 3..6: Rotate the same double-ended arrow to match the resize axis.
float sdResizeAxisShape(float2 rel, float L, float axisAngle)
{
    float ca = cos(-axisAngle);
    float sa = sin(-axisAngle);
    float2 p = float2(rel.x * ca - rel.y * sa, rel.x * sa + rel.y * ca);
    return sdDirectionArrow(float2(abs(p.x), p.y), L);
}

// 7: Precision rounded crosshair
float sdCrossShape(float2 rel, float L)
{
    float2 q = abs(rel);
    if (q.y > q.x) q = q.yx;
    float marks = sdSegment(q, float2(0.19 * L, 0.0), float2(0.42 * L, 0.0)) - 0.040 * L;
    return min(marks, length(rel) - 0.045 * L);
}

// 8: Four-way rounded move arrows
float sdMoveAllShape(float2 rel, float L)
{
    float2 q = abs(rel);
    if (q.y > q.x) q = q.yx;

    return sdDirectionArrow(q, L);
}

// The leading end pulls the arc open, then the trailing end catches up.
float sdLoadingArc(float2 rel, float radius, float thickness, float timeSec)
{
    float phase = frac(timeSec * 0.625);
    float extend = smoothstep(0.0, 0.55, phase);
    float retract = smoothstep(0.45, 1.0, phase);
    float travel = 2.0 * PI * frac(timeSec * 0.875);
    float center = travel + 1.95 * (extend + retract - 2.0 * phase) - 0.5 * PI;
    float halfSweep = 0.40 + 1.95 * (extend - retract);
    return sdArcRing(rel, center, halfSweep, radius, thickness);
}

// 9: AppStarting. Pull the small spinner into the cursor as the trail forms.
float sdAppStartingShape(float2 rel, float L, float rHead, float angle, float morph, float curveSpin, int cursorStyle, float timeSec)
{
    float dArrow = sdArrowShape(rel, L, rHead, angle, morph, curveSpin, cursorStyle);
    float spinVis = 1.0 - smoothstep(0.10, 0.65, morph);
    if (spinVis <= 0.0) return dArrow;

    float2 spinCenter = float2(0.43, 0.35) * (L * spinVis);
    float dSpin = sdLoadingArc(rel - spinCenter, 0.145 * L * spinVis, 0.040 * L * spinVis, timeSec);
    return min(dArrow, dSpin);
}

// 10: An indeterminate circular indicator centered at the hotspot.
float sdWaitShape(float2 rel, float L, float timeSec)
{
    return sdLoadingArc(rel, 0.30 * L, 0.049 * L, timeSec);
}
