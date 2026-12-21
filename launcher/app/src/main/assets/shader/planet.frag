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

// Remotif "planet": a world seen from orbit. The sphere is intersected analytically and every
// pixel's continent, cloud and city layer is evaluated in the planet's own rotating frame, so
// land really turns under the clouds, which turn at their own pace and cast shadows. The sun
// circles slowly, sweeping the terminator across the surface (dawn light, then dusk, then city
// lights on the dark side), atmosphere scatters at the limb, the ocean takes a sun glint, and a
// moon crosses in front of the planet on its own orbit. It sits on the right; text stays left.
// colors: A1 land, A2 ocean, B1 atmosphere, B2 deep night, highlight cloud/city light.
// softness = atmosphere depth, deformation = cloud cover, intensity = city lights and glow.

float hash(vec3 p) {
    return fract(sin(dot(p, vec3(127.1, 311.7, 74.7))) * 43758.5453);
}

float noise(vec3 p) {
    vec3 i = floor(p);
    vec3 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(mix(hash(i), hash(i + vec3(1.0, 0.0, 0.0)), f.x),
                   mix(hash(i + vec3(0.0, 1.0, 0.0)), hash(i + vec3(1.0, 1.0, 0.0)), f.x), f.y),
               mix(mix(hash(i + vec3(0.0, 0.0, 1.0)), hash(i + vec3(1.0, 0.0, 1.0)), f.x),
                   mix(hash(i + vec3(0.0, 1.0, 1.0)), hash(i + vec3(1.0, 1.0, 1.0)), f.x), f.y), f.z);
}

float fbm(vec3 p) {
    float a = 0.5;
    float s = 0.0;
    for (int i = 0; i < 5; i++) {
        s += a * noise(p);
        p = p * 2.03 + 11.7;
        a *= 0.5;
    }
    return s;
}

vec3 rotY(vec3 p, float a) {
    float c = cos(a), s = sin(a);
    return vec3(c * p.x + s * p.z, p.y, -s * p.x + c * p.z);
}

vec3 tilt(vec3 p) {
    float a = 0.41;
    float c = cos(a), s = sin(a);
    return vec3(p.x, c * p.y - s * p.z, s * p.y + c * p.z);
}

float sphere(vec3 ro, vec3 rd, vec3 c, float r) {
    vec3 oc = c - ro;
    float tca = dot(oc, rd);
    float d2 = dot(oc, oc) - tca * tca;
    if (d2 > r * r) return -1.0;
    return tca - sqrt(r * r - d2);
}

vec3 stars(vec2 p) {
    vec2 g = p * 70.0;
    vec2 id = floor(g);
    float h = fract(sin(dot(id, vec2(127.1, 311.7))) * 43758.5453);
    float star = step(0.975, h) * smoothstep(0.36, 0.0, length(fract(g) - 0.5));
    float tw = 0.55 + 0.45 * sin(uTime * 1.6 + h * 80.0);
    return mix(vec3(0.8, 0.88, 1.0), vec3(1.0, 0.9, 0.78), fract(h * 37.0)) * star * tw;
}

