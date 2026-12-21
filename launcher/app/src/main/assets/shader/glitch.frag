precision highp float;

VIN vec2 vUV;

uniform sampler2D uScene;

// Burst envelope and per-burst seed come from the CPU scheduler (ShaderRenderer): the component's
// own hash-scheduled bursts are replaced so a TV gets one short, decaying burst every
// `intervalMs` instead of continuous flicker.
uniform float uBurst;          // 0..1 envelope, 0 = undistorted frame
uniform float uSeed;           // new per burst, seeds the slow band hash
uniform float uIntensity;      // 0..1, burst strength
uniform float uTime;           // scene clock in seconds
uniform float uRgbShift;       // 0..20, channel split
uniform float uBlockDensity;   // 2..50, horizontal bands
uniform float uMirror;         // 0..1, mirrored block chance
uniform float uColorBars;      // 0..1, neon bar fill
uniform float uScanlines;      // 0..1, CRT lines inside distorted bands
uniform float uRows;           // scene buffer height in pixels

// Ported from the shaders.com "Glitch" component (packages/core/src/shaders/Glitch and the
// shared geometry in packages/core/src/gpu/kit/motionBlur.ts). Kept verbatim: the multi-scale
// band jitter, the 4-column block shift, the mirror flips, the burst-gated RGB split offset,
// the neon/SMPTE block fills and the distortion-gated scanlines. Adapted: `burstPulse`'s
// hash-driven schedule is replaced by the launcher's burst envelope (`uBurst`/`uSeed`), the
// child-texture gather becomes three taps into the offscreen scene, and a band exposure step
// plus a small burst lift keep the tear readable over a soft aurora.
float hash11(float p) {
#ifdef GLES3
    uint u = floatBitsToUint(p * 3141592653.0);
    return float(u * u * 3141592653u) / 4294967295.0;
#else
    return fract(sin(p * 127.1) * 43758.5453);
#endif
}

// vec3(displacement, gate, seed) for one band scale.
vec3 bandJitter(float bandY, float frame, float seedScale, float frameScale,
                float gateFactor, float hashOffset, float amplitude, float strength) {
    float seed = bandY * seedScale + frame * frameScale;
    float bandHash = hash11(seed);
    float bandOn = step(1.0 - strength * gateFactor, bandHash);
    float displace = (hash11(seed + hashOffset) - 0.5) * amplitude * bandOn;
    return vec3(displace, bandOn, seed);
}

// vec2(displacement, active) for one 4-column block.
vec2 blockShift(float colX, float bandY1, float slowFrame, float strength) {
    float blockSeed = colX * 0.41 + bandY1 * 0.67 + slowFrame * 2.31;
    float blockHash = hash11(blockSeed);
    float blockOn = step(1.0 - strength * 0.35, blockHash);
    float displace = (hash11(blockSeed + 77.0) - 0.5) * 0.18 * blockOn;
    return vec2(displace, blockOn);
}

vec2 mirrorFlips(vec2 displacedUV, float colX, float bandY1, float slowFrame,
                 float bandActive1, float chance, float strength) {
    float mirrorSeed = colX * 0.83 + bandY1 * 1.17 + slowFrame * 4.57;
    float hHash = hash11(mirrorSeed);
    float vHash = hash11(mirrorSeed + 500.0);
    float hActive = step(1.0 - chance * strength, hHash) * bandActive1;
    float vActive = step(1.0 - chance * strength * 0.4, vHash) * bandActive1;
    return vec2(mix(displacedUV.x, 1.0 - displacedUV.x, hActive),
                mix(displacedUV.y, 1.0 - displacedUV.y, vActive));
}

vec3 scene(vec2 uv) {
    return TEX(uScene, clamp(uv, vec2(0.0), vec2(1.0))).rgb;
}

