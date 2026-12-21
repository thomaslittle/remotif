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

// Remotif "orrery": a polished-brass armillary sphere. Four rings hang in gimbals, each turning
// about its own axis at its own rate, so the assembly never repeats; each ring is engraved with
// degree ticks and carries a lit bead on its own orbit, and a glowing core burns at the centre.
// Everything is ray-marched signed-distance geometry with normals from the field, shaded as
// metal against an analytic studio, over a drifting starfield. It sits on the right two thirds;
// text stays left.
// colors: A1 bright brass, A2 dark brass, B1 core and bead glow, B2 deep studio, highlight bead
// white-hot. softness = glow bloom, deformation = how fast the gimbals swing.

mat3 gM[4];

mat3 rotX(float a) {
    float c = cos(a), s = sin(a);
    return mat3(1.0, 0.0, 0.0, 0.0, c, -s, 0.0, s, c);
}

mat3 rotZ(float a) {
    float c = cos(a), s = sin(a);
    return mat3(c, -s, 0.0, s, c, 0.0, 0.0, 0.0, 1.0);
}

void prepare(float t) {
    float k = 0.5 + 1.1 * uDeformation;
    gM[0] = rotX(t * 0.21 * k + 0.4) * rotZ(t * 0.13 * k);
    gM[1] = rotX(-t * 0.29 * k + 1.9) * rotZ(t * 0.17 * k + 0.6);
    gM[2] = rotX(t * 0.37 * k + 3.1) * rotZ(-t * 0.23 * k + 1.2);
    gM[3] = rotX(-t * 0.47 * k + 4.4) * rotZ(t * 0.31 * k + 2.0);
}

float torus(vec3 p, float R, float r) {
    vec2 q = vec2(length(p.xz) - R, p.y);
    return length(q) - r;
}

// d: nearest surface, id: 0 core, 1..4 rings; bd: nearest bead surface.
float map(vec3 p, float t, out float id, out float bd) {
    float d = length(p) - 0.34;
    id = 0.0;
    float r;
    r = torus(gM[0] * p, 1.62, 0.05); if (r < d) { d = r; id = 1.0; }
    r = torus(gM[1] * p, 1.34, 0.055); if (r < d) { d = r; id = 2.0; }
    r = torus(gM[2] * p, 1.06, 0.055); if (r < d) { d = r; id = 3.0; }
    r = torus(gM[3] * p, 0.78, 0.045); if (r < d) { d = r; id = 4.0; }
    // Beads ride each ring: ring space position rotated back to world space (v * M = M^T v).
    float a0 = t * 0.9, a1 = -t * 1.1 + 1.0, a2 = t * 1.35 + 2.0, a3 = -t * 1.7 + 3.0;
    bd = length(p - vec3(cos(a0) * 1.62, 0.0, sin(a0) * 1.62) * gM[0]) - 0.085;
    bd = min(bd, length(p - vec3(cos(a1) * 1.34, 0.0, sin(a1) * 1.34) * gM[1]) - 0.08);
    bd = min(bd, length(p - vec3(cos(a2) * 1.06, 0.0, sin(a2) * 1.06) * gM[2]) - 0.075);
    bd = min(bd, length(p - vec3(cos(a3) * 0.78, 0.0, sin(a3) * 0.78) * gM[3]) - 0.07);
    if (bd < d) { d = bd; id = 5.0; }
    return d;
}

vec3 rimLight(vec3 r) {
    return uColB1 * 1.4 * pow(max(dot(r, normalize(vec3(0.9, -0.1, 0.5))), 0.0), 5.0);
}

vec3 studio(vec3 r) {
    float y = r.y * 0.5 + 0.5;
    vec3 col = mix(uColB2, uColA2 * 0.8, smoothstep(0.0, 1.0, y));
    col += uColA1 * 1.2 * exp(-pow((r.y + 0.1) * 4.0, 2.0));
    float box1 = smoothstep(0.78, 0.92, sin(r.x * 2.2 + r.z * 1.1 + uTime * 0.25)) * smoothstep(0.0, 0.5, r.y);
    float box2 = smoothstep(0.86, 0.97, sin(r.z * 2.7 - r.x * 1.5 - uTime * 0.2 + 2.0)) * smoothstep(-0.3, 0.3, r.y);
    col += uHighlight * (box1 * 1.4 + box2 * 0.9);
    col += rimLight(r);
    return col;
}

