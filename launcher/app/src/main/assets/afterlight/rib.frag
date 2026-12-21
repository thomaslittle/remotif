#version 300 es
precision highp float;

in vec3 vWorld;
in vec3 vNormal;
in vec3 vLocal;

uniform vec3  uCam;
uniform vec3  uLight;
uniform vec3  uAccent;
uniform vec3  uPale;
uniform float uGlow;
uniform float uInnerSign;
uniform float uAmbient;
uniform float uTime;
uniform float uMirror;
uniform float uReflectionFade;

out vec4 fragColor;

void main() {
    vec3 N = normalize(vNormal);
    if (!gl_FrontFacing) N = -N;
    vec3 V = normalize(uCam - vWorld);
    vec3 L = normalize(uLight - vWorld);
    float ndl = max(dot(N, L), 0.0);
    float fres = pow(1.0 - max(dot(N, V), 0.0), 3.0);
    float inner = smoothstep(0.50, 1.0, vLocal.y * uInnerSign);
    vec3 H = normalize(L + V);
    float spec = pow(max(dot(N, H), 0.0), 118.0);

    // Machined, nearly black metal. The outer faces stay in the room; the amber lives on the
    // inner edge and in the core filament, never as a bronze body.
    vec3 L2 = normalize(vec3(3.2, -0.8, 4.0));
    float fill = max(dot(N, L2), 0.0);
    float brushed = 0.93 + 0.07 * sin(vLocal.x * 220.0 + vLocal.z * 37.0);
    vec3 base = (vec3(0.008, 0.010, 0.012) + vec3(0.022, 0.023, 0.025) * ndl) * brushed;
    base += vec3(0.003, 0.004, 0.005) * fill * 0.30;
    base += uAccent * 0.004 * (0.25 + 0.75 * fill);
    vec3 warm = uAccent * inner * (0.44 + 0.78 * uGlow) * (0.60 + 0.40 * ndl);
    vec3 rim = uAccent * fres * uGlow * 0.62;
    vec3 cool = vec3(0.010, 0.015, 0.020) * fres * (0.45 + 0.55 * uGlow);
    vec3 outline = vec3(0.10, 0.12, 0.14) * pow(1.0 - max(dot(N, V), 0.0), 5.0) * 0.18;
    vec3 col = base + warm + rim + cool + outline + vec3(0.52, 0.53, 0.55) * spec * 0.18;

    float alpha = 1.0;
    if (uMirror > 0.5) {
        col = mix(col, col * vec3(0.82, 0.86, 0.92), 0.45);
        col *= uReflectionFade;
        alpha = uReflectionFade;
    }
    col *= 1.0 - 0.34 * uAmbient;
    fragColor = vec4(col, alpha);
}
