precision highp float;

VIN vec2 vUV;

uniform float uTime;
uniform float uIntro;
uniform float uAspect;
uniform float uSoftness;
uniform float uDeformation;
uniform float uIntensity;
uniform vec2 uFocus;

uniform vec3 uColA1;      // day zenith
uniform vec3 uColA2;      // day horizon
uniform vec3 uColB1;      // night zenith
uniform vec3 uColB2;      // night horizon
uniform vec3 uHighlight;  // light: sun, moon, lit cloud rims, dusk band
uniform vec3 uBgTop;
uniform vec3 uBgBottom;

// Live conditions, eased by the renderer (docs/designs.md "atmos").
uniform vec4 uWeather;    // cloud cover, rain, snow, fog (0-1 each)
uniform vec4 uSky;        // daylight (-1 night .. 1 noon), season phase (0-1 from Jan 1), flash (0-1), bolt seed
uniform float uMotes;     // seasonal motes strength (0-1)
uniform float uPlateMode;  // 1 when a photographic city (final pass) replaces this sky entirely
uniform float uBackdrop;  // 0 open sky, 1 city bokeh (warm), 2 city bokeh (neon)
uniform float uDetail;    // 1 when the atmos_glass pass draws stars, moon, precipitation and motes

// Remotif "atmos": a living sky behind native widgets. Every layer has a depth; focus moves near
// layers more than far ones, so navigating the UI gently turns the scene.

float hash(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x),
               mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

float fbm3(vec2 p) {
    float v = 0.0;
    float a = 0.5;
    for (int i = 0; i < 3; i++) {
        v += a * noise(p);
        p = p * 2.03 + vec2(17.1, 9.2);
        a *= 0.5;
    }
    return v;
}

float fbm(vec2 p) {
    float v = 0.0;
    float a = 0.5;
    for (int i = 0; i < 4; i++) {
        v += a * noise(p);
        p = p * 2.03 + vec2(17.1, 9.2);
        a *= 0.5;
    }
    return v;
}

vec2 depth(vec2 p, float d) {
    return p + uFocus * 0.035 * d;
}

// Falling streaks in a jittered column grid; one layer per depth.
float rainLayer(vec2 p, float scale, float speed, float slant, float t) {
    p.x += p.y * slant;
    vec2 q = p * vec2(scale, scale * 0.12);
    float col = floor(q.x);
    float r = hash(vec2(col, scale));
    float y = fract(q.y + t * speed * (0.8 + 0.4 * r) + r * 7.0);
    float x = abs(fract(q.x) - 0.5);
    float streak = smoothstep(0.08, 0.0, x) * smoothstep(0.0, 0.18, y) * smoothstep(0.62, 0.18, y);
    return streak * step(0.35, r);
}

// Soft flakes that sway as they fall.
float snowLayer(vec2 p, float scale, float speed, float t) {
    vec2 q = p * scale;
    q.y += t * speed;
    q.x += sin(q.y * 0.7 + t * 0.6) * 0.35;
    vec2 cell = floor(q);
    vec2 f = fract(q) - 0.5;
    float r = hash(cell);
    vec2 o = vec2(hash(cell + 3.1), hash(cell + 7.7)) - 0.5;
    float d = length(f - o * 0.6);
    float size = 0.06 + 0.1 * r;
    return smoothstep(size, size * 0.2, d) * step(0.45, r);
}

