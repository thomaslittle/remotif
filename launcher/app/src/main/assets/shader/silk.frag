precision highp float;

VIN vec2 vUV;

uniform float uTime;
uniform float uIntro;
uniform float uAspect;
uniform float uSoftness;
uniform float uDeformation;
uniform float uIntensity;
uniform vec2 uFocus;

uniform vec3 uColA1;
uniform vec3 uColA2;
uniform vec3 uColB1;
uniform vec3 uColB2;
uniform vec3 uHighlight;
uniform vec3 uBgTop;
uniform vec3 uBgBottom;

// Remotif "silk": one sheet of folded satin lit from the upper left. A domain-warped height
// field is shaded through its own gradient, so the folds read as a real surface with a broad
// diffuse body (A2 -> A1) and a narrow travelling sheen (highlight). The sheet is confined to
// a slowly breathing mass on the right two thirds, leaving the left calm for native text.
// colors: A1 lit body, A2 shadowed body, B1 ember glow around the mass, B2 deepest fold.

vec2 warp(vec2 p, float t) {
    float d = uDeformation;
    p += 0.42 * d * vec2(sin(p.y * 1.9 + t * 0.61), sin(p.x * 1.6 - t * 0.47));
    p += 0.20 * d * vec2(sin(p.y * 3.4 - t * 0.37 + 1.3), sin(p.x * 2.9 + t * 0.53 + 2.1));
    return p;
}

// Saturated sine: broad rounded crowns with tighter creases between them, like folded cloth.
// Smooth through zero, so the shading never shows a seam.
float fold(float x) {
    float s = sin(x);
    return s * 1.17 * inversesqrt(s * s + 0.37);
}

float sheet(vec2 p, float t) {
    vec2 q = warp(p, t);
    return fold(q.x * 3.1 + q.y * 1.5 + t * 0.29)
         + 0.55 * fold(q.y * 3.6 - q.x * 1.4 - t * 0.21 + 0.7)
         + 0.20 * sin(q.x * 6.2 + q.y * 4.8 + t * 0.17 + 2.4);
}

void main() {
    vec2 uv = vUV;
    vec3 col = mix(uBgBottom, uBgTop, smoothstep(0.0, 1.0, uv.y));
    float vig = smoothstep(1.3, 0.25, length((uv - 0.5) * vec2(1.0, 0.85)));
    col *= mix(0.55, 1.0, vig);

    float t = uTime;
    vec2 p = vec2((uv.x - 0.5) * uAspect, uv.y - 0.5);
    p += uFocus * 0.022;

    // Height field and its gradient (central differences at scene resolution).
    float e = 0.006;
    float h = sheet(p, t);
    float hx = sheet(p + vec2(e, 0.0), t) - sheet(p - vec2(e, 0.0), t);
    float hy = sheet(p + vec2(0.0, e), t) - sheet(p - vec2(0.0, e), t);
    vec3 n = normalize(vec3(-hx / (2.0 * e) * 0.34, -hy / (2.0 * e) * 0.34, 1.0));

    vec3 light = normalize(vec3(-0.45, 0.55, 0.72));
    vec3 halfv = normalize(light + vec3(0.0, 0.0, 1.0));
    float diffuse = clamp(dot(n, light), 0.0, 1.0);
    float sheen = pow(clamp(dot(n, halfv), 0.0, 1.0), 26.0);
    float rim = pow(1.0 - n.z, 1.6);

    vec3 body = mix(uColB2, uColA2, smoothstep(0.0, 0.34, diffuse));
    body = mix(body, uColA1, smoothstep(0.30, 0.84, diffuse));
    // Grazing slopes pick up warm body light, never neutral grey; only the sheen is cream.
    body += (uHighlight * sheen * 1.25 + uColA1 * rim * 0.24) * uIntensity;

    // The mass: a warped, breathing ellipse to the right of centre. Softness widens its edge.
    vec2 m = p - vec2(0.50, 0.01);
    m += 0.14 * vec2(sin(p.y * 1.7 + t * 0.31), sin(p.x * 1.3 - t * 0.27))
       + 0.05 * vec2(sin(p.y * 3.1 - t * 0.23 + 1.7), sin(p.x * 2.6 + t * 0.19 + 0.4));
    float r = length(m * vec2(0.84, 1.16));
    float edge = 0.012 + uSoftness * 0.30;
    float rr = r + h * 0.045;
    float mask = 1.0 - smoothstep(0.58 - edge, 0.58 + edge, rr);

    // Depth: a soft shadow pooled under the mass, an ember glow around it, and a thin rim of
    // light where the silhouette faces the key light.
    vec2 under = m - vec2(0.03, -0.07);
    float shadow = exp(-max(length(under * vec2(0.84, 1.16)) - 0.5, 0.0) * 7.0);
    col *= 1.0 - 0.45 * shadow * (1.0 - mask);
    float glow = exp(-max(r - 0.40, 0.0) * 4.6);
    col += uColB1 * glow * 0.8;
    col = mix(col, body, mask);
    float facing = clamp(dot(normalize(m + 1e-4), normalize(vec2(-0.6, 0.8))), 0.0, 1.0);
    float rimEdge = exp(-abs(rr - 0.58) * 70.0) * facing;
    col += uHighlight * rimEdge * 0.42 * uIntensity;

    col = max(col, 0.0);
    col = 1.0 - exp(-col * 1.38);
    col = pow(col, vec3(0.95));
    float dither = fract(sin(dot(uv * vec2(1920.0, 1080.0), vec2(12.9898, 78.233)))
                         * 43758.5453);
    col += (dither - 0.5) * (1.0 / 255.0);
    col *= smoothstep(0.0, 1.0, uIntro);
    FRAGCOLOR = vec4(col, 1.0);
}
