#version 330 core

in vec2 v_uv;
in vec3 v_light;
in float v_depth;

uniform sampler2D u_atlas;
uniform vec3 u_tint;
uniform vec2 u_fog; // x = near, y = far
uniform vec3 u_sky;

out vec4 fragColor;

// NDC depth [-1,1] -> view space depth (linear)
float ndc_to_linear(float ndc, float near, float far) {
    return (2.0 * near * far) / (far + near - ndc * (far - near));
}

void main() {
    vec4 tex = texture(u_atlas, v_uv);
    
    if (tex.a < 0.04) {
        discard;
    }
    
    float shade = v_light.x;
    float sky_light = v_light.y;
    float emit = v_light.z;
    
    float light_k = shade * sky_light;
    vec3 color = tex.rgb * u_tint * light_k + vec3(emit);
    
    // Туман: линейная глубина -> фактор тумана
    float linear_depth = ndc_to_linear(v_depth, u_fog.x, u_fog.y);
    float fog = smoothstep(u_fog.x, u_fog.y, linear_depth);
    
    color += (u_sky - color) * fog;
    
    fragColor = vec4(color, tex.a);
}