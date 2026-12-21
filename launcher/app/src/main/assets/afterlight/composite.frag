#version 300 es
precision highp float;

in vec2 vUv;
out vec4 fragColor;

uniform sampler2D uScene;
uniform sampler2D uBloom;
uniform vec2  uRes;
uniform float uTime;
uniform float uExposure;
uniform float uBloomStrength;
uniform float uBloomOn;
uniform float uSignal;
uniform float uGrain;
uniform float uVignette;
uniform float uAmbient;

float hash21(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

vec3 shoulder(vec3 x) {
    vec3 over = max(x - 0.70, vec3(0.0));
    return min(x, vec3(0.70)) + over / (1.0 + over * 1.55);
}

void main() {
    vec2 uv = vUv;
    // One very short horizontal phase slip, confined to the sculptural seam. Text lives in a
    // native layer above this pass and is never touched.
    float seam = smoothstep(0.060, 0.0, abs(uv.y - 0.565)) * uSignal;
    uv.x += sin(uv.y * 150.0 + uTime * 80.0) * 0.0032 * seam;

    vec3 scene = texture(uScene, uv).rgb;
    vec3 bloom = texture(uBloom, uv).rgb;
    float bloomLuma = max(bloom.r, max(bloom.g, bloom.b));
    float chroma = uSignal * smoothstep(0.03, 0.30, bloomLuma);
    vec2 split = vec2(0.0022 * chroma, 0.0);
    bloom.r = texture(uBloom, uv + split).r;
    bloom.b = texture(uBloom, uv - split).b;

    vec3 col = scene + bloom * uBloomStrength * uBloomOn;
    col *= uExposure;
    col = shoulder(col);
    col = mix(col, smoothstep(0.0, 1.0, col), 0.08);

    // Vignette is a room edge, not a filter; it keeps the upper third quiet.
    float d = length((vUv - 0.5) * vec2(uRes.x / max(1.0, uRes.y), 1.0));
    col *= mix(1.0, 0.76, smoothstep(0.64, 1.12, d) * uVignette);

    // Very fine grain; static under reduced motion.
    float n = hash21(gl_FragCoord.xy + vec2(uTime * 37.0, uTime * 19.0)) - 0.5;
    col += n * uGrain * (1.0 - uAmbient * 0.5);

    fragColor = vec4(clamp(col, 0.0, 1.0), 1.0);
}
