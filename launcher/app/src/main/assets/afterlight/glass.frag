#version 300 es
precision highp float;

in vec3 vWorld;
in vec3 vNormal;
in vec3 vLocal;

uniform vec3  uCam;
uniform vec3  uAccent;
uniform vec3  uPale;
uniform float uAlpha;
uniform float uAmbient;
uniform float uTime;

out vec4 fragColor;

void main() {
    vec3 N = normalize(vNormal);
    vec3 V = normalize(uCam - vWorld);
    float f = abs(dot(N, V));
    float fres = pow(1.0 - f, 2.2);
    vec3 col = vec3(0.014, 0.022, 0.028) + uAccent * fres * 0.11;
    col += uPale * pow(1.0 - f, 5.0) * 0.035;
    // Smoked glass is not a mirror; a slow diagonal sheen keeps it alive without a filter.
    float sheen = smoothstep(0.55, 0.95, sin(vWorld.y * 1.7 - vWorld.x * 0.5 + uTime * 0.05) * 0.5 + 0.5);
    col += uPale * sheen * 0.006;
    col *= 1.0 - 0.25 * uAmbient;
    float a = uAlpha * (0.16 + 0.84 * fres);
    fragColor = vec4(col, a);
}
