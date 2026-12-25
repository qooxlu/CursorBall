float smin(float a, float b, float k)
{
    if (k <= 1e-4) return min(a, b);
    float h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

float smax(float a, float b, float k)
{
    return -smin(-a, -b, k);
}

float sdSegment(float2 p, float2 a, float2 b)
{
    float2 pa = p - a;
    float2 ba = b - a;
    float h = saturate(dot(pa, ba) / max(dot(ba, ba), 1e-6));
    return length(pa - ba * h);
}

float sdRoundedBox(float2 p, float2 b, float r)
{
    float2 q = abs(p) - b + r;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

// Exact analytical 2D SDF for a rounded circular arc centered at origin
// spinAngle = orientation of arc center, halfAperture = half angular span in radians
float sdArcRing(float2 p, float spinAngle, float halfAperture, float radius, float thick)
{
    float ca = cos(-spinAngle);
    float sa = sin(-spinAngle);
    float2 q = float2(p.x * ca - p.y * sa, p.x * sa + p.y * ca);
    q.y = abs(q.y);
    float2 sc = float2(cos(halfAperture), sin(halfAperture));
    float d = (sc.y * q.x > sc.x * q.y)
        ? abs(length(q) - radius)
        : length(q - sc * radius);
    return d - thick;
}

float sdTriangle(float2 p, float2 p0, float2 p1, float2 p2)
{
    float2 e0 = p1 - p0;
    float2 e1 = p2 - p1;
    float2 e2 = p0 - p2;

    float2 v0 = p - p0;
    float2 v1 = p - p1;
    float2 v2 = p - p2;

    float2 pq0 = v0 - e0 * saturate(dot(v0, e0) / max(dot(e0, e0), 1e-6));
    float2 pq1 = v1 - e1 * saturate(dot(v1, e1) / max(dot(e1, e1), 1e-6));
    float2 pq2 = v2 - e2 * saturate(dot(v2, e2) / max(dot(e2, e2), 1e-6));

    float crossArea = e0.x * e2.y - e0.y * e2.x;
    float s = (crossArea >= 0.0) ? 1.0 : -1.0;
    float2 d = min(
        min(float2(dot(pq0, pq0), s * (v0.x * e0.y - v0.y * e0.x)),
            float2(dot(pq1, pq1), s * (v1.x * e1.y - v1.y * e1.x))),
        float2(dot(pq2, pq2), s * (v2.x * e2.y - v2.y * e2.x)));

    float inside = (d.y > 0.0) ? -1.0 : 1.0;
    return sqrt(max(d.x, 0.0)) * inside;
}