// Seasonal motes: autumn leaves, spring petals, summer fireflies, winter glints.
vec4 motes(vec2 p, float t, float season, float night) {
    vec2 q = p * 5.0;
    q.y += t * 0.18;
    q.x += t * 0.07 + sin(q.y * 0.5 + t * 0.3) * 0.6;
    vec2 cell = floor(q);
    vec2 f = fract(q) - 0.5;
    float r = hash(cell + 11.0);
    if (r < 0.82) return vec4(0.0);
    float a = t * (0.6 + r) + r * 6.28;
    vec2 o = (vec2(hash(cell + 1.3), hash(cell + 5.9)) - 0.5) * 0.5;
    vec2 d = f - o;
    d = mat2(cos(a), -sin(a), sin(a), cos(a)) * d;
    // Season 0..1 from January: winter 0/1, spring .25, summer .5, autumn .75.
    float autumn = smoothstep(0.62, 0.72, season) * smoothstep(0.95, 0.86, season);
    float spring = smoothstep(0.17, 0.25, season) * smoothstep(0.42, 0.34, season);
    float summer = smoothstep(0.42, 0.48, season) * smoothstep(0.66, 0.6, season);
    float winter = 1.0 - max(max(autumn, spring), summer);
    float leaf = smoothstep(0.11, 0.07, length(d * vec2(1.0, 2.4)));
    vec3 leafCol = mix(vec3(0.85, 0.36, 0.10), vec3(0.95, 0.66, 0.18), hash(cell + 2.0));
    float petal = smoothstep(0.08, 0.05, length(d * vec2(1.0, 1.7)));
    vec3 petalCol = vec3(0.98, 0.78, 0.82);
    float fly = smoothstep(0.09, 0.0, length(d)) * (0.5 + 0.5 * sin(t * 2.0 + r * 30.0)) * night;
    vec3 flyCol = vec3(1.0, 0.86, 0.45);
    float glint = smoothstep(0.05, 0.0, length(d)) * pow(0.5 + 0.5 * sin(t * 1.3 + r * 40.0), 6.0);
    vec3 glintCol = vec3(0.9, 0.95, 1.0);
    vec4 m = vec4(leafCol, leaf * 0.85) * autumn + vec4(petalCol, petal * 0.8) * spring
           + vec4(flyCol, fly) * summer + vec4(glintCol, glint * 0.8) * winter;
    return m;
}

// Piecewise-linear jag: straight segments with sharp kinks, like a real discharge.
float jag(float y, float freq, float seed) {
    float k = floor(y * freq);
    return mix(hash(vec2(k, seed)), hash(vec2(k + 1.0, seed)), fract(y * freq)) - 0.5;
}

float boltLine(vec2 uv, float x, float y0, float y1, float seed, float width) {
    if (uv.y < y0 || uv.y > y1) return 0.0;
    float d = abs(uv.x - x) * uAspect;
    float fade = smoothstep(y0, y0 + 0.04, uv.y) * smoothstep(y1, y1 - 0.12, uv.y);
    return (smoothstep(width, 0.0, d) + 0.3 * smoothstep(width * 9.0, 0.0, d)) * fade;
}

// One layer of out-of-focus lights: lens bokeh with a bright rim, a few drifting like traffic.
vec3 bokehLayer(vec2 p, float cell, float rmin, float rmax, float t, float seed, float neon, float drift, float density) {
    vec2 g = p / cell;
    g.x += drift * t * (hash(vec2(floor(g.y), seed)) - 0.5);
    vec2 id = floor(g);
    float h = hash(id + seed);
    if (h > density) return vec3(0.0);
    vec2 c = vec2(hash(id + seed + 1.7), hash(id + seed + 3.1)) * 0.4 + 0.3;
    // Stay inside the cell so no disc is ever clipped square.
    float r = min(mix(rmin, rmax, hash(id + seed + 5.3)) / cell, 0.28);
    float d = length(fract(g) - c) / r;
    // Disc with a brighter lens rim, and a soft bloom around it (kept inside the cell).
    float disc = smoothstep(1.0, 0.86, d) * (0.75 + 0.35 * smoothstep(0.55, 0.95, d));
    float bloom = exp(-max(d - 1.0, 0.0) * 3.2) * 0.22 * step(1.0, d) * smoothstep(0.5, 0.3, length(fract(g) - c));
    disc += bloom;
    float pick = hash(id + seed + 7.9);
    vec3 warm = pick < 0.45 ? vec3(1.0, 0.62, 0.25) : pick < 0.75 ? vec3(1.0, 0.9, 0.75)
              : pick < 0.88 ? vec3(1.0, 0.28, 0.2) : vec3(0.95, 0.75, 0.45);
    vec3 neonCol = pick < 0.3 ? vec3(1.0, 0.25, 0.65) : pick < 0.55 ? vec3(0.25, 0.8, 1.0)
                 : pick < 0.72 ? vec3(0.65, 0.35, 1.0) : pick < 0.88 ? vec3(1.0, 0.62, 0.3) : vec3(1.0, 0.95, 0.9);
    float flicker = 0.85 + 0.15 * sin(t * (0.6 + h * 2.0) + h * 30.0);
    return mix(warm, neonCol, neon) * disc * flicker * (0.45 + 0.55 * hash(id + seed + 11.0));
}

