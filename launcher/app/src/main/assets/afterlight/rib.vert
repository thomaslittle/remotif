#version 300 es
precision highp float;

layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNormal;
layout(location = 2) in vec3 aLocal;

uniform mat4 uGroup;
uniform mat4 uModel;
uniform mat3 uNormalMat;
uniform mat4 uViewProj;
uniform float uSignal;
uniform float uTime;
uniform float uMirror;

out vec3 vWorld;
out vec3 vNormal;
out vec3 vLocal;

void main() {
    vec4 world = uGroup * uModel * vec4(aPos, 1.0);
    // A very brief, low-amplitude phase slip travels through the sculpture only.
    float band = smoothstep(0.05, 0.0, abs(world.y - 0.55));
    world.x += sin(world.y * 14.0 + uTime * 42.0) * 0.012 * band * uSignal;
    if (uMirror > 0.5) {
        world.x += sin(world.z * 19.0 + world.y * 26.0) * 0.008;
    }
    vWorld = world.xyz;
    vNormal = uNormalMat * aNormal;
    vLocal = aLocal;
    gl_Position = uViewProj * world;
}
