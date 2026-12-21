// Aurora veil: layered curtains of light over a star field with a soft horizon glow.
// Worked example of the custom-shader contract: every cycle is periodic in uLoop (so it loops
// seamlessly live and baked), depth comes from three parallax layers, colour from the design's
// palette, and the final colour is tone-mapped and dithered.
//   colors: A1 curtain base, A2 curtain tip, B1 horizon glow, B2 sky, highlight stars and sparks
//   params: uP0 curtain height 0..1, uP1 drift amount 0..1
float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }

float noise(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x), f.y);
}

// A curtain: a ribbon whose centre line sways periodically and whose brightness streaks vertically.
vec3 curtain(vec2 p, float seed, float phase, float depth) {
    float a = phase * 6.2831853;
    float sway = sin(p.x * 1.7 + a + seed) * 0.12 + sin(p.x * 3.1 - a * 2.0 + seed * 2.0) * 0.05;
    float y = p.y - (0.18 + 0.1 * depth) - sway - uP1 * 0.05 * sin(a + seed);
    float body = exp(-pow(max(y, 0.0) * (2.0 - uP0 * 1.2), 1.6) * 4.0) * smoothstep(-0.02, 0.04, y);
    float streak = 0.55 + 0.45 * noise(vec2(p.x * 14.0 + seed * 9.0, sin(a) * 0.4 + depth * 3.0));
    return mix(uColA1, uColA2, clamp(y * 3.0, 0.0, 1.0)) * body * streak;
}

void main() {
    vec2 p = vec2((vUV.x - 0.5) * uAspect, vUV.y) + vec2(uFocus.x * 0.04, uFocus.y * 0.02);
    float phase = uTime / uLoop;

    vec3 col = mix(uBgBottom, uBgTop, smoothstep(0.0, 1.0, vUV.y));
    col = mix(col, uColB2, 0.55 * smoothstep(0.3, 1.0, vUV.y));

    // Stars: static cells that twinkle with a period of uLoop / 3, never faster than a breath.
    vec2 g = p * 70.0;
    float h = hash(floor(g));
    float star = step(0.985, h) * smoothstep(0.32, 0.0, length(fract(g) - 0.5));
    col += uHighlight * star * (0.5 + 0.5 * sin(phase * 6.2831853 * 3.0 + h * 40.0)) * smoothstep(0.25, 0.8, vUV.y);

    // Three curtains at different depths and sway phases; nearer ones are brighter and drift further.
    col += curtain(p * 1.0, 0.0, phase, 0.0) * 0.55 * uIntensity;
    col += curtain(p * 0.8 + vec2(0.2, 0.0), 2.3, phase + 0.33, 0.6) * 0.8 * uIntensity;
    col += curtain(p * 0.6 + vec2(-0.3, 0.0), 5.1, phase + 0.66, 1.2) * uIntensity;

    // Horizon glow and a faint reflection below it.
    col += uColB1 * exp(-abs(vUV.y - 0.16) * 9.0) * 0.4;
    col += uColA1 * exp(-pow(max(0.16 - vUV.y, 0.0) * 4.0, 1.3) * 3.0) * 0.12 * smoothstep(0.0, 0.16, vUV.y);

    col *= smoothstep(1.7, 0.4, length((vUV - 0.5) * vec2(uAspect, 1.1)));
    col = 1.0 - exp(-col * 1.3);
    col += (hash(vUV * 1920.0 + uTime) - 0.5) / 255.0;
    col *= smoothstep(0.0, 0.7, uIntro);
    FRAGCOLOR = vec4(col, 1.0);
}
