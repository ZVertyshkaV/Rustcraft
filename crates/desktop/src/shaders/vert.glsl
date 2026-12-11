#version 330 core

layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec2 a_uv;
layout(location = 2) in vec3 a_light;

uniform mat4 u_vp;

out vec2 v_uv;
out vec3 v_light;
out float v_depth;

void main() {
    vec4 clip = u_vp * vec4(a_pos, 1.0);
    gl_Position = clip;
    v_uv = a_uv;
    v_light = a_light;
    v_depth = clip.z / clip.w; // NDC depth
}