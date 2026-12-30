//! Drawing the scene with the OpenGL context egui already has: an
//! offscreen, multisampled picture with one soft shadow map, then laid into
//! egui's frame where the scene's rect is. Every bit of GL state touched is
//! put back for egui afterwards.

use super::math::{V3, M4};
use super::scene::{self, Frame, INST_FLOATS};
use eframe::glow::{self, HasContext};
use std::collections::HashMap;
use std::sync::Arc;

const VS: &str = r#"
layout(location=0) in vec3 aPos;
layout(location=1) in vec3 aNor;
layout(location=2) in vec2 aUv;
layout(location=3) in vec3 aCol;
layout(location=4) in vec4 iM0;
layout(location=5) in vec4 iM1;
layout(location=6) in vec4 iM2;
layout(location=7) in vec4 iM3;
layout(location=8) in vec4 iCol;
layout(location=9) in vec4 iEmi;
layout(location=10) in vec4 iExt;
uniform mat4 uVP;
uniform mat4 uLightVP;
out vec3 vW;
out vec3 vN;
out vec2 vUv;
out vec3 vCol;
out vec4 vSh;
flat out vec4 fCol;
flat out vec4 fEmi;
flat out vec4 fExt;
void main() {
  mat4 M = mat4(iM0, iM1, iM2, iM3);
  vec4 w = M * vec4(aPos, 1.0);
  vW = w.xyz;
  mat3 nm = transpose(inverse(mat3(M)));
  vN = normalize(nm * aNor);
  vUv = aUv;
  vCol = iExt.y > 0.5 ? aCol : vec3(1.0);
  fCol = iCol; fEmi = iEmi; fExt = iExt;
  vSh = uLightVP * vec4(vW + vN * 0.03, 1.0);
  gl_Position = uVP * w;
}
"#;

