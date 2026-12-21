precision highp float;

VIN vec2 vUV;

uniform sampler2D uScene;   // the soft sky (640x360), already tone mapped
uniform vec2 uTexel;
uniform float uTime;
uniform float uIntro;
uniform float uAspect;
uniform float uIntensity;
uniform vec2 uFocus;
uniform vec3 uHighlight;
uniform vec4 uWeather;      // cloud, rain, snow, fog
uniform vec4 uSky;          // daylight, season, flash, bolt seed
uniform vec4 uWind;         // wind, current gust (eased on the CPU), hail, motes strength
uniform vec4 uMoon;         // cycle (0 new .. 0.5 full), lit fraction, seasonal flag, reduced motion

// Remotif "atmos" detail pass (960x540) over the soft sky: precipitation at three depths with
// wind, hail, a crisp lightning bolt, seasonal petals and frost on the glass.
// atmos_final composites it at 1080p with the droplet video, the real moon and the stars.

// One detail pixel is 1/540 of the height; keep thin lines at least that wide.
const float PX = 1.0 / 620.0;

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

vec3 scene(vec2 uv) {
    return TEX(uScene, clamp(uv, vec2(0.0), vec2(1.0))).rgb;
}

// ---- air: rain, snow, hail -------------------------------------------------------------------

float rainLayer(vec2 p, float cellW, float len, float speed, float width, float slant, float t, float seed) {
    p.x -= p.y * slant;
    p.y += t * speed;
    vec2 g = vec2(p.x / cellW, p.y / len);
    vec2 id = floor(g);
    float h = hash(id + seed);
    if (h > 0.55) return 0.0;
    float x = (fract(g.x) - (0.2 + 1.09 * h)) * cellW;
    float y = fract(g.y);
    float core = max(0.0, 1.0 - abs(x) / width);
    // Motion-blurred streak: bright head, long soft tail.
    float tail = 1.0 - y;
    float along = min(1.0, y * 8.0) * tail * tail * min(1.0, tail * 6.0);
    return core * along * (0.6 + 0.73 * h);
}

float snowLayer(vec2 p, float cell, float speed, float blur, float wind, float t, float seed) {
    p.y += t * speed;
    p.x += t * speed * wind * 1.6;
    vec2 g = p / cell;
    vec2 id = floor(g);
    float hx = hash(id + seed);
    if (hx > 0.42) return 0.0;
    vec2 h = vec2(hx, fract(hx * 37.17));
    vec2 c = 0.25 + 0.5 * vec2(fract(hx * 91.3), fract(hx * 53.9));
    c.x += sin(t * (0.8 + h.y) + h.x * 20.0) * 0.18;
    float r = (0.06 + 0.1 * h.y);
    float d = length(fract(g) - c);
    return smoothstep(r, r * (1.0 - blur), d) * (0.55 + 0.45 * h.y);
}

float hailLayer(vec2 p, float cell, float speed, float t, float seed) {
    p.y += t * speed;
    vec2 g = p / cell;
    vec2 id = floor(g);
    vec2 h = hash2(id + seed);
    if (h.x > 0.3) return 0.0;
    vec2 c = vec2(0.5, 0.5) + (hash2(id + seed + 5.0) - 0.5) * 0.6;
    vec2 d = fract(g) - c;
    d.y *= 0.22;
    float r = 0.028 + 0.018 * h.y;
    float core = smoothstep(r, r * 0.4, length(d));
    return core * (0.55 + 0.45 * smoothstep(0.0, r * 0.5, -d.y + r * 0.2));
}

// ---- seasonal motes ------------------------------------------------------------------------

vec4 petalLayer(vec2 p, float cell, float size, float t, float wind, float seed) {
    p.y += t * 0.035;
    p.x += t * (0.03 + 0.08 * wind);
    vec2 g = p / cell;
    vec2 id = floor(g);
    vec2 h = hash2(id + seed);
    if (h.x > 0.4) return vec4(0.0);
    vec2 c = vec2(0.5) + vec2(sin(t * 0.7 + h.y * 20.0) * 0.2, sin(t * 0.9 + h.x * 9.0) * 0.06);
    vec2 d = (fract(g) - c) * cell;
    float spin = t * (0.6 + h.y) + h.y * 6.28;
    float flip = cos(t * (1.2 + 0.6 * h.x) + h.y * 12.0);
    vec2 q = mat2(cos(spin), -sin(spin), sin(spin), cos(spin)) * d / size;
    q.y /= max(0.15, abs(flip));
    // Cherry petal: a rounded teardrop with a notch at the outer end.
    float r = length(q * vec2(1.0, 1.35));
    float notch = smoothstep(0.18, 0.05, length(q - vec2(0.62, 0.0)));
    float body = smoothstep(0.62, 0.56, r) * (1.0 - notch);
    vec3 colr = mix(vec3(1.0, 0.93, 0.95), vec3(0.96, 0.66, 0.76), smoothstep(-0.6, 0.6, q.x));
    return vec4(colr * (0.75 + 0.25 * abs(flip)), body);
}

