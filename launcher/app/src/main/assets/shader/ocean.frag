// Remotif "ocean": a live open-ocean sunset for the native Home shader slot. This is a reduced
// TV profile inspired by Humpalumps/Ultra-Water (MIT, see launcher/UPSTREAM-LICENSE): analytic
// multi-band swell instead of four FFT cascades, one 640x360 pass instead of a half-float
// multi-pass HDR chain. It keeps the parts that carry the look at ten feet: a layered dusk sky
// with lit cloud bands, a low warm sun with a broad glitter path, crest light and foam, and
// aerial haze that welds sea to sky at the waterline.
//
// Environment parameters (shader.params, all optional; 0 keeps the default):
//   uP0 wind speed m/s (default 9, clamp 2..18)
//   uP1 chop 0..1 (default 0.55)
//   uP2 sun azimuth radians (default -0.36; negative is left of centre)
//   uP3 sun elevation degrees (default 4.3)
//   uP4 foam 0..1 (default 0.5)
//   uP5 haze 0..1 (default 0.55)
//   uP6 exposure (default 1.0)
//   uP7 glitter 0..1 (default 0.6)
// colors: A1 deep water, A2 sunset horizon, B1 shallow/scatter, B2 upper sky, highlight sun.
// The declared design background remains the required fallback when GL is unavailable.
//
// Cost: one pass, one noise family (value noise, 3-octave fbm), 4 constant-trip swell bands plus
// one gradient-noise chop, constant loop bounds, no textures, no derivatives. Every function is
// finite at the waterline and at the frame edges.

VIN vec2 vUV;

uniform float uTime;
uniform float uIntro;
uniform float uAspect;
uniform float uIntensity;
uniform vec2 uFocus;

uniform vec3 uColA1;
uniform vec3 uColA2;
uniform vec3 uColB1;
uniform vec3 uColB2;
uniform vec3 uHighlight;
uniform vec3 uBgTop;
uniform vec3 uBgBottom;

uniform float uP0;
uniform float uP1;
uniform float uP2;
uniform float uP3;
uniform float uP4;
uniform float uP5;
uniform float uP6;
uniform float uP7;

#define PI 3.14159265359
// Waterline as a fraction of frame height. The upper 42.5% is sky, which also keeps widget
// text off the brightest part of the scene.
#define HORIZON 0.575

float hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float noise2(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash21(i), b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0)), d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

float fbm2(vec2 p) {
    float s = 0.0, a = 0.55;
    for (int i = 0; i < 3; i++) {
        s += a * noise2(p);
        p = p * 2.07 + vec2(7.3, 11.1);
        a *= 0.5;
    }
    return s;
}

// fbm2 sits in a narrow band around 0.48; spread it to a usable 0..1 coverage mask.
float fbm01(vec2 p) {
    return clamp((fbm2(p) - 0.28) * 2.38, 0.0, 1.0);
}

vec3 sunDir(float az, float el) {
    return normalize(vec3(sin(az) * cos(el), sin(el), -cos(az) * cos(el)));
}

// Warm afterglow profile with height: strong at the waterline, gone by the top of the frame.
// Shared with the sea haze so the far water meets the sky exactly at the waterline.
float afterglow(float t, float haze) {
    return (0.55 * pow(1.0 - t, 5.0) + 0.05 * (1.0 - t)) * (0.40 + haze);
}

vec3 sky(vec3 d, vec3 sun, float haze) {
    float h = clamp(d.y, 0.0, 1.0);
    // This camera sees only ~25 degrees above the waterline, so map the visible band onto the
    // whole dusk gradient instead of using a zenith model: gold at the waterline, a rose
    // shoulder, then indigo at the top of the frame.
    float t = clamp(h * 2.45, 0.0, 1.0);

    vec3 horizon = mix(uColA2, uHighlight, 0.18 + 0.20 * haze);
    vec3 zenith = mix(uBgTop, uColB2, 0.55);
    vec3 rose = mix(uColA2, uColB2, 0.42);
    vec3 col = mix(zenith, horizon, pow(1.0 - t, 2.2));

    vec2 dxz = d.xz / max(length(d.xz), 1e-4);
    vec2 sxz = sun.xz / max(length(sun.xz), 1e-4);
    float toward = max(dot(dxz, sxz), 0.0);
    float sunward = pow(toward, 3.0);

    // A soft rose shelf between the gold waterline and the indigo overhead.
    float g = (t - 0.34) / 0.28;
    col = mix(col, rose, 0.34 * exp(-g * g));

    // Afterglow: a warm halo hugging the horizon, widening toward the sun. It uses the sunset
    // colour rather than the highlight so the band keeps its chroma instead of going cream.
    col += uColA2 * sunward * afterglow(t, haze);

    // Wind-stretched high cloud. It is thin in the upper sky and thickens toward the horizon,
    // which is where it catches the light. Dark undersides, warm rims near the sun.
    float cs = smoothstep(0.012, 0.06, d.y) * (1.0 - smoothstep(0.13, 0.27, d.y));
    if (cs > 0.002) {
        float inv = 1.0 / max(d.y, 0.045);
        vec2 cp = d.xz * inv * vec2(0.78, 0.34) + vec2(uTime * 0.006, uTime * 0.0016);
        float n = fbm01(cp * vec2(1.0, 3.0));
        float cloud = smoothstep(0.50, 0.92, n) * cs;
        cloud *= cloud;
        vec3 shade = mix(zenith, rose, 0.60);
        vec3 lit = mix(uColA2, uHighlight, 0.70);
        vec3 cloudCol = mix(shade, lit, clamp(sunward * 0.90 + 0.14, 0.0, 1.0));
        col = mix(col, cloudCol, cloud * (0.42 + 0.16 * haze));
    }

    // Sun: a small warm disc, a tight bloom and a wide forward glow. Kept below 1 after tone
    // mapping so the sky never clips to flat white.
    float sd = max(dot(d, sun), 0.0);
    col += uHighlight * (pow(sd, 16000.0) * 3.20
                       + pow(sd, 1200.0) * 0.45
                       + pow(sd, 300.0) * 0.35
                       + pow(sd, 14.0) * 0.12);
    return col;
}