const FS: &str = r#"
in vec3 vW;
in vec3 vN;
in vec2 vUv;
in vec3 vCol;
in vec4 vSh;
flat in vec4 fCol;
flat in vec4 fEmi;
flat in vec4 fExt;
uniform vec3 uCam;
uniform vec3 uSky;
uniform vec3 uGround;
uniform vec3 uSunDir;
uniform vec3 uSunCol;
uniform vec3 uBackDir;
uniform vec3 uBackCol;
uniform int uNP;
uniform vec3 uPPos[12];
uniform vec3 uPCol[12];
uniform sampler2DShadow uShadow;
uniform float uTexel;
uniform float uExposure;
out vec4 oColor;
const float PI = 3.141592653589793;
float sat(float x) { return clamp(x, 0.0, 1.0); }
vec3 toLin(vec3 c) { return pow(c, vec3(2.2)); }
vec3 toSrgb(vec3 c) {
  vec3 a = 1.055 * pow(c, vec3(0.41666)) - 0.055;
  vec3 b = c * 12.92;
  return mix(a, b, vec3(lessThan(c, vec3(0.0031308))));
}
vec3 hex(float r, float g, float b) { return toLin(vec3(r, g, b) / 255.0); }
// the mockup's feather bump texture, drawn here instead of read
float featherH(vec2 uv) {
  vec2 p = vec2(fract(uv.x * 5.0), 1.0 - fract(uv.y * 4.0)) * 256.0;
  int r0 = max(0, int(ceil((p.y - 25.0) / 28.0)));
  int r1 = min(9, int(floor((p.y + 25.0) / 28.0)));
  for (int r = r0; r <= r1; r++) {
    float y = float(r) * 28.0;
    float ox = 16.0 + float(r - (r / 2) * 2) * 16.0;
    float q0 = floor((p.x - ox) / 32.0 + 0.5);
    for (int k = 1; k >= -1; k--) {
      float x = (q0 + float(k)) * 32.0 + ox;
      vec2 d = (p - vec2(x, y)) / vec2(17.0, 25.0);
      if (dot(d, d) <= 1.0) {
        float dx = p.x - x, dy = p.y - y;
        float bq = 88.0 + 8.0 * dy;
        float t = (-bq + sqrt(max(bq * bq - 4.0 * 468.0 * (4.0 - dx * dx - dy * dy), 0.0))) / (2.0 * 468.0);
        t = clamp(t, 0.0, 1.0);
        if (t < 0.75) return mix(0.4, 0.667, t / 0.75);
        if (t < 0.9) return mix(0.667, 0.867, (t - 0.75) / 0.15);
        return mix(0.867, 0.267, (t - 0.9) / 0.1);
      }
    }
  }
  return 0.467;
}
vec3 perturb(vec3 pos, vec3 n, vec2 dh) {
  vec3 sx = normalize(dFdx(pos));
  vec3 sy = normalize(dFdy(pos));
  vec3 r1 = cross(sy, n);
  vec3 r2 = cross(n, sx);
  float det = dot(sx, r1);
  vec3 g = sign(det) * (dh.x * r1 + dh.y * r2);
  return normalize(abs(det) * n - g);
}
vec3 wall(vec3 col, int pat, vec2 uv) {
  vec2 p = vec2(uv.x * 512.0, (1.0 - uv.y) * 384.0);
  vec3 dark = mix(col, hex(26.0, 16.0, 48.0), 0.09);
  vec3 c = col;
  float aa = 1.2;
  if (pat == 0) {
    float m = mod(p.x, 52.0);
    c = mix(col, dark, smoothstep(-aa, 0.0, m) * (1.0 - smoothstep(20.0 - aa, 20.0, m)));
  } else if (pat == 1) {
    float row = floor(p.y / 48.0 + 0.5);
    float cy = row * 48.0;
    float ox = mod(row, 2.0) * 28.0;
    float cx = floor((p.x - ox) / 56.0 + 0.5) * 56.0 + ox;
    float d = length(p - vec2(cx, cy));
    c = mix(col, dark, 1.0 - smoothstep(8.0 - aa, 8.0, d));
  } else if (pat == 2) {
    float row = floor((p.y - 20.0) / 54.0 + 0.5);
    float cy = row * 54.0 + 20.0;
    float ox = mod(row, 2.0) * 32.0;
    float cx = floor((p.x - ox) / 64.0 + 0.5) * 64.0 + ox;
    vec2 d = abs(p - vec2(cx, cy));
    c = mix(col, dark, 1.0 - smoothstep(12.7 - aa, 12.7, d.x + d.y));
  } else if (pat == 3) {
    vec2 m = mod(p, 48.0);
    float line = 1.0 - smoothstep(2.0, 3.0, min(m.x, m.y));
    c = mix(col, dark, line);
  }
  if (p.y > 384.0 - 34.0) c = mix(col, vec3(1.0), 0.45);
  if (p.y > 384.0 - 37.0 && p.y < 384.0 - 33.0) c = mix(col, hex(26.0, 16.0, 48.0), 0.12);
  return c;
}
vec3 floorPlanks(vec2 uv) {
  float px = uv.x * 512.0;
  int i = int(mod(floor(px / 64.0), 4.0));
  vec3 s = i == 0 ? vec3(184.0, 116.0, 63.0) : i == 1 ? vec3(173.0, 107.0, 57.0) : i == 2 ? vec3(192.0, 124.0, 69.0) : vec3(169.0, 102.0, 54.0);
  s /= 255.0;
  if (mod(px, 64.0) >= 62.0) s = mix(s, vec3(60.0, 25.0, 10.0) / 255.0, 0.35);
  return toLin(s);
}
vec3 painting(vec2 uv) {
  vec2 p = vec2(uv.x * 256.0, (1.0 - uv.y) * 240.0);
  vec3 c = hex(140.0, 214.0, 245.0);
  if (length(p - vec2(185.0, 62.0)) < 32.0) c = hex(255.0, 207.0, 51.0);
  vec2 a = (p - vec2(60.0, 235.0)) / vec2(130.0, 90.0);
  if (dot(a, a) < 1.0) c = hex(124.0, 191.0, 69.0);
  vec2 b = (p - vec2(215.0, 250.0)) / vec2(120.0, 95.0);
  if (dot(b, b) < 1.0) c = hex(47.0, 143.0, 75.0);
  return c;
}
float shadowAt() {
  vec3 s = vSh.xyz / vSh.w * 0.5 + 0.5;
  if (s.x < 0.0 || s.x > 1.0 || s.y < 0.0 || s.y > 1.0 || s.z > 1.0) return 1.0;
  float z = s.z - 0.0006;
  float sum = 0.0;
  // nine taps, each itself filtered 2x2 by the hardware: soft at low cost
  for (int y = -1; y <= 1; y++)
    for (int x = -1; x <= 1; x++)
      sum += texture(uShadow, vec3(s.xy + vec2(float(x), float(y)) * uTexel * 1.6, z));
  return sum / 9.0;
}
vec3 ggx(vec3 L, vec3 V, vec3 N, float rough) {
  vec3 H = normalize(L + V);
  float nl = sat(dot(N, L)), nv = sat(dot(N, V)), nh = sat(dot(N, H)), vh = sat(dot(V, H));
  float a = rough * rough, a2 = a * a;
  float fr = exp2((-5.55473 * vh - 6.98316) * vh);
  vec3 F = vec3(0.04) * (1.0 - fr) + fr;
  float gv = nl * sqrt(a2 + (1.0 - a2) * nv * nv);
  float gl = nv * sqrt(a2 + (1.0 - a2) * nl * nl);
  float Vis = 0.5 / max(gv + gl, 1e-6);
  float dd = nh * nh * (a2 - 1.0) + 1.0;
  float D = a2 / (PI * dd * dd);
  return F * (Vis * D);
}
void main() {
  int kind = int(fEmi.w + 0.5);
  vec3 N0 = normalize(vN);
  if (!gl_FrontFacing) N0 = -N0;
  vec3 N = N0;
  vec3 albedo = fCol.rgb * vCol;
  if (kind >= 10 && kind < 20) albedo = wall(fCol.rgb, kind - 10, vUv);
  else if (kind == 20) albedo = floorPlanks(vUv);
  else if (kind == 21) albedo = painting(vUv);
  if (kind == 2) {
    oColor = vec4(toSrgb(clamp(albedo, 0.0, 1.0)), 1.0);
    return;
  }
  if (kind == 1) {
    vec2 dx = dFdx(vUv), dy = dFdy(vUv);
    float fw = length(fwidth(vUv * vec2(5.0, 4.0) * 256.0));
    float fade = 1.0 - smoothstep(1.5, 5.0, fw);
    if (fade > 0.0) {
      float h0 = featherH(vUv);
      vec2 dh = vec2(featherH(vUv + dx) - h0, featherH(vUv + dy) - h0) * fExt.x * fade;
      N = perturb(vW, N0, dh);
    }
  }
  vec3 dxy = max(abs(dFdx(N0)), abs(dFdy(N0)));
  float rough = min(max(fCol.a, 0.0525) + max(max(dxy.x, dxy.y), dxy.z), 1.0);
  vec3 V = normalize(uCam - vW);
  vec3 diff = albedo / PI;
  float hw = 0.5 * N.y + 0.5;
  vec3 light = mix(uGround, uSky, hw) * diff;
  float sh = shadowAt();
  vec3 L = normalize(uSunDir);
  light += sat(dot(N, L)) * uSunCol * sh * (diff + ggx(L, V, N, rough));
  L = normalize(uBackDir);
  light += sat(dot(N, L)) * uBackCol * (diff + ggx(L, V, N, rough));
  for (int i = 0; i < 12; i++) {
    if (i >= uNP) break;
    vec3 d = uPPos[i] - vW;
    float dist = length(d);
    vec3 Lp = d / max(dist, 1e-4);
    float fall = 1.0 / max(pow(dist, 1.6), 0.01);
    float c4 = dist / 3.4; c4 = c4 * c4; c4 = c4 * c4;
    float cut = sat(1.0 - c4);
    fall *= cut * cut;
    light += sat(dot(N, Lp)) * uPCol[i] * fall * (diff + ggx(Lp, V, N, rough));
  }
  light += fEmi.rgb;
  if (kind == 1) {
    float rim = pow(1.0 - sat(dot(V, N)), 2.6);
    light += albedo * rim * 0.75 + vec3(1.0, 0.95, 0.85) * rim * 0.10;
  }
  light *= uExposure;
  oColor = vec4(toSrgb(clamp(light, 0.0, 1.0)), 1.0);
}
"#;

