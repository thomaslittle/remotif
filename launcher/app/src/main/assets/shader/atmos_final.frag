precision highp float;

VIN vec2 vUV;

uniform sampler2D uDetail;          // sky + precipitation + motes (960x540)
uniform samplerExternalOES uDrops;  // droplet height map video (1920x1080, gray), hardware decoded
uniform mat4 uDropXf;               // SurfaceTexture transform
uniform vec2 uDropTexel;
uniform float uDropsOn;
uniform float uWet;
uniform float uTime;
uniform float uIntro;
uniform float uAspect;
uniform vec2 uFocus;
uniform vec3 uHighlight;
uniform vec4 uWeather;              // cloud, rain, snow, fog
uniform vec4 uSky;                  // daylight, season, flash, bolt seed
uniform vec4 uMoon;                 // cycle (0 new .. 0.5 full), lit fraction, seasonal, reduced motion
uniform sampler2D uPlateCache;      // the graded city at window size (atmos_plate.frag)
uniform sampler2D uPlateNightMask;  // night sky mask: white where open sky shows
uniform float uPlateOn;
uniform float uPlateMix;            // 0 night still .. 1 day still, eased on the CPU

// Remotif "atmos" final pass at the full 1080p UI size. Water on the window is an offline
// rain-on-glass simulation (tools/atmos-droplets) stored as a height map: each pixel refracts the
// scene by the height gradient, with a dark edge away from the light, a faint caustic and a sharp
// glint. The moon (real phase) and stars are drawn here so they stay crisp. A photographic city,
// when the design has one, comes from the cached city pass (atmos_plate.frag) at full resolution.

const float PX = 1.0 / 1080.0;
/// Height in pixels for full white in the droplet video (tools/atmos-droplets MAX_HEIGHT).
const float DROP_MAX = 9.0;

float hash(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

vec2 hash2(vec2 p) {
    float h = hash(p);
    return vec2(h, hash(p + h + 19.19));
}

float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x),
               mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

vec2 depth(vec2 p, float d) {
    return p + uFocus * vec2(0.035 * uAspect, 0.035) * d;
}

float dropHeight(vec2 uv) {
    vec2 t = (uDropXf * vec4(uv, 0.0, 1.0)).xy;
    // Ignore codec noise in the dry areas.
    return max(TEX(uDrops, t).r - 0.012, 0.0) * DROP_MAX;
}

/// The plate is 10 % larger than the window (tools/atmos-plates); matches atmos_plate.frag.
const float PLATE_INSET = 1.0 / 1.1;

vec2 plateUV(vec2 uv) {
    vec2 q = 0.5 + (uv - 0.5) * PLATE_INSET + uFocus * vec2(0.014, 0.010);
    return vec2(q.x, 1.0 - q.y);
}

// The moon at its real phase: lit by a sun direction from the cycle, with smooth seas and limb darkening.
vec4 moon(vec2 p, vec2 c, float radius, float cycle) {
    vec2 q = (p - c) / radius;
    float r2 = dot(q, q);
    if (r2 > 1.0) return vec4(0.0);
    float edge = smoothstep(1.0, 1.0 - 2.0 * PX / radius, sqrt(r2));
    vec3 n = vec3(q, sqrt(1.0 - r2));
    float a = cycle * 6.2831853;
    vec3 sun = normalize(vec3(sin(a), 0.0, -cos(a)));
    float lit = smoothstep(-0.04, 0.06, dot(n, sun));
    float maria = smoothstep(0.5, 0.72, noise(q * 1.5 + vec2(3.1, 1.2)) * 0.72 + noise(q * 3.4 + 8.0) * 0.28);
    float craters = smoothstep(0.85, 0.95, noise(q * 11.0 + 1.7));
    float albedo = 0.93 - 0.24 * maria - 0.05 * craters;
    vec3 surface = vec3(0.95, 0.92, 0.86) * albedo * (0.72 + 0.28 * n.z);
    vec3 earthshine = vec3(0.09, 0.1, 0.12) * albedo;
    return vec4(mix(earthshine, surface, lit), edge);
}

