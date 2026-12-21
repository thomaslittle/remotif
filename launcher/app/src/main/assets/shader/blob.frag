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

// Ported from the shaders.com "Blob" component (packages/core/src/shaders/Blob):
// a disc whose radius is deformed by four traveling-wave schedules, thresholded with a soft
// disc, lit as a puffy dome with one specular lobe, and filled by two drifting wave layers.
// The schedules and the 0.2/0.1 dome constants below are the look from the component.
vec4 blob(vec2 uv, vec2 center, float size, float seed, float softness,
          float deformation, vec3 colorA, vec3 colorB, float highlightGain) {
    vec2 d = vec2((uv.x - center.x) * uAspect, uv.y - center.y);
    float dist = length(d);
    float t = uTime + seed * 17.0;
    float phase = seed * 6.2831853;

    // WOBBLE: four layers, each a product of traveling sines; the sum is the radius offset.
    float wobble = 0.0;
    wobble += 0.15 * (sin(d.x * 3.2 + t * 0.8 + phase)
                    * sin(d.y * 2.8 + t * 0.6 + phase * 1.3)
                    + sin(d.x * 4.8 - d.y * 3.6 - t * 0.4 + phase * 2.1));
    wobble += 0.12 * sin(d.x * 5.6 - t * 0.5 + phase * 3.2)
                    * sin(d.y * 4.4 + t * 0.7 + phase * 0.7);
    wobble += 0.10 * (sin(d.x * 7.2 + d.y * 6.4 + t * 0.3 + phase * 1.9)
                    + sin(d.x * 2.4 - t * 0.9 + phase * 4.1));
    wobble += 0.04 * sin(d.x * 8.8 + t * 0.2 + phase * 2.7)
                    * sin(d.y * 7.6 - t * 0.8 + phase * 5.3);
    float radius = max(size * 0.72, size + deformation * wobble);

    // softDisc: a smoothstep band of half-width softness*0.3, raised through softness*2+0.5.
    float width = softness * 0.3;
    float curve = softness * 2.0 + 0.5;
    float mask = pow(1.0 - smoothstep(radius - width, radius + width, dist), curve);

    // domeNormal + shine: the disc is a puffy dome lit from the upper left.
    float slope = smoothstep(0.0, radius, dist);
    vec3 normal = normalize(vec3(d.x * (slope + 0.2), d.y * (slope + 0.2),
                                 1.0 - slope * 0.1));
    vec3 light = normalize(vec3(0.3, -0.3, 0.4));
    float spec = pow(max(0.0, reflect(-light, normal).z), 32.0);
    float curvature = smoothstep(0.0, radius, dist) * 0.5 + 0.5;
    float highlight = spec * curvature * highlightGain * mask;

    // Two drift layers over a 3x finer domain pick the gradient position.
    vec2 f = d * 3.0;
    float da = sin(f.x * 1.0 + t * 0.4 + phase)
             * sin(f.y * 1.0 + t * 0.3 + phase * 1.1)
             + sin(f.x * 0.7 + f.y * 0.8 + t * 0.2 + phase * 2.2);
    float db = sin(f.x * 1.3 - t * 0.5 + phase * 3.1)
             * sin(f.y * 1.1 + t * 0.6 + phase * 0.5)
             + sin(f.x * 0.5 - f.y * 0.6 + t * 0.3 + phase * 4.3);
    da = da * 0.5 + 0.5;
    db = db * 0.5 + 0.5;
    float ft = smoothstep(0.1, 0.9, da * 0.6 + db * 0.4);

    vec3 fill = mix(colorA, colorB, ft);
    return vec4(fill + uHighlight * highlight, mask * 0.92);
}

void main() {
    vec2 uv = vUV;
    vec3 col = mix(uBgTop, uBgBottom, smoothstep(0.0, 1.0, uv.y));

    float vig = smoothstep(1.25, 0.24, length((uv - 0.5) * vec2(1.0, 0.82)));
    col *= mix(0.62, 1.0, vig);

    // A focus change nudges the two blobs in opposite directions: a small, damped parallax.
    vec2 parallax = uFocus * 0.028;
    vec4 a = blob(uv, vec2(0.72, 0.40) + parallax, 0.46, 1.0,
                  uSoftness, uDeformation, uColA1, uColA2, uIntensity);
    vec4 b = blob(uv, vec2(0.20, 0.74) - parallax * 1.6, 0.34, 2.7,
                  min(1.0, uSoftness + 0.07), uDeformation * 0.88, uColB1, uColB2,
                  uIntensity * 0.62);

    col = mix(col, a.rgb, a.a * 0.94);
    col = mix(col, b.rgb, b.a * 0.78);

    // Gentle shoulder and a fixed 8-bit dither so the large soft ramps do not band.
    col = max(col, 0.0);
    col = 1.0 - exp(-col * 1.38);
    col = pow(col, vec3(0.95));
    float dither = fract(sin(dot(uv * vec2(1920.0, 1080.0), vec2(12.9898, 78.233)))
                         * 43758.5453);
    col += (dither - 0.5) * (1.0 / 255.0);
    col *= smoothstep(0.0, 1.0, uIntro);
    FRAGCOLOR = vec4(col, 1.0);
}
