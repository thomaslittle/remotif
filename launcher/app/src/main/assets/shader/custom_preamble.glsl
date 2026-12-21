// Remotif custom shader preamble. Every `custom` and `video` scene starts with this text, after
// common.glsl (precision, VIN/FRAGCOLOR/TEX). Write `void main()` and set FRAGCOLOR.
//
// Standard uniforms (all scenes):
//   uTime         seconds since the layer started, times shader.speed
//   uLoop         shader.loopSeconds; motion periodic in uLoop loops seamlessly, live and baked
//   uIntro        0..1 over the first 1.2 s; multiply the output by smoothstep(0.0, 0.7, uIntro) to fade in
//   uAspect       width / height of the render (16:9)
//   uFocus        focus parallax in about -0.45..0.45 (d-pad moves it); add it to the camera
//   uSoftness, uDeformation, uIntensity   shader.softness / deformation / intensity, 0..1
//   uColA1 uColA2 uColB1 uColB2 uHighlight   shader.colors (five linear sRGB colours)
//   uBgTop uBgBottom                      shader.background
//   uP0..uP7      shader.params, any floats
// vUV is 0..1 with y up. Keep the shader GLSL ES 1.00 compatible: constant loop bounds, no
// bitwise operators, no dynamic uniform array indexing.

VIN vec2 vUV;

uniform float uTime;
uniform float uLoop;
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

uniform float uP0;
uniform float uP1;
uniform float uP2;
uniform float uP3;
uniform float uP4;
uniform float uP5;
uniform float uP6;
uniform float uP7;

#ifdef HAS_EXTERNAL
// shader.video: a staged looping video, hardware decoded.
//   videoAt(uv)  the video's colour at uv (0..1, y up), already corrected for the decoder's transform
//   uVideoSize   the video's pixel size
uniform samplerExternalOES uVideo;
uniform mat4 uVideoT;
uniform vec2 uVideoSize;

vec4 videoAt(vec2 uv) {
    return TEX(uVideo, (uVideoT * vec4(uv, 0.0, 1.0)).xy);
}
#endif
