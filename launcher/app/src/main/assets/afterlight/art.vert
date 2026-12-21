#version 300 es
precision highp float;

layout(location = 0) in vec3 aPos;
layout(location = 1) in vec2 aUv;

uniform mat4 uArtGroup;
uniform mat4 uModel;
uniform mat4 uViewProj;

out vec2 vUv;

void main() {
    vec4 world = uArtGroup * uModel * vec4(aPos, 1.0);
    vUv = aUv;
    gl_Position = uViewProj * world;
}
