#version 450
// Фрагментный шейдер интерфейса: атлас шрифта и иконок, умноженный на цвет.

layout(location = 0) in vec2 v_uv;
layout(location = 1) in vec4 v_col;

layout(location = 0) out vec4 out_color;

layout(set = 0, binding = 0) uniform sampler2D atlas;

void main() {
    vec4 tex = texture(atlas, v_uv);
    out_color = vec4(v_col.rgb * tex.rgb, v_col.a * tex.a);
}
