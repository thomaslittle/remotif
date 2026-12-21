#version 300 es
precision highp float;

in vec2 vUv;
out vec4 fragColor;

uniform sampler2D uTex;
uniform vec2 uStep; // one texel in the blur direction, times radius

void main() {
    vec3 c = texture(uTex, vUv).rgb * 0.227027;
    c += texture(uTex, vUv + uStep * 1.0).rgb * 0.194594;
    c += texture(uTex, vUv - uStep * 1.0).rgb * 0.194594;
    c += texture(uTex, vUv + uStep * 2.0).rgb * 0.121621;
    c += texture(uTex, vUv - uStep * 2.0).rgb * 0.121621;
    c += texture(uTex, vUv + uStep * 3.0).rgb * 0.054054;
    c += texture(uTex, vUv - uStep * 3.0).rgb * 0.054054;
    c += texture(uTex, vUv + uStep * 4.0).rgb * 0.016216;
    c += texture(uTex, vUv - uStep * 4.0).rgb * 0.016216;
    fragColor = vec4(c, 1.0);
}