float hash2(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

void main() {
    vec2 uv = vUV;
    vec2 p = vec2((uv.x - 0.5) * uAspect, uv.y - 0.5) * 2.0;
    p += uFocus * 0.08;
    vec2 c = p - vec2(0.55, 0.0);
    float grow = smoothstep(0.0, 1.0, uIntro);

    // Starfield drifting slowly past, plus a warm haze behind the sphere.
    vec3 col = mix(uBgBottom, uBgTop, uv.y);
    vec2 g = (p + vec2(uTime * 0.012, 0.0)) * 60.0;
    vec2 id2 = floor(g);
    float h = hash2(id2);
    col += vec3(0.85, 0.9, 1.0) * step(0.975, h) * smoothstep(0.34, 0.0, length(fract(g) - 0.5))
           * (0.5 + 0.5 * sin(uTime * 1.5 + h * 70.0)) * 0.8;
    col += uColB1 * exp(-dot(c, c) * 1.5) * 0.16 * uIntensity;

    float t = uTime;
    prepare(t);
    vec3 ro = vec3(0.0, 0.0, -4.6);
    vec3 rd = normalize(vec3(c, 2.2));
    float tilt = 0.28 + 0.05 * sin(uTime * 0.2);
    float cy = cos(tilt), sy = sin(tilt);
    ro = vec3(ro.x, cy * ro.y - sy * ro.z, sy * ro.y + cy * ro.z);
    rd = vec3(rd.x, cy * rd.y - sy * rd.z, sy * rd.y + cy * rd.z);

    float bound = 2.0 * mix(0.3, 1.0, grow);
    float b = dot(ro, rd);
    float disc = b * b - (dot(ro, ro) - bound * bound);
    float glow = 0.0;
    if (disc > 0.0) {
        float tt = max(0.0, -b - sqrt(disc));
        float tEnd = -b + sqrt(disc);
        float hit = 0.0, hid = 0.0, bd = 0.0, dd;
        float sid;
        for (int i = 0; i < 44; i++) {
            dd = map(ro + rd * tt, t, sid, bd);
            // Light gathers around the beads and the core as the ray passes them.
            glow += 0.0016 / (0.004 + bd * bd * 9.0);
            if (dd < 0.0015) { hit = 1.0; hid = sid; break; }
            tt += dd * 0.9;
            if (tt > tEnd) break;
        }
        if (hit > 0.5) {
            vec3 pos = ro + rd * tt;
            vec2 e = vec2(0.002, -0.002);
            float i1, b1;
            vec3 n = normalize(e.xyy * map(pos + e.xyy, t, i1, b1) + e.yyx * map(pos + e.yyx, t, i1, b1)
                             + e.yxy * map(pos + e.yxy, t, i1, b1) + e.xxx * map(pos + e.xxx, t, i1, b1));
            float ndv = clamp(dot(n, -rd), 0.0, 1.0);
            vec3 r0 = reflect(rd, n);
            vec3 metal;
            if (hid < 0.5) {
                // The core: a hot ember.
                metal = mix(uColB1, uHighlight, pow(ndv, 2.0)) * (2.4 + 0.5 * sin(uTime * 2.0));
            } else if (hid > 4.5) {
                metal = mix(uHighlight, uColB1, 0.3) * 1.8;
            } else {
                int ri = int(hid + 0.5) - 1;
                vec3 q = ri == 0 ? gM[0] * pos : ri == 1 ? gM[1] * pos : ri == 2 ? gM[2] * pos : gM[3] * pos;
                float ang = atan(q.z, q.x);
                // Degree ticks engraved around the ring, longer every tenth.
                float tick = smoothstep(0.82, 0.96, sin(ang * 90.0)) * (0.55 + 0.45 * step(0.9, sin(ang * 9.0)));
                vec3 brass = mix(uColA2, uColA1, 0.5 + 0.5 * ndv);
                vec3 refl = studio(r0) * brass * 1.15;
                metal = refl * (1.0 - 0.55 * tick * smoothstep(0.2, 0.9, abs(n.y) + 0.3))
                        + uHighlight * pow(1.0 - ndv, 4.0) * 0.18;
            }
            col = metal;
        }
        col += (uColB1 * 0.5 + uHighlight * 0.2) * glow * (0.5 + uSoftness) * grow * uIntensity;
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
