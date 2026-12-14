#version 450
// Фрагментный шейдер мира: текстура атласа, свет, свечение, туман.

layout(location = 0) in vec2 v_uv;
layout(location = 1) in vec3 v_light;
layout(location = 2) in float v_depth;

layout(location = 0) out vec4 out_color;

layout(set = 0, binding = 0) uniform sampler2D atlas;

layout(push_constant) uniform Push {
    mat4 vp;
    vec4 tint;
    vec4 fog;
} pc;

void main() {
    // Прижимаем UV к краям атласа: без этого на границе тайла выборка
    // задевает соседний тайл, и по краям граней проступает сетка.
    vec4 tex = texture(atlas, clamp(v_uv, 0.0, 1.0));

    // Затенение грани × небесный свет, плюс собственное свечение (лампа, лава).
    float k = v_light.x * v_light.y;
    vec3 c = tex.rgb * pc.tint.rgb * k + vec3(v_light.z);

    // Туман: плавно уводим дальние блоки в цвет неба.
    float near = pc.fog.w;
    float far = near + pc.fog.w * 1.4;
    float f = clamp((v_depth - near) / max(far - near, 0.001), 0.0, 1.0);
    c = mix(c, pc.fog.rgb, f);

    // Альфа из текстуры: вода и стекло полупрозрачные, остальное непрозрачно.
    out_color = vec4(c, tex.a);
}