void main() {
    vec2 uv = vUV;
    vec3 clean = scene(uv);
    float strength = clamp(uBurst, 0.0, 1.0) * uIntensity;
    if (strength <= 0.002) {
        FRAGCOLOR = vec4(clean, 1.0);
        return;
    }

    float slowFrame = uSeed;
    float fastFrame = floor(uTime * 10.0);

    float bandY1 = floor(uv.y * uBlockDensity);
    vec3 band1 = bandJitter(bandY1, slowFrame, 0.37, 7.13, 0.5, 42.0, 0.25, strength);
    float bandY2 = floor(uv.y * (uBlockDensity * 2.0));
    vec3 band2 = bandJitter(bandY2, fastFrame, 0.53, 3.37, 0.7, 99.0, 0.12, strength);
    float bandY3 = floor(uv.y * (uBlockDensity * 4.0));
    vec3 band3 = bandJitter(bandY3, fastFrame, 0.71, 11.71, 0.9, 173.0, 0.05, strength);

    float colX = floor(uv.x * 4.0);
    vec2 block = blockShift(colX, bandY1, slowFrame, strength);

    float totalDisplaceX = band1.x + band2.x + band3.x + block.x;
    float vertJitter = band1.y * (hash11(band1.z + 200.0) - 0.5) * 0.012;

    vec2 displaced = clamp(uv + vec2(totalDisplaceX, vertJitter) * strength,
                           vec2(0.0), vec2(1.0));
    vec2 mirrored = mirrorFlips(displaced, colX, bandY1, slowFrame, band1.y, uMirror, strength);

    // RGB split: the two outer channel taps around the mirrored coordinate.
    float spread = strength + abs(totalDisplaceX) * 2.0;
    float rgbOffset = uRgbShift * 0.003 * spread;
    vec3 col = vec3(scene(vec2(mirrored.x + rgbOffset, mirrored.y)).r,
                    scene(mirrored).g,
                    scene(vec2(mirrored.x - rgbOffset, mirrored.y)).b);

    // Neon bars / SMPTE fill in active bands and blocks.
    float blockSeed = colX * 0.41 + bandY1 * 0.67 + slowFrame * 2.31;
    float fillStyleHash = hash11(blockSeed + 555.0);
    float barOffset = hash11(bandY1 + slowFrame * 3.33 + 333.0);
    float barX = fract(uv.x * 3.0 + barOffset * 7.0);
    float barIndex = floor(barX * 7.0);
    float barR = (1.0 - step(2.0, barIndex)) + step(4.0, barIndex) * (1.0 - step(6.0, barIndex));
    float barG = 1.0 - step(4.0, barIndex);
    float barB = 1.0 - step(0.5, fract(barIndex * 0.5));
    vec3 smpte = vec3(barR, barG, barB);
    float solidHue = fract(hash11(bandY1 + 13.0) * 0.8 + slowFrame * 0.07);
    float sh6 = solidHue * 6.0;
    vec3 solid = clamp(vec3(abs(sh6 - 3.0) - 1.0, 2.0 - abs(sh6 - 2.0),
                            2.0 - abs(sh6 - 4.0)), 0.0, 1.0) * 1.3;
    vec3 fillColor = mix(solid, smpte, step(0.5, fillStyleHash));
    float barStrength = band1.y * block.y * uColorBars * strength;
    col = mix(col, fillColor, clamp(barStrength, 0.0, 1.0));

    // An exposure shift on the torn bands. The source component relies on detailed child
    // content to make a tear readable; over a soft aurora a displaced gradient is nearly
    // invisible, so active bands also step a few percent brighter or darker.
    float bandTint = (hash11(bandY1 * 1.31 + uSeed * 3.7 + 11.0) - 0.5) * 0.5;
    col *= max(0.0, 1.0 + bandTint * band1.y * strength);

    // CRT scanlines, confined to distorted bands.
    float distortion = clamp(band1.y + band2.y + band3.y, 0.0, 1.0);
    float pixelY = uv.y * uRows;
    float wave = sin(pixelY * 3.14159265) * 0.5 + 0.5;
    col *= 1.0 - uScanlines * wave * 0.3 * distortion;

    // A single, small luminance lift across the burst: on a soft gradient the tears alone read
    // as a seam, and this makes the burst legible from across a room without flashing.
    col *= 1.0 + 0.055 * clamp(uBurst, 0.0, 1.0);

    // Soft onset: the decay envelope also fades the distortion out, never cutting hard.
    col = mix(clean, col, clamp(uBurst * 1.5, 0.0, 1.0));
    FRAGCOLOR = vec4(max(col, vec3(0.0)), 1.0);
}