// ---- sky detail ---------------------------------------------------------------------------

float jag(float y, float freq, float seed) {
    float k = floor(y * freq);
    return mix(hash(vec2(k, seed)), hash(vec2(k + 1.0, seed)), fract(y * freq)) - 0.5;
}

float boltLine(vec2 uv, float x, float y0, float y1, float width) {
    if (uv.y < y0 || uv.y > y1) return 0.0;
    float d = abs(uv.x - x) * uAspect;
    float fade = smoothstep(y0, y0 + 0.04, uv.y) * smoothstep(y1, y1 - 0.12, uv.y);
    return (smoothstep(width, width * 0.3, d) + 0.35 * smoothstep(width * 10.0, 0.0, d)) * fade;
}

float bolt(vec2 uv, float seed) {
    float x0 = 0.3 + 0.45 * fract(seed * 13.7);
    float y = 1.0 - uv.y;
    float x = x0 + jag(y, 9.0, seed) * 0.09 + jag(y, 41.0, seed + 3.0) * 0.02 + jag(y, 120.0, seed + 5.0) * 0.005;
    float main = boltLine(vec2(uv.x, y), x, 0.1, 0.88, 2.2 * PX);
    float yb = 0.36 + 0.14 * fract(seed * 7.3);
    float dir = fract(seed * 5.1) > 0.5 ? 1.0 : -1.0;
    float xb = x0 + jag(yb, 9.0, seed) * 0.09 + (y - yb) * 0.5 * dir + jag(y, 33.0, seed + 9.0) * 0.018;
    return main + 0.6 * boltLine(vec2(uv.x, y), xb, yb, yb + 0.28, 1.4 * PX);
}

