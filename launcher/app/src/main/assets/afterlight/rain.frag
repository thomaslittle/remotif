#version 300 es
precision highp float;

in vec2 vUv;
out vec4 fragColor;

uniform sampler2D uScene;
uniform vec2  uRes;
uniform float uTime;
uniform float uRain;
uniform float uAmbient;
uniform float uReduced;
uniform vec3  uAccent;
uniform vec3  uPale;

float hash21(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

// One droplet per cell, with a soft gravitational trail. Returns xy offset + highlight.
vec3 dropletLayer(vec2 uv, float scale, float seed, float density, float strength) {
    vec2 g = uv * scale;
    vec2 cell = floor(g);
    vec2 f = fract(g) - 0.5;
    float h1 = hash21(cell + seed);
    if (h1 > density) return vec3(0.0);
    float h2 = hash21(cell + seed + 19.7);
    float h3 = hash21(cell + seed + 37.1);
    float h4 = hash21(cell + seed + 51.3);
    vec2 centre = vec2((h2 - 0.5) * 0.46, (h3 - 0.5) * 0.34);
    centre.y -= 0.10 * fract(h4 + uTime * 0.004);
    float radius = mix(0.06, 0.16, h4);
    vec2 p = f - centre;
    float d = length(p * vec2(1.0, 0.92));
    float drop = smoothstep(radius, radius * 0.55, d);
    float trailX = abs(p.x + 0.012 * sin(p.y * 34.0 + h1 * 18.0));
    float trail = smoothstep(radius * 0.5, 0.0, trailX)
            * smoothstep(0.0, 0.02, p.y - radius * 0.4)
            * smoothstep(radius * 3.0, radius * 0.4, p.y);
    float norm = drop + trail * 0.28;
    vec2 dir = p / max(0.0001, d);
    vec2 offset = dir * norm * 0.0095 * strength;
    float spec = smoothstep(radius * 0.7, 0.0,
            length(p - vec2(-radius * 0.25, radius * 0.28))) * drop * 0.30;
    return vec3(offset, spec);
}

float streak(vec2 uv, float scaleX, float scaleY, float speed, float seed, float cut) {
    vec2 g = vec2(uv.x * scaleX + seed, uv.y * scaleY - uTime * speed + seed * 3.0);
    vec2 cell = floor(g);
    vec2 f = fract(g) - 0.5;
    float h = hash21(cell + seed);
    float on = step(cut, h);
    return on * smoothstep(0.020, 0.0, abs(f.x)) * smoothstep(0.40, 0.0, abs(f.y));
}

void main() {
    vec2 uv = vUv;
    // Keep the editorial reading area substantially clear; rain increases toward the room.
    float clear = mix(0.03, 1.0, smoothstep(0.30, 0.55, uv.x));
    float clockClear = 1.0 - 0.60 * smoothstep(0.44, 0.20, uv.x)
            * smoothstep(0.38, 0.55, uv.y) * smoothstep(0.78, 0.62, uv.y);
    clear *= clockClear;

    vec3 a = dropletLayer(uv, 9.0, 3.1, 0.18 * uRain, 0.72);
    vec3 b = dropletLayer(uv, 18.0, 17.9, 0.24 * uRain, 0.50);
    vec2 offset = (a.xy + b.xy * 0.72) * clear * 0.72;
    float highlight = (a.z + b.z * 0.65) * clear;

    vec3 scene = texture(uScene, clamp(uv + offset, vec2(0.001), vec2(0.999))).rgb;

    // Sparse bright room lights stretch through the wet glass.
    float s1 = streak(uv, 36.0, 15.0, 0.50, 2.0, 0.958);
    float s2 = streak(uv, 61.0, 25.0, 0.82, 8.4, 0.978);
    float streakMask = smoothstep(0.34, 0.60, uv.x) * smoothstep(0.08, 0.30, uv.y);
    vec3 wet = (uPale * s1 * 0.055 + uAccent * s2 * 0.030) * streakMask;
    wet *= (1.0 - uAmbient * 0.6) * uRain;

    vec3 highlightCol = mix(uPale, uAccent, 0.20) * highlight * 1.15;
    vec3 col = scene + wet + highlightCol;
    col *= 1.0 - 0.045 * uRain * (1.0 - clear);
    fragColor = vec4(col, 1.0);
}
