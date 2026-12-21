#version 300 es
precision highp float;

in vec2 vUv;
out vec4 fragColor;

uniform sampler2D uScene;
uniform float uThreshold;
uniform float uKnee;

void main() {
    vec3 c = texture(uScene, vUv).rgb;
    float br = max(c.r, max(c.g, c.b));
    float soft = clamp((br - uThreshold + uKnee) / (2.0 * uKnee), 0.0, 1.0);
    soft = soft * soft * uKnee;
    float contrib = max(soft, br - uThreshold) / max(br, 0.0001);
    fragColor = vec4(c * contrib, 1.0);
}