void main() {
    vec2 uv = vUV;
    float t = uTime;
    float cloud = uWeather.x, rain = uWeather.y, snow = uWeather.z;
    float daylight = uSky.x, season = uSky.y, flash = uSky.z;
    float wind = uWind.x, hail = uWind.z, motesOn = uWind.w;
    float day = smoothstep(-0.15, 0.35, daylight);
    float night = 1.0 - day;
    float gust = uWind.y;
    float slant = 0.08 + 1.05 * gust;
    vec2 p = vec2(uv.x * uAspect, uv.y);

    // Behind the glass: the soft sky. Droplets and the moon are drawn by atmos_final at 1080p.
    vec3 col = scene(uv);
    float wet = rain * (1.0 - snow);
    col *= 1.0 - 0.06 * wet;
    float lum = dot(col, vec3(0.3, 0.55, 0.15));

    // Lightning.
    if (flash > 0.001) col += vec3(0.85, 0.9, 1.0) * bolt(depth(uv, 0.7), uSky.w) * flash * 1.8;

    // Rain at three depths: far fine and dense, near long, soft and bright.
    if (rain > 0.01) {
        float sheet = 1.0;
        if (gust > 0.5) sheet = mix(1.0, 0.45 + 1.1 * noise(vec2(p.x * 2.0 - t * 2.5 * gust, p.y * 1.5)), gust * gust);
        float r = 0.0;
        r += rainLayer(depth(p, 0.5), 0.011, 0.07, 1.9, 0.9 * PX, slant, t, 1.0) * 0.45;
        r += rainLayer(depth(p, 1.0), 0.019, 0.12, 2.6, 1.3 * PX, slant * 1.05, t, 2.0) * 0.7;
        r += rainLayer(depth(p, 1.7), 0.035, 0.22, 3.6, 2.4 * PX, slant * 1.1, t, 3.0) * 0.85;
        vec3 rc = mix(vec3(0.62, 0.66, 0.72), uHighlight, 0.15) * (0.62 + 0.9 * lum + 0.5 * day);
        col += rc * r * rain * sheet * (1.0 + 1.5 * flash);
    }

    // Hail: fast, hard pellets.
    if (hail > 0.01) {
        float hl = hailLayer(depth(p, 0.8), 0.045, 3.6, t, 11.0) * 0.7 + hailLayer(depth(p, 1.5), 0.075, 5.0, t, 12.0);
        col += vec3(0.92, 0.95, 1.0) * hl * hail * 0.9;
    }

    // Snow at three depths with depth of field: near flakes large and soft.
    if (snow > 0.01) {
        float s = 0.0;
        s += snowLayer(depth(p, 0.5), 0.022, 0.05, 0.15, gust, t, 1.0) * 0.5;
        s += snowLayer(depth(p, 1.0), 0.04, 0.08, 0.3, gust, t, 2.0) * 0.75;
        s += snowLayer(depth(p, 1.8), 0.085, 0.12, 0.85, gust, t, 3.0) * 0.65;
        col += vec3(0.96, 0.97, 1.0) * s * snow;
    }

    // Seasonal motes in calm weather: spring petals, summer fireflies or pollen,
    // winter glints. With seasonal off, the year-round default is a few drifting glints.
    float calm = (1.0 - rain) * (1.0 - snow) * (1.0 - hail);
    if (motesOn * calm > 0.01) {
        float spring = smoothstep(0.17, 0.24, season) * smoothstep(0.42, 0.35, season);
        float summer = smoothstep(0.4, 0.46, season) * smoothstep(0.66, 0.6, season);
        if (uMoon.z < 0.5) { spring = 0.0; summer = 0.0; }
        float amount = motesOn * calm;
        if (spring > 0.01) {
            vec4 pf = petalLayer(depth(p, 0.8), 0.12, 0.013, t, gust, 4.0);
            vec4 pn = petalLayer(depth(p, 1.5), 0.22, 0.024, t * 1.1, gust, 6.0);
            col = mix(col, pf.rgb * (0.6 + 0.4 * day), pf.a * spring * amount * 0.8);
            col = mix(col, pn.rgb * (0.65 + 0.4 * day), pn.a * spring * amount);
        }
        if (summer > 0.01) {
            vec2 fq = depth(p, 1.2) * 7.0;
            fq += vec2(sin(t * 0.3), cos(t * 0.23)) * 0.5;
            vec2 fid = floor(fq);
            vec2 fh = hash2(fid + 9.0);
            if (fh.x < 0.18) {
                vec2 fc = 0.5 + 0.3 * vec2(sin(t * 0.7 + fh.y * 30.0), cos(t * 0.5 + fh.x * 20.0));
                float fd = length(fract(fq) - fc);
                float blink = pow(0.5 + 0.5 * sin(t * 1.6 + fh.y * 50.0), 3.0);
                vec3 fly = vec3(1.0, 0.82, 0.38) * (smoothstep(0.05, 0.0, fd) + 0.35 * smoothstep(0.22, 0.0, fd));
                vec3 pollen = vec3(1.0, 0.95, 0.8) * smoothstep(0.03, 0.0, fd) * 0.5;
                col += mix(pollen * day, fly * blink, night) * summer * amount;
            }
        }
        // Autumn and winter both show only rare glints: falling leaves read as clutter on a TV.
        float winter = 1.0 - max(spring, summer);
        if (winter > 0.01) {
            vec2 gq = depth(p, 1.0) * 9.0 + vec2(t * 0.05, -t * 0.03);
            vec2 gid = floor(gq);
            vec2 gh = hash2(gid + 13.0);
            if (gh.x < 0.1) {
                float gd = length(fract(gq) - (0.3 + 0.4 * hash2(gid + 3.0)));
                float sparkle = pow(0.5 + 0.5 * sin(t * 1.2 + gh.y * 40.0), 8.0);
                col += vec3(0.92, 0.96, 1.0) * smoothstep(0.035, 0.0, gd) * sparkle * winter * amount * 0.7;
            }
        }
    }

    // Frost on the glass when it snows: crystalline growth from the edges, frosted and glittering.
    if (snow > 0.05) {
        vec2 e = abs(uv - 0.5) * 2.0;
        float edge = max(e.x * 0.9, e.y);
        float grow = edge > 0.37 ? smoothstep(0.62, 1.0, edge + 0.25 * noise(p * 6.0)) : 0.0;
        if (grow > 0.001) {
        vec2 fw = p * 9.0 + vec2(noise(p * 3.0), noise(p * 3.0 + 7.0)) * 2.2;
        float r1 = 1.0 - abs(noise(fw) * 2.0 - 1.0);
        float r2 = 1.0 - abs(noise(fw * 2.7 + 3.0) * 2.0 - 1.0);
        float c1 = r1 * r1 * r1;
        float c2 = r2 * r2;
        float crystal = smoothstep(0.62, 1.0, c1 * 0.65 + c2 * c2 * 0.45);
        float frost = grow * (0.55 + 0.45 * crystal) * snow;
        col = mix(col, col * 1.08 + vec3(0.2, 0.22, 0.25), frost * 0.75);
        col += vec3(1.0) * step(0.996, hash(floor(p * 420.0))) * frost
             * pow(0.5 + 0.5 * sin(t * 2.0 + hash(floor(p * 420.0)) * 30.0), 6.0);
        }
    }

    FRAGCOLOR = vec4(clamp(col, 0.0, 1.0), 1.0);
}
