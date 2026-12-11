//! Исходники шейдеров GLES2.

pub const WORLD_VS: &str = r#"
attribute vec3 aPos;
attribute vec2 aUV;
attribute vec3 aLight;
uniform mat4 uMVP;
varying vec2 vUV;
varying vec3 vLight;
varying float vFog;
void main() {
    vec4 p = uMVP * vec4(aPos, 1.0);
    gl_Position = p;
    vUV = aUV;
    vLight = aLight;
    vFog = clamp((p.w - 44.0) / 60.0, 0.0, 1.0);
}
"#;

pub const WORLD_FS: &str = r#"
precision mediump float;
varying vec2 vUV;
varying vec3 vLight;
varying float vFog;
uniform sampler2D uTex;
uniform vec3 uSkyCol;
uniform float uDaylight;
void main() {
    vec4 tex = texture2D(uTex, vUV);
    if (tex.a < 0.05) discard;
    float shade = vLight.x * mix(0.30, 1.0, uDaylight) * vLight.y;
    vec3 col = tex.rgb * shade + vec3(vLight.z * 0.55);
    gl_FragColor = vec4(mix(col, uSkyCol, vFog), tex.a);
}
"#;

pub const UI_VS: &str = r#"
attribute vec2 aPos;
attribute vec2 aUV;
uniform mat4 uOrtho;
varying vec2 vUV;
void main() {
    gl_Position = uOrtho * vec4(aPos, 0.0, 1.0);
    vUV = aUV;
}
"#;

pub const UI_FS: &str = r#"
precision mediump float;
varying vec2 vUV;
uniform sampler2D uTex;
uniform vec4 uColor;
uniform float uUseTex;
void main() {
    if (uUseTex > 0.5) {
        vec4 t = texture2D(uTex, vUV);
        if (t.a < 0.05) discard;
        gl_FragColor = vec4(t.rgb * uColor.rgb, t.a * uColor.a);
    } else {
        gl_FragColor = uColor;
    }
}
"#;
