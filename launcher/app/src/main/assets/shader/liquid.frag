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

// Remotif "liquid": seven spheres of mercury orbit one another and fuse. The cluster is a
// smooth-union signed distance field, ray-marched, with normals taken from the field, so
// every drop swells toward its neighbours, necks, pinches and separates for real. Shading is a
// chrome reflection of an analytic studio (soft boxes, horizon, two colour rims) with a
// fresnel film and per-channel dispersion. It sits on the right two thirds; the left stays
// calm for text.
// colors: A1 left rim light, A2 studio fill, B1 right rim light, B2 deepest studio, highlight
// soft-box white. softness = how far the drops fuse, deformation = orbit energy.

float smin(float a, float b, float k) {
    float h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
    return mix(b, a, h) - k * h * (1.0 - h);
}

vec3 orbit(float i, float t) {
    float e = 0.55 + 0.9 * uDeformation;
    float a = t * (0.31 + 0.07 * i) + i * 2.399;
    float b = t * (0.23 + 0.05 * i) + i * 1.713;
    return vec3(sin(a) * 0.95 * e, cos(b) * 0.75 * e, sin(a * 1.3 + b) * 0.8 * e) * (0.55 + 0.12 * i) * 0.78;
}

float scene(vec3 p, float t, float k) {
    float d = length(p - orbit(0.0, t)) - 0.62;
    d = smin(d, length(p - orbit(1.0, t)) - 0.46, k);
    d = smin(d, length(p - orbit(2.0, t)) - 0.40, k);
    d = smin(d, length(p - orbit(3.0, t)) - 0.36, k);
    d = smin(d, length(p - orbit(4.0, t)) - 0.30, k);
    d = smin(d, length(p - orbit(5.0, t)) - 0.26, k);
    d = smin(d, length(p - orbit(6.0, t)) - 0.22, k);
    return d;
}

vec3 studio(vec3 r) {
    float y = r.y * 0.5 + 0.5;
    vec3 col = mix(uColB2, uColA2, smoothstep(0.0, 1.0, y));
    // Horizon band and two long soft boxes that drift past, so reflections slide over the metal.
    col += uColA2 * 1.4 * exp(-pow((r.y + 0.05) * 5.0, 2.0));
    float box1 = smoothstep(0.80, 0.93, sin(r.x * 2.4 + r.z * 1.2 + uTime * 0.35)) * smoothstep(0.1, 0.5, r.y);
    float box2 = smoothstep(0.88, 0.97, sin(r.z * 2.9 - r.x * 1.6 - uTime * 0.27 + 2.0)) * smoothstep(-0.2, 0.3, r.y);
    col += uHighlight * (box1 * 1.5 + box2 * 1.0);
    col += uColA1 * 1.7 * pow(max(dot(r, normalize(vec3(-1.0, 0.25, 0.4))), 0.0), 6.0);
    col += uColB1 * 1.9 * pow(max(dot(r, normalize(vec3(1.0, -0.1, 0.6))), 0.0), 6.0);
    return col;
}

void main() {
    vec2 uv = vUV;
    vec2 p = vec2((uv.x - 0.5) * uAspect, uv.y - 0.5) * 2.0;
    p += uFocus * 0.08;
    vec2 c = p - vec2(0.55, 0.02);
    float grow = smoothstep(0.0, 1.0, uIntro);

    vec3 bg = mix(uBgBottom, uBgTop, uv.y);
    float halo = exp(-dot(c, c) * 1.1);
    bg += mix(uColB1, uColA1, 0.5 + 0.5 * sin(uTime * 0.2)) * halo * 0.18 * uIntensity;
    // Contact glow below the cluster, as if on glossy black.
    vec2 fl = (p - vec2(0.62, -0.95)) * vec2(0.8, 3.2);
    bg += uColA2 * 0.35 * exp(-dot(fl, fl)) * grow;
    vec3 col = bg;

    float k = 0.3 + uSoftness * 0.78;
    float tt = uTime * 0.9;
    vec3 ro = vec3(0.0, 0.0, -3.2);
    vec3 rd = normalize(vec3(c, 1.8));
    float cy = uTime * 0.17, sy = sin(cy), cyy = cos(cy);
    // Orbit the cluster instead of the camera by rotating the sample space.
    ro = vec3(cyy * ro.x + sy * ro.z, ro.y, -sy * ro.x + cyy * ro.z);
    rd = vec3(cyy * rd.x + sy * rd.z, rd.y, -sy * rd.x + cyy * rd.z);

    // Bound the field: skip rays that cannot touch it.
    float bound = 2.6 * mix(0.2, 1.0, grow);
    float b = dot(ro, rd);
    float disc = b * b - (dot(ro, ro) - bound * bound);
    if (disc > 0.0) {
        float t = max(0.0, -b - sqrt(disc));
        float hit = 0.0;
        for (int i = 0; i < 44; i++) {
            float d = scene(ro + rd * t, tt, k);
            if (d < 0.002) { hit = 1.0; break; }
            t += d * 0.92;
            if (t > 7.5) break;
        }
        if (hit > 0.5) {
            vec3 pos = ro + rd * t;
            vec2 e = vec2(0.003, -0.003);
            vec3 n = normalize(e.xyy * scene(pos + e.xyy, tt, k) + e.yyx * scene(pos + e.yyx, tt, k)
                             + e.yxy * scene(pos + e.yxy, tt, k) + e.xxx * scene(pos + e.xxx, tt, k));
            float ndv = clamp(dot(n, -rd), 0.0, 1.0);
            vec3 r0 = reflect(rd, n);
            // Dispersion: each channel reflects a hair off, so edges split like glass.
            vec3 refl = vec3(studio(normalize(r0 + n * 0.035)).r, studio(r0).g, studio(normalize(r0 - n * 0.035)).b);
            float fres = pow(1.0 - ndv, 3.0);
            vec3 film = 0.5 + 0.5 * cos(6.2831853 * (ndv * 1.2 + vec3(0.0, 0.33, 0.67) + uTime * 0.05));
            vec3 mercury = refl * (0.55 + 0.6 * fres);
            mercury = mix(mercury, mercury * film * 1.8, 0.35 * uIntensity);
            mercury += uHighlight * pow(clamp(dot(r0, normalize(vec3(-0.4, 0.8, -0.5))), 0.0, 1.0), 40.0) * 1.2;
            float edge = smoothstep(0.0, 0.03, 0.0 + (t < 7.0 ? 1.0 : 0.0));
            col = mix(col, mercury, edge * grow);
        }
    }

    float vig = smoothstep(1.9, 0.35, length(p * vec2(0.85, 1.0)));
    col *= mix(0.55, 1.0, vig);
    col = max(col, 0.0);
    col = 1.0 - exp(-col * 1.35);
    col = pow(col, vec3(0.94));
    float dither = fract(sin(dot(uv * vec2(1920.0, 1080.0), vec2(12.9898, 78.233))) * 43758.5453);
    col += (dither - 0.5) * (1.0 / 255.0);
    col *= smoothstep(0.0, 0.7, uIntro);
    FRAGCOLOR = vec4(col, 1.0);
}
