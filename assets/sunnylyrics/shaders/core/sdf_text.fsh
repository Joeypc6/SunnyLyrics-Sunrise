#version 330
#extension GL_ARB_separate_shader_objects : require

// Sunny Lyrics: smooth world lyrics from signed distance fields (src/game/sdf.rs). The field is 0.5 on a glyph's
// outline, rising 0.5 a font pixel inside and falling 0.5 a font pixel outside, sampled linearly, so the edge is cut
// at the same place at any size: no texel steps however close. RING is the first pass: the dark ring round the
// letters alone (soft, about half a font pixel out), drawn for a whole frame's lyrics before any letter, so one
// letter's ring never darkens the next letter. BOLD moves the edge out.

uniform sampler2D SdfAtlas;

layout(location = 0) in vec2 texCoord0;
layout(location = 1) in vec4 vertexColor;

layout(location = 0) out vec4 fragColor;

void main() {
    float v = texture(SdfAtlas, texCoord0).a;
    // Half a screen pixel of the field either side of the edge: anti-aliased at any size. Capped: at a quad's edge
    // the derivative can jump to the next glyph's texels, and an unbounded width drew faint lines there.
    float w = clamp(fwidth(v) * 0.75, 0.002, 0.15);
#ifdef BOLD
    float edge = 0.5 - 0.11;
#else
    float edge = 0.5;
#endif
#ifdef RING
    float a = smoothstep(edge - 0.3 - w, edge - 0.3 + w, v) * 0.62;
    vec3 rgb = vec3(0.0);
#else
    float a = smoothstep(edge - w, edge + w, v);
    vec3 rgb = vertexColor.rgb;
#endif
    a *= vertexColor.a;
    if (a < 0.003) {
        discard;
    }
    fragColor = vec4(rgb, a);
}