void main() {
    vec2 uv = vUV;
    float t = uTime;
    float cloud = uWeather.x;
    float day = smoothstep(-0.15, 0.35, uSky.x);
    float night = 1.0 - day;
    vec2 p = vec2(uv.x * uAspect, uv.y);

    // Water on the glass: refract the scene through the height map's gradient.
    vec2 offset = vec2(0.0);
    float lens = 0.0;
    vec2 grad = vec2(0.0);
    if (uDropsOn > 0.5) {
        float h = dropHeight(uv);
        if (h > 0.0) {
            float hx = dropHeight(uv + vec2(uDropTexel.x, 0.0)) - dropHeight(uv - vec2(uDropTexel.x, 0.0));
            float hy = dropHeight(uv + vec2(0.0, uDropTexel.y)) - dropHeight(uv - vec2(0.0, uDropTexel.y));
            grad = vec2(hx, hy) * 0.5;
            lens = min(h / 1.2, 1.0) * uWet;
            offset = -grad * 14.0 * lens * uDropTexel;
        }
    }
    vec2 suv = clamp(uv + offset, vec2(0.0), vec2(1.0));
    vec3 col = TEX(uDetail, suv).rgb;
    float plate = uPlateOn;
    if (plate > 0.5) col += TEX(uPlateCache, suv).rgb;

    // Stars and the real moon on clear nights, crisp at 1080p.
    float clearSky = 1.0 - cloud * 0.9;
    if (night * clearSky > 0.02) {
        vec2 sp = depth(p, 0.1) * 300.0;
        vec2 sid = floor(sp);
        float hs = hash(sid);
        if (plate < 0.5 && hs > 0.9965) {
            vec2 so = hash2(sid + 2.0) * 0.6 + 0.2;
            float sd = length(fract(sp) - so);
            float tw = 0.6 + 0.4 * sin(t * (1.0 + 2.0 * hash(sid + 4.0)) + hs * 40.0);
            col += vec3(1.0, 0.95, 0.88) * smoothstep(0.22, 0.0, sd) * tw * night * clearSky
                 * smoothstep(0.25, 0.7, uv.y) * (0.5 + 0.5 * hash(sid + 6.0));
        }
        vec2 mc = vec2(0.60 * uAspect, 0.905) + uFocus * vec2(0.035 * uAspect, 0.035) * 0.2;
        float mr = 0.034;
        vec2 mp = depth(p, 0.0) + offset * vec2(uAspect, 1.0);
        vec4 m = moon(mp, mc, mr, uMoon.x);
        float vis = night * smoothstep(0.75, 0.25, cloud);
        // Over a city photograph the moon shows only in open sky, and only on the night still.
        if (plate > 0.5) {
            float open = TEX(uPlateNightMask, plateUV(mc / vec2(uAspect, 1.0))).r;
            vis *= open * (1.0 - uPlateMix);
        }
        float glow = exp(-max(length(mp - mc) - mr, 0.0) * 28.0) * 0.35 * uMoon.y;
        col += uHighlight * 0.4 * glow * vis + vec3(0.9, 0.92, 1.0) * glow * 0.2 * vis;
        col = mix(col, m.rgb, m.a * vis);
    }

    // Droplet shading: a slight lens brightening, a dark edge away from the light, a faint caustic
    // on the lit edge and a sharp glint from the key light.
    if (lens > 0.0) {
        float slope = length(grad);
        float edge = min(slope * 0.9, 1.0) * lens;
        float away = clamp(grad.y * 0.8, -1.0, 1.0);
        col *= (1.0 + 0.06 * lens) * (1.0 - edge * 0.35 * (0.5 + 0.5 * away));
        vec3 n = normalize(vec3(-grad * 0.9, 1.0));
        vec3 halfv = normalize(vec3(-0.21, 0.33, 0.92));
        float glint = pow(max(dot(n, halfv), 0.0), 160.0) * lens;
        col += vec3(1.0) * glint * (0.8 + 0.2 * day);
        col += mix(vec3(0.75, 0.8, 0.9), uHighlight, 0.3) * edge * clamp(-away, 0.0, 1.0) * 0.08;
    }

    float dither = fract(sin(dot(uv * vec2(1920.0, 1080.0), vec2(12.9898, 78.233))) * 43758.5453);
    col += (dither - 0.5) * (1.0 / 255.0);
    col *= smoothstep(0.0, 1.0, uIntro);
    FRAGCOLOR = vec4(clamp(col, 0.0, 1.0), 1.0);
}