const DEPTH_VS: &str = r#"
layout(location=0) in vec3 aPos;
layout(location=4) in vec4 iM0;
layout(location=5) in vec4 iM1;
layout(location=6) in vec4 iM2;
layout(location=7) in vec4 iM3;
uniform mat4 uLightVP;
void main() { gl_Position = uLightVP * mat4(iM0, iM1, iM2, iM3) * vec4(aPos, 1.0); }
"#;
const DEPTH_FS: &str = "out vec4 o; void main() { o = vec4(1.0); }";

const BLIT_VS: &str = r#"
out vec2 vUv;
void main() {
  vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
  vUv = p;
  gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
"#;
const BLIT_FS: &str = r#"
in vec2 vUv;
uniform sampler2D uTex;
out vec4 o;
void main() { o = texture(uTex, vUv); }
"#;

/// The light the scene is lit by, as the mockup's lights.
#[derive(Clone, Debug)]
pub struct Light {
    pub sky: V3,
    pub ground: V3,
    pub sun_dir: V3,
    pub sun: V3,
    pub back_dir: V3,
    pub back: V3,
    pub points: Vec<(V3, V3)>,
    pub exposure: f32,
    /// The sun's shadow camera: where it looks from and to, and its box.
    pub shadow_from: V3,
    pub shadow_to: V3,
    pub shadow_box: [f32; 6],
}

/// One picture to draw: the instances, the camera and the light.
pub struct Packet {
    pub frame: Frame,
    pub view: M4,
    pub proj: M4,
    pub cam: V3,
    pub light: Light,
    pub shadow_size: i32,
}

struct GeoGpu {
    /// One vertex array per pass (0: the picture, 1: the shadow), each
    /// with its own instance buffer read from offset 0. Apple's OpenGL makes
    /// a new pipeline for every distinct attribute offset, so offsets that
    /// move from frame to frame cost memory that only grows.
    vao: [glow::VertexArray; 2],
    inst: [glow::Buffer; 2],
    cap: [usize; 2],
    vbo: glow::Buffer,
    ibo: glow::Buffer,
    count: i32,
}

struct Target {
    used: u64,
    w: i32,
    h: i32,
    ms_fbo: glow::Framebuffer,
    ms_color: glow::Renderbuffer,
    ms_depth: glow::Renderbuffer,
    fbo: glow::Framebuffer,
    tex: glow::Texture,
}

pub struct Renderer {
    lit: glow::Program,
    depth: glow::Program,
    blit: glow::Program,
    blit_vao: glow::VertexArray,
    geos: Vec<GeoGpu>,
    /// Pictures by size: Home's house and a bird flying over the page are
    /// drawn in the same frame, each into its own.
    targets: Vec<Target>,
    frame_no: u64,
    shadow: Option<(i32, glow::Framebuffer, glow::Texture)>,
    uni: HashMap<&'static str, Option<glow::UniformLocation>>,
    samples: i32,
    query: Option<glow::Query>,
    query_live: bool,
    /// The last GPU time measured, in milliseconds.
    pub gpu_ms: f32,
}

unsafe fn program(gl: &glow::Context, vs: &str, fs: &str) -> Result<glow::Program, String> {
    let p = gl.create_program()?;
    let mut shaders = Vec::new();
    for (kind, src) in [(glow::VERTEX_SHADER, vs), (glow::FRAGMENT_SHADER, fs)] {
        let s = gl.create_shader(kind)?;
        gl.shader_source(s, &format!("#version 330 core\n{src}"));
        gl.compile_shader(s);
        if !gl.get_shader_compile_status(s) {
            return Err(gl.get_shader_info_log(s));
        }
        gl.attach_shader(p, s);
        shaders.push(s);
    }
    gl.link_program(p);
    if !gl.get_program_link_status(p) {
        return Err(gl.get_program_info_log(p));
    }
    for s in shaders {
        gl.detach_shader(p, s);
        gl.delete_shader(s);
    }
    Ok(p)
}

fn bytes(v: &[f32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}

impl Renderer {
    /// Make the renderer, or say why the GL here can't (the 2D birds then
    /// stay).
    pub fn new(gl: &glow::Context) -> Result<Renderer, String> {
        unsafe {
            let ver = gl.get_parameter_string(glow::VERSION);
            if ver.contains("OpenGL ES") {
                return Err(format!("OpenGL ES ({ver})"));
            }
            let lit = program(gl, VS, FS)?;
            let depth = program(gl, DEPTH_VS, DEPTH_FS)?;
            let blit = program(gl, BLIT_VS, BLIT_FS)?;
            let blit_vao = gl.create_vertex_array()?;
            let max = gl.get_parameter_i32(glow::MAX_SAMPLES);
            let mut uni = HashMap::new();
            for n in ["uVP", "uLightVP", "uCam", "uSky", "uGround", "uSunDir", "uSunCol", "uBackDir", "uBackCol", "uNP", "uPPos", "uPCol", "uShadow", "uTexel", "uExposure"] {
                uni.insert(n, gl.get_uniform_location(lit, n));
            }
            let query = gl.create_query().ok();
            Ok(Renderer { lit, depth, blit, blit_vao, geos: Vec::new(), targets: Vec::new(), frame_no: 0, shadow: None, uni, samples: max.clamp(0, 4), query, query_live: false, gpu_ms: 0.0 })
        }
    }

    unsafe fn upload_geos(&mut self, gl: &glow::Context) -> Result<(), String> {
        if self.geos.len() >= scene::geo_count() {
            return Ok(());
        }
        for g in scene::geos_from(self.geos.len()) {
            let mut data: Vec<f32> = Vec::with_capacity(g.pos.len() * 11);
            for i in 0..g.pos.len() {
                data.extend_from_slice(&g.pos[i]);
                data.extend_from_slice(&g.nor[i]);
                data.extend_from_slice(&g.uv[i]);
                data.extend_from_slice(&g.col[i]);
            }
            let vbo = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&data), glow::STATIC_DRAW);
            let ibo = gl.create_buffer()?;
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ibo));
            let idx: &[u8] = std::slice::from_raw_parts(g.idx.as_ptr() as *const u8, g.idx.len() * 4);
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, idx, glow::STATIC_DRAW);
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, None);
            let mut vaos = Vec::new();
            let mut insts = Vec::new();
            for _ in 0..2 {
                let vao = gl.create_vertex_array()?;
                gl.bind_vertex_array(Some(vao));
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
                let stride = 11 * 4;
                gl.enable_vertex_attrib_array(0);
                gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
                gl.enable_vertex_attrib_array(1);
                gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
                gl.enable_vertex_attrib_array(2);
                gl.vertex_attrib_pointer_f32(2, 2, glow::FLOAT, false, stride, 24);
                gl.enable_vertex_attrib_array(3);
                gl.vertex_attrib_pointer_f32(3, 3, glow::FLOAT, false, stride, 32);
                gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ibo));
                let inst = gl.create_buffer()?;
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(inst));
                gl.buffer_data_size(glow::ARRAY_BUFFER, (16 * INST_FLOATS * 4) as i32, glow::DYNAMIC_DRAW);
                let istride = (INST_FLOATS * 4) as i32;
                for a in 4..=10u32 {
                    gl.enable_vertex_attrib_array(a);
                    gl.vertex_attrib_pointer_f32(a, 4, glow::FLOAT, false, istride, ((a - 4) * 16) as i32);
                    gl.vertex_attrib_divisor(a, 1);
                }
                gl.bind_vertex_array(None);
                vaos.push(vao);
                insts.push(inst);
            }
            self.geos.push(GeoGpu { vao: [vaos[0], vaos[1]], inst: [insts[0], insts[1]], cap: [16, 16], vbo, ibo, count: g.idx.len() as i32 });
        }
        Ok(())
    }

    unsafe fn ensure_target(&mut self, gl: &glow::Context, w: i32, h: i32) -> Result<usize, String> {
        if let Some(i) = self.targets.iter().position(|t| t.w == w && t.h == h) {
            self.targets[i].used = self.frame_no;
            return Ok(i);
        }
        // a size not seen in the last second goes: the window was resized
        let now = self.frame_no;
        let old: Vec<usize> = (0..self.targets.len()).filter(|i| now.saturating_sub(self.targets[*i].used) > 60).collect();
        for i in old.into_iter().rev() {
            let t = self.targets.remove(i);
            Self::delete_target(gl, t);
        }
        if self.targets.len() >= 3 {
            let i = (0..self.targets.len()).min_by_key(|i| self.targets[*i].used).unwrap();
            let t = self.targets.remove(i);
            Self::delete_target(gl, t);
        }
        // a 2x screen's pixels are already small enough that edges look the
        // same without multisampling, which would cost ~35 MB more
        let samples = if w * h > 2_000_000 { 0 } else { self.samples };
        let ms_fbo = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(ms_fbo));
        let ms_color = gl.create_renderbuffer()?;
        gl.bind_renderbuffer(glow::RENDERBUFFER, Some(ms_color));
        gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, samples, glow::RGBA8, w, h);
        gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::RENDERBUFFER, Some(ms_color));
        let ms_depth = gl.create_renderbuffer()?;
        gl.bind_renderbuffer(glow::RENDERBUFFER, Some(ms_depth));
        gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, samples, glow::DEPTH_COMPONENT24, w, h);
        gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(ms_depth));
        if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
            return Err("multisampled framebuffer incomplete".into());
        }
        let fbo = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        let tex = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, None);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
        if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
            return Err("resolve framebuffer incomplete".into());
        }
        self.targets.push(Target { used: self.frame_no, w, h, ms_fbo, ms_color, ms_depth, fbo, tex });
        Ok(self.targets.len() - 1)
    }

    unsafe fn ensure_shadow(&mut self, gl: &glow::Context, size: i32) -> Result<(), String> {
        if let Some((s, _, _)) = self.shadow {
            if s == size {
                return Ok(());
            }
        }
        if let Some((_, f, t)) = self.shadow.take() {
            gl.delete_framebuffer(f);
            gl.delete_texture(t);
        }
        let tex = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        // 16 bits are plenty across the light's short box, at half the memory
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::DEPTH_COMPONENT16 as i32, size, size, 0, glow::DEPTH_COMPONENT, glow::UNSIGNED_SHORT, None);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_COMPARE_MODE, glow::COMPARE_REF_TO_TEXTURE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_COMPARE_FUNC, glow::LEQUAL as i32);
        let fbo = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::TEXTURE_2D, Some(tex), 0);
        gl.draw_buffer(glow::NONE);
        gl.read_buffer(glow::NONE);
        if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
            return Err("shadow framebuffer incomplete".into());
        }
        self.shadow = Some((size, fbo, tex));
        Ok(())
    }

    /// Fill each shape's own instance buffer for pass `k` and draw it.
    unsafe fn draw_pass(&mut self, gl: &glow::Context, lists: &[(&u32, &Vec<f32>)], k: usize) {
        for (g, v) in lists {
            let n = v.len() / INST_FLOATS;
            let Some(geo) = self.geos.get_mut(**g as usize) else { continue };
            if n == 0 {
                continue;
            }
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(geo.inst[k]));
            if n > geo.cap[k] {
                geo.cap[k] = (n * 3 / 2).max(16);
                gl.buffer_data_size(glow::ARRAY_BUFFER, (geo.cap[k] * INST_FLOATS * 4) as i32, glow::DYNAMIC_DRAW);
            }
            gl.buffer_sub_data_u8_slice(glow::ARRAY_BUFFER, 0, bytes(v));
            gl.bind_vertex_array(Some(geo.vao[k]));
            gl.draw_elements_instanced(glow::TRIANGLES, geo.count, glow::UNSIGNED_INT, 0, n as i32);
        }
        gl.bind_vertex_array(None);
    }

    unsafe fn delete_target(gl: &glow::Context, t: Target) {
        gl.delete_framebuffer(t.ms_fbo);
        gl.delete_renderbuffer(t.ms_color);
        gl.delete_renderbuffer(t.ms_depth);
        gl.delete_framebuffer(t.fbo);
        gl.delete_texture(t.tex);
    }

    /// Let go of the big buffers (the picture and the shadow map) while the
    /// house isn't on screen; they come back on the next frame that draws it.
    pub fn release(&mut self, gl: &glow::Context) {
        unsafe {
            for t in std::mem::take(&mut self.targets) {
                Self::delete_target(gl, t);
            }
            if let Some((_, f, t)) = self.shadow.take() {
                gl.delete_framebuffer(f);
                gl.delete_texture(t);
            }
        }
    }

    pub fn holds_buffers(&self) -> bool {
        !self.targets.is_empty() || self.shadow.is_some()
    }

    /// Draw `p` into the viewport egui gave this callback, then leave the
    /// GL state as egui wants it.
    pub fn paint(&mut self, gl: &glow::Context, p: &Packet, vx: i32, vy: i32, vw: i32, vh: i32, clip: (i32, i32, i32, i32)) -> Result<(), String> {
        self.paint_inner(gl, p, vx, vy, vw, vh, clip, false).map(|_| ())
    }

    /// Draw `p` into a `w`×`h` picture and read it back: premultiplied
    /// RGBA, top row first (for the small faces made once from the 3D bird).
    pub fn snap(&mut self, gl: &glow::Context, p: &Packet, w: i32, h: i32) -> Result<Vec<u8>, String> {
        self.paint_inner(gl, p, 0, 0, w, h, (0, 0, w, h), true)
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_inner(&mut self, gl: &glow::Context, p: &Packet, vx: i32, vy: i32, vw: i32, vh: i32, clip: (i32, i32, i32, i32), read: bool) -> Result<Vec<u8>, String> {
        if vw <= 0 || vh <= 0 {
            return Ok(Vec::new());
        }
        unsafe {
            // the time the last frame took on the GPU, if it's ready
            if let (Some(q), true) = (self.query, self.query_live) {
                if gl.get_query_parameter_u32(q, glow::QUERY_RESULT_AVAILABLE) != 0 {
                    self.gpu_ms = gl.get_query_parameter_u32(q, glow::QUERY_RESULT) as f32 / 1.0e6;
                    self.query_live = false;
                }
            }
            let timing = !read && !self.query_live && self.query.is_some();
            if timing {
                gl.begin_query(glow::TIME_ELAPSED, self.query.unwrap());
            }
            self.upload_geos(gl)?;
            self.frame_no += 1;
            let ti = self.ensure_target(gl, vw, vh)?;
            self.ensure_shadow(gl, p.shadow_size)?;
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LESS);
            gl.depth_mask(true);
            gl.enable(glow::CULL_FACE);
            gl.front_face(glow::CCW);

            let l = &p.light;
            let b = l.shadow_box;
            let light_vp = M4::ortho(b[0], b[1], b[2], b[3], b[4], b[5]).mul(&M4::look_at(l.shadow_from, l.shadow_to, super::math::v3(0.0, 1.0, 0.0)));

            // the shadow map
            let mut casters: Vec<(&u32, &Vec<f32>)> = p.frame.cast.iter().collect();
            casters.sort_by_key(|(g, _)| **g);
            let mut drawn: Vec<(&u32, &Vec<f32>)> = p.frame.draw.iter().collect();
            drawn.sort_by_key(|(g, _)| **g);
            let (ssize, sfbo, stex) = self.shadow.unwrap();
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(sfbo));
            gl.viewport(0, 0, ssize, ssize);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.color_mask(false, false, false, false);
            gl.cull_face(glow::FRONT);
            gl.use_program(Some(self.depth));
            gl.uniform_matrix_4_f32_slice(gl.get_uniform_location(self.depth, "uLightVP").as_ref(), false, &light_vp.0);
            self.draw_pass(gl, &casters, 1);
            gl.color_mask(true, true, true, true);
            gl.cull_face(glow::BACK);

            // the picture
            let t = &self.targets[ti];
            let (ms_fbo, fbo, tex, tw, th) = (t.ms_fbo, t.fbo, t.tex, t.w, t.h);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(ms_fbo));
            gl.viewport(0, 0, tw, th);
            gl.clear_color(0.0, 0.0, 0.0, 0.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            gl.use_program(Some(self.lit));
            let u = |n: &str| self.uni.get(n).and_then(|x| x.as_ref());
            gl.uniform_matrix_4_f32_slice(u("uVP"), false, &p.proj.mul(&p.view).0);
            gl.uniform_matrix_4_f32_slice(u("uLightVP"), false, &light_vp.0);
            gl.uniform_3_f32(u("uCam"), p.cam.x, p.cam.y, p.cam.z);
            let v3u = |n: &str, v: V3| gl.uniform_3_f32(u(n), v.x, v.y, v.z);
            v3u("uSky", l.sky);
            v3u("uGround", l.ground);
            v3u("uSunDir", l.sun_dir);
            v3u("uSunCol", l.sun);
            v3u("uBackDir", l.back_dir);
            v3u("uBackCol", l.back);
            let np = l.points.len().min(12);
            gl.uniform_1_i32(u("uNP"), np as i32);
            let pp: Vec<f32> = l.points.iter().take(12).flat_map(|(p, _)| p.arr()).collect();
            let pc: Vec<f32> = l.points.iter().take(12).flat_map(|(_, c)| c.arr()).collect();
            if np > 0 {
                gl.uniform_3_f32_slice(u("uPPos"), &pp);
                gl.uniform_3_f32_slice(u("uPCol"), &pc);
            }
            gl.uniform_1_f32(u("uTexel"), 1.0 / ssize as f32);
            gl.uniform_1_f32(u("uExposure"), l.exposure);
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(stex));
            gl.uniform_1_i32(u("uShadow"), 1);
            self.draw_pass(gl, &drawn, 0);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.active_texture(glow::TEXTURE0);

            // smooth the edges into the plain texture
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(ms_fbo));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(fbo));
            gl.blit_framebuffer(0, 0, tw, th, 0, 0, tw, th, glow::COLOR_BUFFER_BIT, glow::NEAREST);

            if read {
                let mut px = vec![0u8; (tw * th * 4) as usize];
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(fbo));
                gl.read_pixels(0, 0, tw, th, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(&mut px));
                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                // GL's rows run bottom to top
                let row = (tw * 4) as usize;
                let mut out = Vec::with_capacity(px.len());
                for y in (0..th as usize).rev() {
                    out.extend_from_slice(&px[y * row..(y + 1) * row]);
                }
                return Ok(out);
            }
            // and lay it into egui's frame
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
            gl.viewport(vx, vy, vw, vh);
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(clip.0, clip.1, clip.2, clip.3);
            gl.enable(glow::BLEND);
            gl.blend_func_separate(glow::ONE, glow::ONE_MINUS_SRC_ALPHA, glow::ONE_MINUS_DST_ALPHA, glow::ONE);
            gl.use_program(Some(self.blit));
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.uniform_1_i32(gl.get_uniform_location(self.blit, "uTex").as_ref(), 0);
            gl.bind_vertex_array(Some(self.blit_vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_vertex_array(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.use_program(None);
            if timing {
                gl.end_query(glow::TIME_ELAPSED);
                self.query_live = true;
            }
        }
        Ok(Vec::new())
    }

    pub fn drop_gl(&mut self, gl: &glow::Context) {
        unsafe {
            for g in self.geos.drain(..) {
                for k in 0..2 {
                    gl.delete_vertex_array(g.vao[k]);
                    gl.delete_buffer(g.inst[k]);
                }
                gl.delete_buffer(g.vbo);
                gl.delete_buffer(g.ibo);
            }
            gl.delete_program(self.lit);
            gl.delete_program(self.depth);
            gl.delete_program(self.blit);
            gl.delete_vertex_array(self.blit_vao);
            for t in std::mem::take(&mut self.targets) {
                Self::delete_target(gl, t);
            }
            if let Some((_, f, t)) = self.shadow.take() {
                gl.delete_framebuffer(f);
                gl.delete_texture(t);
            }
            if let Some(q) = self.query.take() {
                gl.delete_query(q);
            }
        }
    }
}

/// The one renderer for the window, made on first use. `Err` remembers that
/// this GL can't do it, so the 2D birds take over for good.
pub type Shared = Arc<std::sync::Mutex<Option<Result<Renderer, String>>>>;
