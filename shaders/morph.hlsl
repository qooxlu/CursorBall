bool IsResizeShape(int s)
{
    return (s >= 3 && s <= 6);
}

float ResizeAxisAngle(int s)
{
    if (s == 3) return 0.0;
    if (s == 4) return PI * 0.5;
    if (s == 5) return PI * 0.25;
    return -PI * 0.25;
}

float LerpSymmetricAxis(float a, float b, float t)
{
    float d = b - a;
    if (d >  PI * 0.5) d -= PI;
    if (d < -PI * 0.5) d += PI;
    return a + d * t;
}

float EvalSingleShape(int shapeId, float2 rel, float L, float rHead, float arrowAngle, float morph, float curveSpin, int cursorStyle, float timeSec, float grip)
{
    [branch]
    if (shapeId == 0)
    {
        return sdArrowShape(rel, L, rHead, arrowAngle, morph, curveSpin, cursorStyle);
    }
    [branch]
    if (shapeId == 9)
    {
        return sdAppStartingShape(rel, L, rHead, arrowAngle, morph, curveSpin, cursorStyle, timeSec);
    }

    [branch]
    if (shapeId == 2)
    {
        return sdIBeamShape(rel, L, rHead, morph);
    }

    float dRest = 1e6;
    [branch]
    switch (shapeId)
    {
    case 1:  dRest = sdHandShape(rel, L); break;
    case 3:
    case 4:
    case 5:
    case 6:  dRest = sdResizeAxisShape(rel, L, ResizeAxisAngle(shapeId)); break;
    case 7:  dRest = sdCrossShape(rel, L); break;
    case 8:  dRest = sdMoveAllShape(rel, L); break;
    case 11:
    case 12: dRest = sdGrabShape(rel, L, grip); break;
    default: dRest = sdWaitShape(rel, L, timeSec); break;
    }

    [branch]
    if (morph <= 0.001) return dRest;

    float midPulse = sin(saturate(morph) * PI);
    float targetHeadR = rHead * (1.0 - 0.14 * midPulse);
    float dBall = length(rel) - targetHeadR;
    float mMelt = smoothstep(0.04, 0.86, morph);
    return lerp(dRest, dBall, mMelt);
}

float EvalUnifiedCursorSDF(
    float2 rel,
    float L,
    float rHead,
    float arrowAngle,
    float morph,
    int prevShape,
    int currShape,
    float shapeBlend,
    float curveSpin,
    int cursorStyle,
    float timeSec)
{
    [branch]
    if (prevShape != currShape && shapeBlend > 0.001 && shapeBlend < 0.999 &&
        IsResizeShape(prevShape) && IsResizeShape(currShape))
    {
        float ang = LerpSymmetricAxis(ResizeAxisAngle(prevShape), ResizeAxisAngle(currShape), shapeBlend);
        float dRot = sdResizeAxisShape(rel, L, ang);
        if (morph <= 0.001) return dRot;
        float midPulse = sin(saturate(morph) * PI);
        float targetHeadR = rHead * (1.0 - 0.14 * midPulse);
        return lerp(dRot, length(rel) - targetHeadR, smoothstep(0.04, 0.86, morph));
    }

    float grip = (prevShape == 12 || currShape == 12) ? 1.0 : 0.0;
    if ((prevShape == 11 && currShape == 12) || (prevShape == 12 && currShape == 11))
    {
        grip = lerp(prevShape - 11.0, currShape - 11.0, shapeBlend);
        prevShape = currShape; // Single parametric hand for both directions.
    }
    bool doBlend = (prevShape != currShape) && (shapeBlend > 0.001) && (shapeBlend < 0.999);
    int singleId = (shapeBlend <= 0.001) ? prevShape : currShape;

    float arrowCenterOff = (cursorStyle >= 2) ? 0.0 : 1.0;
    float2 cPrev = (prevShape == 0 || prevShape == 9) ? float2(0.18 * L, 0.36 * L) * arrowCenterOff
                                                      : ((prevShape == 1) ? float2(0.17 * L, 0.40 * L) : float2(0.0, 0.0));
    float2 cCurr = (currShape == 0 || currShape == 9) ? float2(0.18 * L, 0.36 * L) * arrowCenterOff
                                                      : ((currShape == 1) ? float2(0.17 * L, 0.40 * L) : float2(0.0, 0.0));
    float shapePresence = 1.0 - smoothstep(0.10, 0.86, morph);
    float2 centerShift = (cCurr - cPrev) * shapePresence;

    int passCount = doBlend ? 2 : 1;
    float dRes[2] = { 1e6, 1e6 };
    [loop]
    for (int k = 0; k < passCount; ++k)
    {
        int sid = doBlend ? ((k == 0) ? prevShape : currShape) : singleId;
        float2 pEval = rel;
        if (doBlend)
        {
            pEval = (k == 0) ? (rel - centerShift * shapeBlend) : (rel + centerShift * (1.0 - shapeBlend));
        }
        dRes[k] = EvalSingleShape(sid, pEval, L, rHead, arrowAngle, morph, curveSpin, cursorStyle, timeSec, grip);
    }

    if (!doBlend) return dRes[0];
    float bridgeBoost = 0.032 * L * sin(shapeBlend * PI) * shapePresence;
    return lerp(dRes[0], dRes[1], shapeBlend) - bridgeBoost;
}
