#version 450
// Вершинный шейдер мира.
// Вершина: позиция (3), UV атласа (2), свет (3: затенение грани, небесный свет, свечение).

layout(location = 0) in vec3 in_pos;
layout(location = 1) in vec2 in_uv;
layout(location = 2) in vec3 in_light;

layout(location = 0) out vec2 v_uv;
layout(location = 1) out vec3 v_light;
layout(location = 2) out float v_depth;

layout(push_constant) uniform Push {
    mat4 vp;     // матрица вида и проекции
    vec4 tint;   // rgb — уровень дневного света
    vec4 fog;    // rgb — цвет неба, w — дальность тумана
} pc;

void main() {
    v_uv = in_uv;
    v_light = in_light;
    vec4 p = pc.vp * vec4(in_pos, 1.0);
    // w — это расстояние до камеры в clip-пространстве: по нему считаем туман.
    v_depth = p.w;
    gl_Position = p;
}
