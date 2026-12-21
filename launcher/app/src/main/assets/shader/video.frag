// Remotif "video": a staged looping video, drawn cover-fit at the video's own resolution, with
// a little focus parallax. Body of a custom scene: custom_preamble.glsl supplies the uniforms.
// deformation = parallax zoom/pan, intensity = exposure (0.9 leaves the picture unchanged),
// uP0 = vignette 0..1, uP1 = saturation change -1..1, uP2 = tint towards colors[4] 0..1.

void main() {
    float va = uVideoSize.x / max(uVideoSize.y, 1.0);
    vec2 visible = va > uAspect ? vec2(uAspect / va, 1.0) : vec2(1.0, va / uAspect);
    float zoom = 1.0 + 0.06 * uDeformation;
    vec2 c = (vUV - 0.5) * visible / zoom - uFocus * 0.03 * uDeformation * visible;
    vec3 col = videoAt(c + 0.5).rgb;
    col *= 0.5 + uIntensity * 0.55;
    float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
    col = mix(vec3(luma), col, 1.0 + uP1);
    col = mix(col, col * uHighlight * 1.4, clamp(uP2, 0.0, 1.0));
    float vig = smoothstep(1.2, 0.35, length((vUV - 0.5) * vec2(uAspect, 1.0)));
    col *= mix(1.0, vig, clamp(uP0, 0.0, 1.0));
    col *= smoothstep(0.0, 0.7, uIntro);
    FRAGCOLOR = vec4(col, 1.0);
}
