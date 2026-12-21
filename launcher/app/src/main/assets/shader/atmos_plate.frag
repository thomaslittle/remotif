VIN vec2 vUV;

uniform sampler2D uPlateDay;        // photographic city by day (2112x1188, tools/atmos-plates)
uniform sampler2D uPlateNight;      // and by night
uniform sampler2D uPlateDayMask;    // sky masks: white where open sky shows
uniform sampler2D uPlateNightMask;
uniform float uPlateMix;            // 0 night still .. 1 day still, eased on the CPU
uniform float uAspect;
uniform vec2 uFocus;
uniform vec4 uWeather;              // cloud, rain, snow, fog
uniform vec4 uSky;                  // daylight, season, flash, bolt seed
uniform vec2 uShade;                // legibility shade centre (window fractions, y up), from the design

// Remotif "atmos" city pass: the photographic city graded by the live weather, rendered at the
// window's 1080p size into a cache only when the weather, focus or day/night mix changes. The
// final pass samples the cache once per pixel (refracted through the rain on the glass).

/// The plate is 10 % larger than the window: room for focus parallax and a slow drift.
const float PLATE_INSET = 1.0 / 1.1;

vec2 plateUV(vec2 uv) {
    vec2 q = 0.5 + (uv - 0.5) * PLATE_INSET + uFocus * vec2(0.014, 0.010);
    return vec2(q.x, 1.0 - q.y);
}

vec3 saturate3(vec3 c, float s) {
    return mix(vec3(dot(c, vec3(0.2126, 0.7152, 0.0722))), c, s);
}

// Night still: a touch more depth.
vec3 nightLook(vec2 q) {
    return saturate3(pow(TEX(uPlateNight, q).rgb, vec3(1.08)), 1.05);
}

// Day still: shot under cloud, so lift its contrast and, when it is clear outside, replace its sky
// with the live one (the mask) and let the water mirror it.
vec3 dayLook(vec2 q, vec2 uv, float clear) {
    vec3 d = saturate3(pow(TEX(uPlateDay, q).rgb, vec3(1.12)), 1.18);
    if (clear < 0.01) return d;
    float daySky = TEX(uPlateDayMask, q).r;
    float h = smoothstep(0.42, 1.0, uv.y);
    vec3 blue = mix(vec3(0.62, 0.73, 0.86), vec3(0.17, 0.36, 0.66), h);
    vec2 sunp = (vec2(uv.x * uAspect, uv.y) - vec2(0.22 * uAspect, 0.95)) * vec2(1.0, 1.4);
    blue += vec3(1.0, 0.92, 0.78) * exp(-dot(sunp, sunp) * 2.2) * 0.32;
    d = mix(d, blue, daySky * clear);
    float grey = smoothstep(0.18, 0.05, length(d - vec3(dot(d, vec3(0.333)))));
    float water = (1.0 - daySky) * smoothstep(0.42, 0.2, uv.y) * grey;
    return mix(d, d * mix(vec3(1.0), blue / max(dot(blue, vec3(0.333)), 0.01), 0.55), water * clear);
}

// The city photograph under the live weather, with soft shade where the clock and dock sit. Only
// the still on screen is sampled, except during the four-second day/night crossfade.
vec3 cityPlate(vec2 uv) {
    vec2 q = plateUV(uv);
    float m = uPlateMix;
    float cloud = uWeather.x, rain = uWeather.y, snow = uWeather.z, fog = uWeather.w;
    float storm = clamp(rain * cloud, 0.0, 1.0);
    float clear = (1.0 - cloud) * (1.0 - fog) * (1.0 - rain) * (1.0 - snow * 0.7);
    vec3 col;
    if (m < 0.002) col = nightLook(q);
    else if (m > 0.998) col = dayLook(q, uv, clear);
    else col = mix(nightLook(q), dayLook(q, uv, clear), m);
    float dusk = exp(-uSky.x * uSky.x * 18.0);
    col = mix(col, col * vec3(1.12, 0.9, 0.74), dusk * 0.45);

    // A rainy city night still glows: rain and cloud mute the night still half as much.
    float mute = mix(0.45, 1.0, m);
    col = saturate3(col, 1.0 - clamp((cloud * 0.35 + rain * 0.25) * mute + snow * 0.2, 0.0, 0.7));
    col *= 1.0 - (0.16 * cloud + 0.16 * rain + 0.25 * storm) * mute;
    vec3 fogCol = mix(vec3(0.07, 0.075, 0.085), vec3(0.62, 0.64, 0.68), m);
    col = mix(col, fogCol, fog * (0.4 + 0.35 * smoothstep(0.2, 0.8, uv.y)));
    col = mix(col, col * 0.85 + vec3(0.08), snow * 0.3);
    if (uSky.z > 0.001) {
        float sky = m > 0.5 ? TEX(uPlateDayMask, q).r : TEX(uPlateNightMask, q).r;
        col += vec3(0.75, 0.8, 1.0) * uSky.z * (0.2 + 0.5 * sky);
    }

    // Legibility: under the dock, behind the clock and along the top edge.
    col *= 1.0 - 0.82 * smoothstep(0.27, 0.0, uv.y);
    vec2 c = vec2(uShade.x * uAspect, uShade.y);
    vec2 r = (vec2(uv.x * uAspect, uv.y) - c) * vec2(0.8, 1.25);
    col *= 1.0 - (0.2 + 0.18 * m) * exp(-dot(r, r) * 3.2);
    col *= 1.0 - 0.18 * smoothstep(0.8, 1.0, uv.y);
    return col;
}

void main() {
    FRAGCOLOR = vec4(cityPlate(vUV), 1.0);
}