// A city seen through rain-streaked glass, far out of focus: skyline masses with lit windows,
// three depths of bokeh, a band of drifting traffic and wet-street reflections.
vec3 city(vec2 uv, float t, float day, float rain, float neon) {
    vec2 p = depth(uv, 0.3) * vec2(uAspect, 1.0);
    vec3 col = vec3(0.0);
    // Skyline: soft vertical masses, lit windows as a fine glow.
    // A hazy skyline: smoothly blended heights, far out of focus.
    float top = 0.34 + 0.3 * noise(vec2(p.x * 5.0, 2.0)) + 0.08 * noise(vec2(p.x * 13.0, 4.0));
    float mass = smoothstep(top + 0.08, top - 0.08, uv.y);
    col += mix(vec3(0.02, 0.018, 0.02), vec3(0.4, 0.42, 0.46), day) * mass * 0.5;
    // Light pollution: a broad glow over the city, warm or neon.
    float glow = smoothstep(0.75, 0.05, uv.y) * (0.55 + 0.45 * noise(p * 1.4 + vec2(t * 0.01, 0.0)));
    vec3 glowCol = mix(vec3(0.55, 0.28, 0.1), mix(vec3(0.5, 0.12, 0.4), vec3(0.1, 0.3, 0.5), noise(p * 0.9)), neon);
    col += glowCol * glow * 0.32 * (1.0 - day * 0.7);
    float lights = 1.0 - day * 0.85;
    vec3 b = vec3(0.0);
    b += bokehLayer(depth(uv, 0.5) * vec2(uAspect, 1.0), 0.05, 0.005, 0.012, t, 1.0, neon, 0.0, 0.34) * 0.8 * smoothstep(0.72, 0.15, uv.y);
    b += bokehLayer(depth(uv, 1.0) * vec2(uAspect, 1.0), 0.15, 0.02, 0.042, t, 2.0, neon, 0.0, 0.26) * 1.05 * smoothstep(0.68, 0.1, uv.y);
    b += bokehLayer(depth(uv, 1.6) * vec2(uAspect, 1.0), 0.42, 0.07, 0.118, t, 3.0, neon, 0.0, 0.2) * 0.85 * smoothstep(0.85, 0.0, uv.y);
    // Traffic: a band of lights that slowly drifts along the street.
    float band = smoothstep(0.12, 0.2, uv.y) * smoothstep(0.34, 0.24, uv.y);
    b += bokehLayer(depth(uv, 1.2) * vec2(uAspect, 1.0) + vec2(0.0, 0.5), 0.07, 0.01, 0.019, t, 9.0, neon, 0.06, 0.4) * band;
    col += b * lights;
    // Wet street: lights smear into vertical reflections below the horizon, stronger in rain.
    vec2 rq = vec2(uv.x, 0.36 - uv.y);
    if (uv.y < 0.3) {
        vec3 refl = bokehLayer(depth(vec2(rq.x, 0.3 + rq.y * 0.25), 1.0) * vec2(uAspect, 1.0), 0.13, 0.012, 0.034, t, 2.0, neon, 0.0, 0.22);
        col += refl * lights * (0.25 + 0.45 * rain) * smoothstep(0.3, 0.0, uv.y);
    }
    return col;
}

