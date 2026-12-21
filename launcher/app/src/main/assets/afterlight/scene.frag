#version 300 es
precision highp float;

in vec2 vUv;
out vec4 fragColor;

uniform sampler2D uCityTex;
uniform sampler2D uDuneTex;
uniform sampler2D uOceanTex;
uniform sampler2D uRainTex;
uniform vec2  uRes;
uniform float uTime;
uniform float uIntro;
uniform float uLine;
uniform float uCity;
uniform float uDune;
uniform float uOcean;
uniform float uPortal;
uniform vec4  uPortalRect;
uniform vec2  uSculpt;
uniform vec3  uAccent;
uniform vec3  uPale;
uniform float uAmbient;
uniform float uReduced;
uniform float uRain;

float hash21(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

float vnoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

void main() {
    vec2 uv = vUv;

    // Rain on the observation glass. The editorial left is kept clear.
    float clear = smoothstep(0.27, 0.52, uv.x);
    float clockClear = 1.0 - 0.60 * smoothstep(0.44, 0.20, uv.x)
            * smoothstep(0.38, 0.55, uv.y) * smoothstep(0.78, 0.62, uv.y);
    clear *= clockClear;
    float rain = uRain * smoothstep(0.10, 0.32, uIntro);
    vec2 offset = vec2(0.0);
    float highlight = 0.0;
    float streak = 0.0;
    if (rain > 0.001) {
        vec4 a = texture(uRainTex, uv * vec2(1.00, 1.28) + vec2(0.03, -uTime * 0.0045));
        vec4 b = texture(uRainTex, uv * vec2(1.90, 2.34) + vec2(0.37, -uTime * 0.0080));
        offset = ((a.rg - 0.5) * 0.016 + (b.rg - 0.5) * 0.006) * clear * rain;
        highlight = (a.b * 0.58 + b.b * 0.18) * clear * rain;
        // One cheap stretched reflection keeps the wet glass from feeling like a static overlay.
        streak = smoothstep(0.016, 0.0, abs(fract(uv.x * 47.0 + 0.2) - 0.5))
                * smoothstep(0.26, 0.0, abs(fract(uv.y * 10.0 - uTime * 0.35) - 0.5))
                * smoothstep(0.34, 0.60, uv.x);
    }

    // The baked mattes are the distant world; the rain distorts their sample, not the room.
    vec2 tuv = vec2(uv.x + offset.x, 1.0 - (uv.y + offset.y));
    vec3 col;
    if (uCity > 0.999) {
        col = texture(uCityTex, tuv).rgb;
    } else if (uDune > 0.999) {
        col = texture(uDuneTex, tuv).rgb;
    } else if (uOcean > 0.999) {
        col = texture(uOceanTex, tuv).rgb;
    } else {
        vec3 city = texture(uCityTex, tuv).rgb;
        vec3 dune = texture(uDuneTex, tuv).rgb;
        vec3 ocean = texture(uOceanTex, tuv).rgb;
        float sum = max(0.0001, uCity + uDune + uOcean);
        col = (city * uCity + dune * uDune + ocean * uOcean) / sum;
    }

    // Slow atmospheric drift; a veil over the matte, never a full-screen fog.
    float drift = vnoise(vec2(uv.x * 2.4 + uTime * 0.002, uv.y * 5.2 + uTime * 0.004));
    col += vec3(0.012, 0.016, 0.020) * drift * (0.25 + 0.75 * uCity) * (1.0 - uAmbient * 0.5);

    // Spaces: the frame is a real window. The bright dune/ocean lives inside it; the room
    // outside stays dark so the editorial column never loses contrast.
    if (uPortal > 0.001) {
        vec2 p = (uv - uPortalRect.xy) / uPortalRect.zw;
        float inside = smoothstep(0.0, 0.035, p.x) * smoothstep(1.0, 0.965, p.x)
                * smoothstep(0.0, 0.035, p.y) * smoothstep(1.0, 0.965, p.y);
        float brightSpace = max(uDune, uOcean);
        float insideBoost = mix(1.28, 1.16, brightSpace);
        // A thin high-contrast reflection line outside the window is still legible at 0.075;
        // bright spaces therefore close the room almost completely outside the aperture.
        float outsideDim = mix(0.46, 0.020, brightSpace);
        col *= mix(1.0, insideBoost, inside * uPortal);
        col *= mix(1.0, outsideDim, (1.0 - inside) * uPortal);
        col += uAccent * inside * uPortal * 0.026;
    }

    // Wet glass highlights.
    col += uPale * streak * 0.050 * rain * (1.0 - uAmbient * 0.6);
    col += mix(uPale, uAccent, 0.20) * highlight * 0.90;

    // One restrained luminous wedge near the sculpture. Dust only exists inside it.
    float shaft = exp(-abs(uv.x - uSculpt.x + (uv.y - uSculpt.y) * 0.55) * 17.0)
            * smoothstep(0.80, 0.16, abs(uv.y - uSculpt.y));
    col += uPale * shaft * 0.012 * (1.0 - uAmbient * 0.45);

    vec2 dustGrid = uv * vec2(uRes.x / max(1.0, uRes.y), 1.0) * 170.0;
    vec2 dustCell = floor(dustGrid);
    vec2 dustF = fract(dustGrid) - 0.5;
    float dustR = hash21(dustCell);
    float dust = smoothstep(0.035, 0.0, length(dustF)) * step(0.9985, dustR);
    dust *= smoothstep(0.18, 0.62, shaft) * 2.4 * (1.0 - uReduced);
    col += mix(uAccent, uPale, 0.65) * dust * (0.16 + 0.12 * sin(uTime * 0.7 + dustR * 30.0));

    // The room's own floor reflection: a soft, pulsing pool under the sculpture.
    float pool = exp(-length((uv - vec2(uSculpt.x, 0.235)) * vec2(1.0, 2.4)) * 4.8);
    col += uAccent * pool * (0.030 + 0.010 * sin(uTime * 0.7)) * (1.0 - uAmbient * 0.6);

    // A far-right observation mullion, barely there.
    float mullion = smoothstep(0.0022, 0.0, abs(uv.x - 0.925))
            * smoothstep(0.06, 0.22, uv.y) * (1.0 - smoothstep(0.86, 0.96, uv.y));
    col = mix(col, vec3(0.002, 0.003, 0.004), mullion * 0.70);
    col += vec3(0.045, 0.055, 0.065) * smoothstep(0.0009, 0.0, abs(uv.x - 0.9228))
            * smoothstep(0.10, 0.26, uv.y) * 0.40;

    // The opening line and its faint floor reflection.
    float lineY = uSculpt.y;
    float halfLen = 0.085 * uLine;
    float line = smoothstep(halfLen, 0.0, abs(uv.x - uSculpt.x))
            * smoothstep(0.0014, 0.0, abs(uv.y - lineY)) * uLine;
    col += mix(uAccent, uPale, 0.55) * line * 2.4 * (1.0 - uIntro * 0.72);
    float refl = smoothstep(halfLen * 0.9, 0.0, abs(uv.x - uSculpt.x))
            * smoothstep(0.055, 0.0, abs(uv.y - (lineY - 0.045))) * 0.14 * uLine;
    col += uAccent * refl * (1.0 - uIntro * 0.5);

    // Resolve through atmosphere, not a flat opacity fade.
    float reveal = smoothstep(0.12, 0.36, uIntro);
    col = mix(vec3(0.0035, 0.0055, 0.0080), col, reveal);
    col += vec3(0.018, 0.022, 0.026) * (1.0 - reveal) * smoothstep(0.15, 0.75, uv.y);

    col = pow(max(col, vec3(0.0)), vec3(0.92));
    col *= 1.0 - uAmbient * 0.24;
    fragColor = vec4(col, 1.0);
}
