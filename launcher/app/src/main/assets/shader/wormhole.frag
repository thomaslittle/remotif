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

// Remotif "wormhole": a flight down an endless hexagonal tunnel. Every pixel is intersected
// analytically with the six faces (depth = 1 / hex-norm), so the geometry is real perspective:
// faces foreshorten, panel seams converge on a vanishing point, and the whole bore bends along
// a winding path with parallax. Faces are lit by a rotating key light, light packets run down the seams, gates
// sweep past as bright rings and the three colour channels refract slightly differently.
// colors: A1 seam light, A2 lit panel, B1 core glow, B2 deepest shadow, highlight gate/packet.
// softness = fog, deformation = how hard the bore winds, intensity = glow gain.

float hash(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

// Lateral offset of the tunnel axis at path position s.
vec2 path(float s) {
    float d = 0.35 + 1.15 * uDeformation;
    return d * vec2(sin(s * 0.21) + 0.6 * sin(s * 0.113 + 1.0), 0.7 * cos(s * 0.17) + 0.4 * sin(s * 0.071));
}

float hexNorm(vec2 q) {
    q = abs(q);
    return max(q.y, q.x * 0.8660254 + q.y * 0.5);
}

vec3 tunnel(vec2 p, float travel) {
    // Where the bore's centre falls on screen depends on depth; settle depth in three passes.
    float z = 1.0 / max(hexNorm(p), 0.001);
    for (int i = 0; i < 3; i++) {
        vec2 c = (path(travel + z) - path(travel)) / (z + 0.6);
        z = 1.0 / max(hexNorm(p - c), 0.001);
    }
    vec2 c = (path(travel + z) - path(travel)) / (z + 0.6);
    vec2 q = p - c;
    float r = max(hexNorm(q), 0.001);
    float s = travel + z;

    float ang = atan(q.y, q.x);
    float face = floor(ang / 1.0471976 + 6.0);
    float th = (face - 6.0) * 1.0471976 + 0.5235988;
    vec2 loc = vec2(cos(th) * q.x + sin(th) * q.y, -sin(th) * q.x + cos(th) * q.y);
    float u = loc.y / (loc.x * 1.1547005) * 0.5 + 0.5;

    // Key light turns slowly around the bore; each face takes a different share of it.
    float lightAng = uTime * 0.35;
    float lit = 0.5 + 0.5 * cos(th - lightAng);
    float fogK = 0.035 + uSoftness * 0.20;
    float fog = exp(-z * fogK);

    // Panels: 3 across, one per metre of travel, with seams that thicken in the distance
    // so they never alias.
    float w = 0.018 + z * 0.0016;
    vec2 g = vec2(u * 3.0, s);
    vec2 cell = floor(g);
    vec2 f = fract(g);
    float near = 1.0 - smoothstep(9.0, 30.0, z);
    float seam = (1.0 - smoothstep(0.0, w * 3.0, min(min(f.x, 1.0 - f.x), min(f.y, 1.0 - f.y) * 0.34))) * near;
    float rnd = hash(cell + face * 7.31);
    float plate = 0.55 + 0.45 * rnd;
    // A bevel inside each panel: brighter toward the top edge so it reads as raised metal.
    float bevel = smoothstep(0.0, 0.5, f.y) * 0.5 + 0.5;

    vec3 col = mix(uColB2, uColA2, (0.25 + 0.75 * lit) * plate * bevel);

    // Light packets: chosen cells flash as they pass, running down the seams.
    float pk = step(0.86, hash(vec2(cell.x + face * 3.0, floor(s * 0.5 - uTime * 2.0))));
    float run = exp(-8.0 * abs(fract(s * 0.5 - uTime * 2.0) - 0.5));
    col += uHighlight * pk * run * 0.9 * smoothstep(0.35, 0.5, f.x) * smoothstep(0.65, 0.5, f.x) * 3.0;
    col += uColA1 * seam * (0.55 + 0.9 * lit) * uIntensity;

    // Corner rails glow where two faces meet; some panels are lit screens that breathe.
    float rail = (1.0 - smoothstep(0.0, 0.05, min(u, 1.0 - u))) * (0.7 + 0.3 * sin(s * 2.0 - uTime * 6.0));
    col += uColB1 * rail * 1.5 * uIntensity * (0.4 + 0.6 * near);
    float scr = step(0.78, rnd) * (0.5 + 0.5 * sin(uTime * 2.2 + rnd * 40.0)) * near;
    col += mix(uColA1, uColB1, rnd) * scr * 0.42 * smoothstep(0.0, 0.2, f.x) * smoothstep(1.0, 0.8, f.x) * bevel * uIntensity;

    // Gates: a bright ring every eight metres, with a pulse travelling outward along each.
    float gate = abs(fract(s * 0.125) - 0.5);
    float ring = exp(-pow(gate * 8.0, 2.0) * 90.0);
    col += uHighlight * ring * (1.3 + 0.7 * sin(uTime * 3.0 + face)) * uIntensity;

    col *= fog;
    col = mix(col, uColB1 * 0.35 + uColA2 * 0.15, smoothstep(14.0, 34.0, z));
    // Distance resolves to the core: a hot white-to-colour glow at the vanishing point.
    float core = exp(-r * r * 12.0);
    col += (uColB1 * core * 0.9 + uHighlight * core * core * core * 1.4) * uIntensity;
    return col;
}

void main() {
    vec2 uv = vUV;
    vec2 p = vec2((uv.x - 0.5) * uAspect, uv.y - 0.5) * 2.0;
    p += uFocus * 0.22;
    float rr = length(p);
    float roll = 0.5 * sin(uTime * 0.23) + 0.25 * sin(uTime * 0.51 + 1.0) + uFocus.x * 0.35;
    vec2 pr = vec2(cos(roll) * p.x - sin(roll) * p.y, sin(roll) * p.x + cos(roll) * p.y);

    // Launch: the first second the camera is thrown down the bore.
    float launch = 1.0 - smoothstep(0.0, 1.0, uIntro);
    float travel = uTime * 4.5 + launch * launch * 30.0;

    vec3 col;
    col.r = tunnel(pr * 0.992, travel).r;
    col.g = tunnel(pr * 1.000, travel).g;
    col.b = tunnel(pr * 1.011, travel).b;

    // Speed streaks radiating from the vanishing point.
    float a = atan(p.y, p.x) * 24.0;
    float sid = floor(a);
    float sh = hash(vec2(sid, 3.7));
    float head = fract(uTime * (0.6 + sh * 0.9) + sh * 9.0);
    float rad = rr * 0.5;
    float streak = smoothstep(0.5, 0.0, abs(fract(a) - 0.5)) * step(0.7, sh) *
                   smoothstep(0.0, 0.05, head - rad) * smoothstep(0.22, 0.0, head - rad);
    col += uHighlight * streak * 0.5 * smoothstep(0.25, 1.1, rr);

    float vig = smoothstep(1.75, 0.35, rr);
    col *= mix(0.5, 1.0, vig);
    col = mix(mix(uBgBottom, uBgTop, vUV.y), col, 1.0);
    col = max(col, 0.0);
    col = 1.0 - exp(-col * 1.25);
    col = pow(col, vec3(0.92));
    float dither = fract(sin(dot(uv * vec2(1920.0, 1080.0), vec2(12.9898, 78.233))) * 43758.5453);
    col += (dither - 0.5) * (1.0 / 255.0);
    col *= smoothstep(0.0, 0.7, uIntro);
    FRAGCOLOR = vec4(col, 1.0);
}