// A jagged bolt from the cloud base toward the horizon with one fork; x chosen per strike.
float bolt(vec2 uv, float seed) {
    float x0 = 0.25 + 0.55 * fract(seed * 13.7);
    float y = 1.0 - uv.y;
    float x = x0 + jag(y, 9.0, seed) * 0.09 + jag(y, 37.0, seed + 3.0) * 0.022;
    float main = boltLine(vec2(uv.x, y), x, 0.12, 0.86, seed, 0.0035);
    float yb = 0.38 + 0.12 * fract(seed * 7.3);
    float dir = fract(seed * 5.1) > 0.5 ? 1.0 : -1.0;
    float xb = x0 + jag(yb, 9.0, seed) * 0.09 + (y - yb) * 0.55 * dir
             + jag(y, 29.0, seed + 9.0) * 0.02;
    float branch = boltLine(vec2(uv.x, y), xb, yb, yb + 0.26, seed, 0.0022) * 0.7;
    return main + branch;
}

void main() {
    // The photographic city is the sky; rain, snow and lightning add over it from the detail pass.
    if (uPlateMode > 0.5) {
        FRAGCOLOR = vec4(0.0, 0.0, 0.0, 1.0);
        return;
    }
    vec2 uv = vUV;
    float t = uTime;
    float daylight = uSky.x;
    float season = uSky.y;
    float flash = uSky.z;
    float day = smoothstep(-0.15, 0.35, daylight);
    float night = 1.0 - day;
    float dusk = exp(-daylight * daylight * 18.0);
    float cloud = uWeather.x;
    float rain = uWeather.y;
    float snow = uWeather.z;
    float fog = uWeather.w;
    float storm = clamp(rain * cloud, 0.0, 1.0);

    // Sky: zenith to horizon, day to night, a warm band at dusk; clouds and storms grey it down.
    float h = smoothstep(1.0, 0.15, uv.y);
    vec3 zen = mix(uColB1, uColA1, day);
    vec3 hor = mix(uColB2, uColA2, day);
    vec3 col = mix(zen, hor, h);
    col += uHighlight * dusk * 0.35 * pow(h, 2.2);
    vec3 grey = vec3(dot(col, vec3(0.3, 0.5, 0.2)));
    col = mix(col, grey * 0.8, cloud * 0.45 + storm * 0.25);

    // City backdrop: lights below the sky, softened by fog and cloud.
    if (uBackdrop > 0.5) {
        float neon = step(1.5, uBackdrop);
        vec3 c = city(uv, t, day, rain, neon);
        col = col * (1.0 - 0.35 * smoothstep(0.7, 0.1, uv.y)) + c * (1.0 - 0.55 * fog);
    }

    // Sun or moon glow, high on the right, on the farthest layer.
    vec2 sp = depth(vec2(uv.x * uAspect, uv.y), 0.2);
    vec2 orb = vec2(0.60 * uAspect, 0.93 - 0.06 * (1.0 - abs(daylight)));
    float od = length(sp - orb);
    float clear = 1.0 - cloud * 0.85;
    col += uHighlight * (exp(-od * 6.5) * 0.32 + smoothstep(0.032, 0.022, od) * 0.55 * night * (1.0 - uDetail)) * clear;

    // Stars on clear nights, twinkling.
    if (uDetail < 0.5 && night * clear > 0.02) {
        vec2 sq = depth(uv, 0.1) * vec2(uAspect, 1.0) * 90.0;
        float hs = hash(floor(sq));
        float star = step(0.992, hs) * smoothstep(0.22, 0.0, length(fract(sq) - 0.5));
        star *= 0.55 + 0.45 * sin(t * 1.5 + hs * 40.0);
        col += vec3(0.95, 0.9, 0.8) * star * night * clear * smoothstep(0.3, 0.75, uv.y);
    }

    // Two cloud decks drifting at different depths; rims catch the light, flashes light them.
    for (int i = 0; i < 2; i++) {
        float fi = float(i);
        vec2 cp = depth(uv, 0.4 + fi * 0.5) * vec2(uAspect, 1.0);
        cp = cp * (1.6 + fi * 1.1) + vec2(t * (0.012 + fi * 0.01), 0.0);
        vec2 w = vec2(sin(cp.y * 0.9 + t * 0.05), cos(cp.x * 0.7 - t * 0.04)) * 0.35 * uDeformation;
        float n = i == 0 ? fbm(cp + w) : fbm3(cp + fi * 5.0 + w);
        float cover = mix(0.78, 0.38, cloud);
        float c = smoothstep(cover, cover + 0.22 + uSoftness * 0.2, n) * smoothstep(0.1, 0.55, uv.y + fi * 0.08);
        vec3 body = mix(col * 0.55, mix(vec3(0.16, 0.15, 0.14), vec3(0.7, 0.68, 0.64), day), 0.5 + 0.2 * fi);
        body = mix(body, body * 0.55, storm);
        float rim = smoothstep(cover + 0.05, cover + 0.2, n) - smoothstep(cover + 0.2, cover + 0.4, n);
        body += uHighlight * rim * (0.25 * day + 0.5 * dusk) * clear;
        body += vec3(0.75, 0.8, 1.0) * flash * 0.9;
        col = mix(col, body, c * (0.55 + 0.4 * cloud));
    }

    // Lightning bolt during a flash.
    if (uDetail < 0.5 && flash > 0.001) col += vec3(0.85, 0.9, 1.0) * bolt(depth(uv, 0.7), uSky.w) * flash * 1.6;

    // Fog: a soft haze rising from the bottom.
    if (fog > 0.01) {
        float haze = fog * smoothstep(0.75, 0.0, uv.y) * (0.6 + 0.4 * fbm3(uv * 3.0 + t * 0.03));
        col = mix(col, mix(hor, vec3(0.6), 0.4) * (0.6 + 0.4 * day), haze * 0.75);
    }

    // Rain: three depths, near streaks longer, brighter and faster.
    vec2 rp = uv * vec2(uAspect, 1.0);
    if (uDetail < 0.5 && rain > 0.01) {
    float r = 0.0;
    r += rainLayer(depth(rp, 0.6), 38.0, 2.6, 0.18, t) * 0.35;
    r += rainLayer(depth(rp, 1.0), 24.0, 3.4, 0.2, t) * 0.55;
    r += rainLayer(depth(rp, 1.6), 14.0, 4.6, 0.22, t) * 0.8;
    col += mix(vec3(0.55, 0.58, 0.62), uHighlight, 0.25) * r * rain * (0.55 + 0.45 * day + flash);
    }

    // Snow: three depths.
    if (uDetail < 0.5 && snow > 0.01) {
    float s = 0.0;
    s += snowLayer(depth(rp, 0.6), 16.0, 0.45, t) * 0.45;
    s += snowLayer(depth(rp, 1.0), 10.0, 0.7, t) * 0.7;
    s += snowLayer(depth(rp, 1.6), 6.0, 1.0, t);
    col += vec3(0.95, 0.96, 1.0) * s * snow;
    }

    // Seasonal motes on calm weather only.
    float calm = (1.0 - rain) * (1.0 - snow);
    if (uDetail < 0.5 && uMotes * calm > 0.01) {
        vec4 m = motes(depth(rp, 1.3), t, season, night);
        col = mix(col, m.rgb * (0.45 + 0.55 * day), clamp(m.a, 0.0, 1.0) * uMotes * calm);
    }

    // Global flash lift, vignette, tone, dither, intro.
    col += vec3(0.25, 0.27, 0.32) * flash * 0.35;
    float vig = smoothstep(1.35, 0.3, length((uv - 0.5) * vec2(1.0, 0.85)));
    col *= mix(0.6, 1.0, vig);
    col *= mix(0.85, 1.15, uIntensity);
    col = max(col, 0.0);
    col = 1.0 - exp(-col * 1.38);
    col = pow(col, vec3(0.95));
    float dither = fract(sin(dot(uv * vec2(1920.0, 1080.0), vec2(12.9898, 78.233))) * 43758.5453);
    col += (dither - 0.5) * (1.0 / 255.0);
    col *= smoothstep(0.0, 1.0, uIntro);
    FRAGCOLOR = vec4(col, 1.0);
}