void main() {
    vec2 uv = vUV;
    vec2 p = vec2((uv.x - 0.5) * uAspect, uv.y - 0.5) * 2.0;
    p += uFocus * 0.07;
    float grow = smoothstep(0.0, 1.0, uIntro);

    vec3 col = mix(uBgBottom, uBgTop, uv.y);
    col += stars(p) * (0.6 + 0.4 * uIntensity);

    vec3 ro = vec3(0.0);
    vec2 c2 = p - vec2(0.58, -0.12);
    vec3 rd = normalize(vec3(c2, 1.9));
    vec3 C = vec3(0.0, 0.0, 3.6);
    float R = 1.4 * mix(0.6, 1.0, grow);
    float th = uTime * 0.045 + 0.45;
    vec3 sun = normalize(vec3(sin(th) * 1.0, 0.28, -cos(th) * 0.9 - 0.15));

    // Moon: its own orbit, crossing in front of and behind the planet.
    float ma = uTime * 0.11 + 0.8;
    vec3 M = C + vec3(cos(ma) * 2.9, sin(ma * 0.7) * 0.55, sin(ma) * 2.2);
    float MR = 0.2;

    float tp = sphere(ro, rd, C, R);
    float tm = sphere(ro, rd, M, MR);

    // Atmosphere halo outside the limb: closest approach of the ray to the planet centre.
    vec3 oc = C - ro;
    float closest = length(oc - rd * dot(oc, rd));
    float halo = exp(-max(closest - R, 0.0) * (9.0 - 4.0 * uSoftness));
    float sideLit = clamp(dot(normalize(rd * dot(oc, rd) - oc), sun) * 0.5 + 0.65, 0.0, 1.0);
    if (tp < 0.0) col += uColB1 * halo * sideLit * 0.8 * uIntensity;

    float drawMoonFirst = (tm > 0.0 && (tp < 0.0 || tm < tp)) ? 1.0 : 0.0;

    if (tp > 0.0) {
        vec3 pos = ro + rd * tp;
        vec3 n = (pos - C) / R;
        float ndv = clamp(dot(n, -rd), 0.0, 1.0);
        vec3 q = tilt(rotY(n, uTime * 0.07));
        float elev = fbm(q * 2.1);
        float coast = smoothstep(0.495, 0.515, elev);
        float lat = abs(q.y);
        float mount = smoothstep(0.58, 0.72, elev);
        vec3 land = mix(uColA1 * 0.8, uColA1 * 1.35 + uHighlight * 0.1, mount);
        land = mix(land, uHighlight * 0.92, smoothstep(0.86, 0.96, lat + (elev - 0.5) * 0.2));
        vec3 ocean = mix(uColA2 * 0.45, uColA2 * 1.1, smoothstep(0.2, 0.5, elev));
        vec3 surf = mix(ocean, land, coast);

        float dl = dot(n, sun);
        float day = smoothstep(-0.10, 0.28, dl);
        float diff = clamp(dl, 0.0, 1.0);

        // Clouds drift at their own rate; a second sample shifted toward the sun is their shadow.
        vec3 cq = tilt(rotY(n, uTime * 0.095 + 1.0));
        float cover = 0.60 - 0.2 * uDeformation;
        float cloud = smoothstep(cover, cover + 0.2, fbm(cq * 3.2 + vec3(0.0, uTime * 0.01, 0.0)));
        float shadow = smoothstep(cover, cover + 0.2, fbm((cq + sun * 0.035) * 3.2));
        surf *= 1.0 - 0.35 * shadow * (1.0 - cloud);

        vec3 lit = surf * (0.02 + diff * 1.15);
        // Ocean glint of the sun.
        vec3 r = reflect(rd, n);
        float glint = pow(clamp(dot(r, sun), 0.0, 1.0), 70.0) * (1.0 - coast) * (1.0 - cloud);
        lit += uHighlight * glint * 1.3 * day;
        // Clouds: bright on the day side, a faint cool trace on the night side.
        lit = mix(lit, uHighlight * (0.04 + diff * 1.05) + uColB1 * 0.04, cloud * 0.85);

        // City lights on the dark side of the land.
        float cities = smoothstep(0.7, 0.9, noise(q * 46.0)) * smoothstep(0.5, 0.75, fbm(q * 5.0 + 3.0));
        float dark = 1.0 - smoothstep(-0.12, 0.10, dl);
        lit += mix(uHighlight, vec3(1.0, 0.75, 0.4), 0.6) * cities * coast * dark * (1.0 - cloud * 0.8) * 1.7 * uIntensity;

        // Scattering: a blue-hour band at the terminator and a bright rim on the lit limb.
        float rim = pow(1.0 - ndv, 2.6);
        float band = exp(-pow(dl * 5.0, 2.0)) * 0.5;
        lit += uColB1 * (rim * (0.2 + 0.9 * day) * 1.15 + band * rim * 1.4) * uIntensity;
        lit += uColB1 * 0.1 * rim;

        float edge = 1.0 - smoothstep(0.0, 0.012, 1.0 - ndv - 0.0);
        col = mix(col, lit, 1.0);
        col = max(col, 0.0);
        // Moon in front of the planet
        if (drawMoonFirst > 0.5) {
            vec3 mp = ro + rd * tm;
            vec3 mn = (mp - M) / MR;
            float md = clamp(dot(mn, sun), 0.0, 1.0);
            col = mix(vec3(0.02), mix(uColA2, uHighlight, 0.5) * 0.9, 1.0) * (0.03 + md * 1.2);
        }
    } else if (tm > 0.0) {
        vec3 mp = ro + rd * tm;
        vec3 mn = (mp - M) / MR;
        float md = clamp(dot(mn, sun), 0.0, 1.0);
        float crater = fbm(mn * 7.0);
        vec3 grey = mix(uColA2, uHighlight, 0.55) * (0.55 + 0.5 * crater);
        col = grey * (0.03 + md * 1.3);
    }

    float vig = smoothstep(2.0, 0.4, length(p * vec2(0.85, 1.0)));
    col *= mix(0.55, 1.0, vig);
    col = max(col, 0.0);
    col = 1.0 - exp(-col * 1.35);
    col = pow(col, vec3(0.94));
    float dither = fract(sin(dot(uv * vec2(1920.0, 1080.0), vec2(12.9898, 78.233))) * 43758.5453);
    col += (dither - 0.5) * (1.0 / 255.0);
    col *= smoothstep(0.0, 0.7, uIntro);
    FRAGCOLOR = vec4(col, 1.0);
}
