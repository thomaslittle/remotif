#version 300 es
precision highp float;

in vec3 vLocal;
in float vFacing;

uniform vec3  uAccent;
uniform vec3  uPale;
uniform float uGlow;
uniform float uHalo;
uniform float uAmbient;
uniform float uTime;
uniform float uMirror;
uniform float uReflectionFade;

out vec4 fragColor;

void main() {
    float pulse = 0.76 + 0.24 * sin(uTime * 1.65 + vLocal.x * 7.0 + vLocal.z * 4.0);
    vec3 col = mix(uAccent, uPale, 0.38) * uGlow * pulse * 1.85;
    float a = uGlow * (0.30 + 0.70 * pulse) * 0.72;
    if (uHalo > 0.5) {
        float fy = abs(vLocal.y - 0.485) / 0.155;
        float fz = abs(vLocal.z) / 0.34;
        float fall = 1.0 - smoothstep(0.0, 1.0, max(fy, fz));
        col *= fall * 0.78;
        a *= fall * 0.50;
    }
    if (uMirror > 0.5) {
        a *= uReflectionFade * 0.7;
        col *= uReflectionFade;
    }
    a *= 1.0 - 0.45 * uAmbient;
    fragColor = vec4(col, a);
}
