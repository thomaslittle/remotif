#version 300 es
precision highp float;

layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNormal;
layout(location = 2) in vec3 aLocal;

uniform mat4 uGroup;
uniform mat4 uModel;
uniform mat3 uNormalMat;
uniform mat4 uViewProj;

out vec3 vWorld;
out vec3 vNormal;
out vec3 vLocal;

void main() {
    vec4 world = uGroup * uModel * vec4(aPos, 1.0);
    vWorld = world.xyz;
    vNormal = uNormalMat * aNormal;
    vLocal = aLocal;
    gl_Position = uViewProj * world;
}