// Luminance-preserving Reinhard: the hottest channel sets the shared curve, so a saturated
// orange stays orange instead of turning the grey-brown a per-channel curve produces.
vec3 tone(vec3 c) {
    c = max(c, 0.0);
    float l = max(max(c.r, c.g), c.b);
    // Identity below the knee, so water keeps its darkness; a shoulder above it, so the sun
    // and the horizon can be bright without a flat white clip.
    float t = l < 0.62 ? l : 0.62 + (l - 0.62) / (1.0 + (l - 0.62) * 2.6);
    return c * (t / max(l, 1e-4));
}

void main() {
    float wind = uP0 > 0.0 ? clamp(uP0, 2.0, 18.0) : 9.0;
    float chop = uP1 > 0.0 ? clamp(uP1, 0.0, 1.0) : 0.55;
    float az = uP2 != 0.0 ? uP2 : -0.36;
    float el = uP3 > 0.0 ? radians(clamp(uP3, 0.5, 25.0)) : radians(4.3);
    float foam = uP4 > 0.0 ? clamp(uP4, 0.0, 1.0) : 0.5;
    float haze = uP5 > 0.0 ? clamp(uP5, 0.0, 1.0) : 0.55;
    float exposure = uP6 > 0.0 ? clamp(uP6, 0.4, 2.0) : 1.0;
    float glitter = uP7 > 0.0 ? clamp(uP7, 0.0, 1.0) : 0.6;

    vec3 sun = sunDir(az, el);
    vec2 p = vec2((vUV.x - 0.5) * uAspect, vUV.y - HORIZON);
    vec3 rd = normalize(vec3(p.x * 0.95, p.y * 1.08, -1.0));

    vec3 col;
    if (vUV.y >= HORIZON) {
        col = sky(normalize(vec3(rd.x, max(rd.y, 0.002), rd.z)), sun, haze);
    } else {
        // Eye height above the water: 3.4 m puts two or three swell crests between the camera
        // and the horizon instead of one dome filling the lower frame. The clamp keeps the
        // waterline row finite.
        float dist = min(3.4 / max(-rd.y, 0.0018), 2400.0);
        vec2 wp = rd.xz * (dist / max(-rd.z, 0.05));

        // Long swell is four analytic bands, 10 m down to 1.8 m, each faded out before its
        // wavelength drops under a couple of pixels. Everything finer than that comes from
        // stretched gradient noise: pure sines interference reads as corrugated metal, and a
        // noise slope has no preferred wavelength to alias against.
        float height = 0.0, maxHeight = 0.0;
        vec2 grad = vec2(0.0);
        float windScale = wind / 9.0;
        float chopScale = 0.45 + 0.55 * chop;
        // Deep-water dispersion: short bands travel slower than long ones, so the swell never
        // moves as one rigid sheet.
        float speed = sqrt(wind) * 0.55;
        float warp = fbm01(wp * 0.05 - vec2(uTime * 0.004, uTime * 0.006)) - 0.5;
        for (int i = 0; i < 4; i++) {
            float fi = float(i);
            float wl = 10.0 * pow(0.56, fi);
            float k = 2.0 * PI / wl;
            float amp = ((0.018 + 0.008 * fi) / k) * windScale * chopScale
                      * (0.90 + 0.25 * sin(fi * 2.3 + 1.1));
            // Two crossing groups: a long swell running up-left, a shorter one across it.
            float ang = (i < 2 ? -0.62 + fi * 0.14 : 0.52 + (fi - 2.0) * 0.26)
                      + sin(fi * 2.7 + 0.6) * 0.28;
            vec2 dir = vec2(cos(ang), sin(ang));
            float fade = clamp(wl * 70.0 / max(dist, 1.0), 0.0, 1.0);
            fade *= fade;
            float ph = k * dot(dir, wp) - sqrt(9.81 * k) * uTime * speed
                     + fi * 1.7 + warp * (2.0 + fi * 0.5);
            height += amp * sin(ph) * fade;
            grad += amp * k * dir * cos(ph) * fade;
            maxHeight += amp;
        }

        // Capillary break-up: wind-stretched gradient noise, not a second wave train. It carries
        // the sparkle and the chop that the four bands cannot, and fades before it aliases.
        float detail = 1.0 / (1.0 + dist * 0.03);
        vec2 rp = wp * vec2(1.05, 2.35) + vec2(uTime * 0.30, -uTime * 0.20);
        float e = 0.05;
        float n0 = fbm2(rp);
        vec2 ripple = vec2(fbm2(rp + vec2(e, 0.0)) - n0, fbm2(rp + vec2(0.0, e)) - n0) / e;
        grad += ripple * 0.090 * detail * (0.55 + chop);

        // Keep slopes in a sane range so a shrug of the noise cannot flip the reflection.
        float gslope = length(grad);
        grad *= gslope > 0.55 ? 0.55 / gslope : 1.0;

        vec3 n = normalize(vec3(-grad.x, 1.0, -grad.y));
        float ndv = max(dot(-rd, n), 0.0);
        float fres = 0.02 + 0.98 * pow(1.0 - ndv, 5.0);

        vec3 refl = reflect(rd, n);
        refl.y = abs(refl.y) + 0.002;
        vec3 reflected = sky(normalize(refl), sun, haze);

        // Crest ratio normalised by RMS rather than the theoretical sum, so crests actually
        // reach the top of the range.
        float crest = clamp(height / max(maxHeight * 0.45, 1e-4) * 0.5 + 0.5, 0.0, 1.0);
        vec3 deep = mix(uColA1, uColB1, 0.10 + 0.30 * crest);
        // Faces tilted toward the sun pick up its light, faces tilted away fall into shadow. This
        // is what gives the near swell form even where the Fresnel reflection is weak.
        float faceSun = clamp(-dot(grad, normalize(sun.xz)), -1.0, 1.0);
        float backlit = pow(max(dot(rd, sun), 0.0), 4.0);
        vec3 body = deep * (0.82 + 0.30 * crest + 0.40 * faceSun)
                  + uColB1 * backlit * 0.30
                  + uColA2 * backlit * 0.14 * crest
                  + uColA2 * max(faceSun, 0.0) * max(faceSun, 0.0) * 0.09;
        // A little roughness lifts the Fresnel floor: real water always returns some sky, and
        // without it the near swell reads as a flat matte slab.
        col = mix(body, reflected, fres + 0.13);

        // Sun path: a broad warm sheen plus a tighter hot core, both broken up by the swell.
        float sunSpec = max(dot(normalize(refl), sun), 0.0);
        float facet = smoothstep(0.62, 0.92, noise2(wp * 3.1 + uTime * 0.33));
        col += reflected * facet * 0.07;
        col += uHighlight * (pow(sunSpec, 260.0) * 0.90 + pow(sunSpec, 14.0) * 0.45) * glitter;
        col += uHighlight * pow(sunSpec, 90.0) * facet * 0.55 * glitter;

        // A touch of warm rim light on the crests keeps the near water from reading as a slab.
        col += mix(uColA2, uHighlight, 0.35) * pow(crest, 3.0) * 0.05;

        // Whitecaps: only the tallest crests, broken by noise, gone by the haze limit.
        float fn = noise2(wp * 0.55 + vec2(uTime * 0.02, -uTime * 0.012));
        float fn2 = noise2(wp * 1.70 - vec2(uTime * 0.03, uTime * 0.02));
        float foamMask = smoothstep(0.66, 0.90, crest)
                       * smoothstep(0.52, 0.80, fn * 0.62 + fn2 * 0.38);
        foamMask *= 1.0 - smoothstep(420.0, 1200.0, dist);
        vec3 foamCol = mix(vec3(0.70, 0.76, 0.78), mix(uColA2, uHighlight, 0.62), 0.55);
        col = mix(col, foamCol, foamMask * foam * 0.50);

        // Aerial haze welds sea to sky: the far water takes the horizon glow, which is what
        // makes a sunset ocean read as receding instead of as a wall.
        float fog = 1.0 - exp(-dist * (0.0035 + haze * 0.008));
        vec2 dxz = rd.xz / max(length(rd.xz), 1e-4);
        float toward = max(dot(dxz, sun.xz / max(length(sun.xz), 1e-4)), 0.0);
        vec3 horizonCol = mix(uColA2, uHighlight, 0.18 + 0.20 * haze)
                        + uColA2 * pow(toward, 3.0) * afterglow(0.0, haze);
        col = mix(col, horizonCol, clamp(fog, 0.0, 0.90));
    }

    col *= exposure;
    col = tone(col);
    col *= smoothstep(0.0, 0.72, uIntro);
    col += (hash21(gl_FragCoord.xy + fract(uTime) * 37.0) - 0.5) / 255.0;
    FRAGCOLOR = vec4(col, 1.0);
}
