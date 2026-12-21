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

// Remotif "outrun": a night drive across a ridged wireframe landscape. The ground is a true
// height field that is ray-marched from a moving camera, so mountains occlude each other and
// the sun, the neon grid is drawn in world space (it bends over the ridges and converges on
// the horizon), and a winding road with lane dashes carries the eye in. The sun is cut with
// slats that creep upward.
// colors: A1 grid, A2 land, B1 sun/haze, B2 deepest dark, highlight sun top / lane paint.
// softness = haze, deformation = how tall the ridges rise, intensity = neon gain.

float bend(float z) {
    return 2.6 * sin(z * 0.043) + 1.1 * sin(z * 0.091 + 1.7);
}

float height(vec2 q) {
    float edge = smoothstep(1.7, 6.5, abs(q.x));
    float m = sin(q.x * 0.33 + sin(q.y * 0.19) * 1.7) * sin(q.y * 0.27 + sin(q.x * 0.21) * 1.3);
    float ridge = 1.0 - abs(m);
    ridge *= ridge;
    float fine = abs(sin(q.x * 0.93 + q.y * 0.61) * sin(q.y * 0.83 - q.x * 0.47));
    return edge * (0.4 + 4.6 * uDeformation) * (ridge + 0.22 * fine);
}

float hash(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

vec3 sky(vec2 p, vec3 rd, float horizon) {
    float y = p.y - horizon;
    vec3 col = mix(uBgBottom, uBgTop, smoothstep(0.0, 1.0, y * 1.3));
    col = mix(uColB1 * 0.5, col, smoothstep(0.0, 0.55, y));
    // Stars with a slow twinkle, only above the haze.
    vec2 sp = floor(vec2(rd.x * 90.0, rd.y * 90.0));
    float h = hash(sp);
    float star = step(0.985, h) * smoothstep(0.32, 0.0, length(fract(vec2(rd.x * 90.0, rd.y * 90.0)) - 0.5)) * (0.5 + 0.5 * sin(uTime * 2.0 + h * 90.0)) * smoothstep(0.1, 0.5, y);
    col += uHighlight * star * 0.8;
    // The sun: a disc cut by slats that climb the disc and thicken toward the bottom.
    vec2 sc = vec2(p.x, y - 0.26);
    float r = length(sc);
    float disc = 1.0 - smoothstep(0.30, 0.31, r);
    float down = clamp((0.30 - sc.y) / 0.60, 0.0, 1.0);
    float slat = fract(sc.y * 14.0 - uTime * 0.35);
    float cut = smoothstep(down * 0.7 - 0.02, down * 0.7 + 0.02, slat);
    vec3 sun = mix(uColB1, uHighlight, smoothstep(0.1, 0.9, 1.0 - down));
    col = mix(col, sun, disc * mix(1.0, cut, step(0.0, 0.3 - sc.y)));
    col += uColB1 * exp(-max(r - 0.3, 0.0) * 5.0) * 0.75;
    return col;
}

void main() {
    vec2 uv = vUV;
    vec2 p = vec2((uv.x - 0.5) * uAspect, uv.y - 0.5) * 2.0;
    p += uFocus * 0.12;
    float horizon = 0.12;

    float camZ = uTime * 7.0 + (1.0 - smoothstep(0.0, 1.0, uIntro)) * -40.0;
    float bob = 0.04 * sin(uTime * 3.1) + 0.02 * sin(uTime * 7.3);
    vec3 ro = vec3(0.0, 1.15 + bob, camZ);
    float roll = 0.03 * sin(uTime * 0.37) + uFocus.x * 0.05;
    vec2 pr = vec2(cos(roll) * p.x - sin(roll) * p.y, sin(roll) * p.x + cos(roll) * p.y);
    vec3 rd = normalize(vec3(pr.x * 0.62, pr.y * 0.62 - horizon * 0.62, 1.0));
    float roadX = bend(camZ);

    // Rays that climb above the tallest ridge before reaching it are sky; they cost nothing.
    float hmax = (0.4 + 4.6 * uDeformation) * 1.25 + 0.1;
    float tmax = rd.y > 0.0 ? min(70.0, (hmax - ro.y) / rd.y) : 70.0;
    float t = 0.2;
    float hit = 0.0;
    vec2 q = vec2(0.0);
    for (int i = 0; i < 32; i++) {
        vec3 pos = ro + rd * t;
        q = vec2(pos.x + roadX - bend(pos.z), pos.z);
        float d = pos.y - height(q);
        if (d < 0.004 * t) { hit = 1.0; break; }
        t += d * 0.66;
        if (t > tmax) break;
    }

    vec3 col;
    if (hit > 0.5) {
        vec3 pos = ro + rd * t;
        q = vec2(pos.x + roadX - bend(pos.z), pos.z);
        float e = 0.08 + t * 0.01;
        float h0 = height(q);
        vec3 n = normalize(vec3(height(q - vec2(e, 0.0)) - height(q + vec2(e, 0.0)), 2.0 * e,
                                height(q - vec2(0.0, e)) - height(q + vec2(0.0, e))));
        float sunDir = clamp(dot(n, normalize(vec3(0.0, 0.35, 1.0))), 0.0, 1.0);
        // Land darkens in the valleys and takes the sun's colour on the ridges that face it.
        vec3 land = mix(uColB2, uColA2, smoothstep(0.0, 3.0, h0));
        land += uColB1 * sunDir * 0.45;
        // World-space wireframe; line width grows with distance so the grid never aliases.
        float w = 0.012 + t * 0.0022;
        vec2 g = abs(fract(q * 0.8) - 0.5);
        float line = 1.0 - smoothstep(0.0, w * 1.6, min(g.x, g.y));
        float ridgeGlow = smoothstep(0.5, 4.0, h0);
        vec3 neon = mix(uColA1, uHighlight, ridgeGlow * 0.6);
        col = land + neon * line * (0.7 + 1.0 * ridgeGlow) * uIntensity * 1.5;
        // The road: dark asphalt, glowing edges, dashed centre line running toward the camera.
        float onRoad = 1.0 - smoothstep(1.15, 1.35, abs(q.x));
        float edgeRail = exp(-pow((abs(q.x) - 1.28) * 9.0, 2.0));
        float dash = step(0.5, fract(q.y * 0.25)) * (1.0 - smoothstep(0.04, 0.09, abs(q.x)));
        col = mix(col, uColB2 * 0.6 + uColA2 * 0.1, onRoad);
        col += (uColA1 * edgeRail * 1.4 + uHighlight * dash * 0.9) * uIntensity;
        float haze = 1.0 - exp(-t * (0.012 + uSoftness * 0.07));
        col = mix(col, mix(uColB1 * 0.45, uBgBottom, 0.35), haze);
    } else {
        col = sky(p, rd, horizon);
    }

    float vig = smoothstep(1.9, 0.4, length(p * vec2(0.8, 1.0)));
    col *= mix(0.6, 1.0, vig);
    col = max(col, 0.0);
    col = 1.0 - exp(-col * 1.3);
    col = pow(col, vec3(0.93));
    float dither = fract(sin(dot(uv * vec2(1920.0, 1080.0), vec2(12.9898, 78.233))) * 43758.5453);
    col += (dither - 0.5) * (1.0 / 255.0);
    col *= smoothstep(0.0, 0.7, uIntro);
    FRAGCOLOR = vec4(col, 1.0);
}
