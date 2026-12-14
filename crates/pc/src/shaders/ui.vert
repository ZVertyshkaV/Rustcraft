#version 450
// Вершинный шейдер интерфейса: 2D-координаты в пикселях экрана.

layout(location = 0) in vec2 in_pos;   // пиксели, левый верхний угол
layout(location = 1) in vec2 in_uv;
layout(location = 2) in vec4 in_col;   // цвет с альфой

layout(location = 0) out vec2 v_uv;
layout(location = 1) out vec4 v_col;

layout(push_constant) uniform Push {
    vec4 screen;   // ширина и высота окна в пикселях
} pc;

void main() {
    v_uv = in_uv;
    v_col = in_col;
    // Пиксели → нормализованные координаты устройства.
    // Ось Y в Vulkan смотрит вниз, как и в Win32, поэтому минус не нужен:
    // с ним каждый прямоугольник переворачивался вокруг своего центра.
    vec2 p = in_pos / pc.screen.xy * 2.0 - 1.0;
    gl_Position = vec4(p.x, p.y, 0.0, 1.0);
}
