#version 300 es
precision highp float;

in vec2 vUv;
out vec4 fragColor;

uniform sampler2D uTexA;
uniform sampler2D uTexB;
uniform float uMix;
uniform float uAlpha;
uniform float uReveal;
uniform vec2  uSize;      // world size of the flat plane
uniform vec3  uPale;
uniform float uAmbient;

float roundedBox(vec2 p, vec2 b, float r) {
    vec2 q = abs(p) - b + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

void main() {
    vec2 uv = vUv;
    // Android bitmaps upload row 0 at the bottom of the texture; flip the sample so the
    // artwork reads upright on a flat, screen-aligned plane.
    vec2 texUv = vec2(uv.x, 1.0 - uv.y);
    vec2 p = (uv - 0.5) * uSize;
    vec2 halfSize = uSize * 0.5 - vec2(0.018);
    float sd = roundedBox(p, halfSize, 0.035);
    float mask = smoothstep(0.006, -0.004, sd);
    // A shaped aperture reveal from the centre out; at full reveal the whole plane is open.
    float r = smoothstep(0.0, 1.0, uReveal);
    float edge = mix(0.0, 0.5, r);
    float reveal = 1.0 - smoothstep(edge, edge + 0.025, abs(uv.x - 0.5));
    float alpha = mask * reveal * uAlpha * (1.0 - 0.25 * uAmbient);

    vec3 a = texture(uTexA, texUv).rgb;
    vec3 b = texture(uTexB, texUv).rgb;
    vec3 col = mix(a, b, uMix);
    // Keep the artwork legible: a slight warm lift and a quiet inner vignette only.
    col *= 1.0 + 0.035 * (1.0 - length(uv - 0.5) * 1.1);
    float innerEdge = smoothstep(0.014, 0.0, abs(sd));
    col += uPale * innerEdge * 0.045 * uAlpha;
    fragColor = vec4(col, alpha);
}
