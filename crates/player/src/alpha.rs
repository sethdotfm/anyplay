//! The alpha pass: mpv renders a track with alpha as premultiplied RGBA (`background=none`), and
//! this pass draws it as the fill over a backdrop, or as the key.

use glow::HasContext;

/// What shows behind transparent pixels. Colors are linear 0 to 1 code values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Backdrop {
    Color([f32; 3]),
    /// A checkerboard anchored at the bottom left of the target rect. `size` is in pixels.
    Tiles {
        light: [f32; 3],
        dark: [f32; 3],
        size: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Fill(Backdrop),
    /// Alpha as grey: white where opaque, black where transparent.
    Key,
}

/// One pixel of the pass, for tests: `premul` is mpv's output, `at` the pixel from the bottom
/// left of the target rect. The fragment shader computes the same.
pub fn composite(premul: [f32; 4], look: Look, at: [f32; 2]) -> [f32; 3] {
    let [r, g, b, a] = premul;
    let backdrop = match look {
        Look::Key => return [a; 3],
        Look::Fill(Backdrop::Color(c)) => c,
        Look::Fill(Backdrop::Tiles { light, dark, size }) => {
            let t = (at[0] / size).floor() + (at[1] / size).floor();
            if t.rem_euclid(2.0) < 0.5 { light } else { dark }
        }
    };
    [
        r + backdrop[0] * (1.0 - a),
        g + backdrop[1] * (1.0 - a),
        b + backdrop[2] * (1.0 - a),
    ]
}

const VERTEX: &str = "
IN vec2 a_pos;
OUT_V vec2 v_uv;
void main() {
    v_uv = a_pos;
    gl_Position = vec4(a_pos * 2.0 - 1.0, 0.0, 1.0);
}
";

// u_mode: 0 color, 1 tiles, 2 key. mpv's output is premultiplied, so "over" is rgb + bg * (1 - a).
const FRAGMENT: &str = "
uniform sampler2D u_tex;
uniform float u_mode;
uniform vec3 u_light;
uniform vec3 u_dark;
uniform float u_size;
uniform vec2 u_origin;
IN_F vec2 v_uv;
void main() {
    vec4 c = TEX(u_tex, v_uv);
    vec2 t = floor((gl_FragCoord.xy - u_origin) / u_size);
    vec3 bg = (u_mode > 0.5 && mod(t.x + t.y, 2.0) > 0.5) ? u_dark : u_light;
    vec3 rgb = u_mode > 1.5 ? vec3(c.a) : c.rgb + bg * (1.0 - c.a);
    FRAG_COLOR = vec4(rgb, 1.0);
}
";

/// GLSL 1.50 for a 3.2 core context (macOS), 1.20 for an OpenGL 2.1 driver (old Windows PCs).
fn header(modern: bool, vertex: bool) -> &'static str {
    match (modern, vertex) {
        (true, true) => "#version 150\n#define IN in\n#define OUT_V out\n",
        (true, false) => {
            "#version 150\n#define IN_F in\n#define TEX texture\nout vec4 frag_color;\n#define FRAG_COLOR frag_color\n"
        }
        (false, true) => "#version 120\n#define IN attribute\n#define OUT_V varying\n",
        (false, false) => {
            "#version 120\n#define IN_F varying\n#define TEX texture2D\n#define FRAG_COLOR gl_FragColor\n"
        }
    }
}

/// A fragment shader over one quad that fills the viewport. The alpha pass and the view aids
/// draw with it.
pub(crate) struct Quad {
    pub(crate) program: glow::NativeProgram,
    vbo: glow::NativeBuffer,
    /// A core profile draws nothing without a bound vertex array.
    vao: Option<glow::NativeVertexArray>,
}

unsafe fn compile(gl: &glow::Context, kind: u32, src: &str) -> Result<glow::NativeShader, String> {
    // SAFETY: the caller has the context current.
    unsafe {
        let shader = gl.create_shader(kind)?;
        gl.shader_source(shader, src);
        gl.compile_shader(shader);
        if gl.get_shader_compile_status(shader) {
            Ok(shader)
        } else {
            let log = gl.get_shader_info_log(shader);
            gl.delete_shader(shader);
            Err(format!("shader: {log}"))
        }
    }
}

impl Quad {
    /// Compiles the program. The GL context must be current.
    pub(crate) fn new(gl: &glow::Context, fragment: &str) -> Result<Self, String> {
        let v = gl.version();
        let modern = !v.is_embedded && (v.major, v.minor) >= (3, 2);
        // SAFETY: GL calls with the context current, as the caller promises.
        unsafe {
            let vs = compile(
                gl,
                glow::VERTEX_SHADER,
                &format!("{}{VERTEX}", header(modern, true)),
            )?;
            let fs = match compile(
                gl,
                glow::FRAGMENT_SHADER,
                &format!("{}{fragment}", header(modern, false)),
            ) {
                Ok(fs) => fs,
                Err(e) => {
                    gl.delete_shader(vs);
                    return Err(e);
                }
            };
            let program = gl.create_program()?;
            gl.attach_shader(program, vs);
            gl.attach_shader(program, fs);
            gl.bind_attrib_location(program, 0, "a_pos");
            gl.link_program(program);
            gl.detach_shader(program, vs);
            gl.detach_shader(program, fs);
            gl.delete_shader(vs);
            gl.delete_shader(fs);
            if !gl.get_program_link_status(program) {
                let log = gl.get_program_info_log(program);
                gl.delete_program(program);
                return Err(format!("shader link: {log}"));
            }
            let quad: [f32; 8] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            let bytes: Vec<u8> = quad.iter().flat_map(|f| f.to_ne_bytes()).collect();
            let vbo = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &bytes, glow::STATIC_DRAW);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            let vao = if v.major >= 3 {
                Some(gl.create_vertex_array()?)
            } else {
                None
            };
            Ok(Quad { program, vbo, vao })
        }
    }

    /// Binds `tex` to unit 0 and the program, ready for the uniforms. Blending is off.
    ///
    /// # Safety
    /// The context of `new` is current.
    pub(crate) unsafe fn use_on(&self, gl: &glow::Context, tex: glow::NativeTexture, filter: u32) {
        // SAFETY: as the caller promises.
        unsafe {
            gl.disable(glow::BLEND);
            gl.use_program(Some(self.program));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            // Clamp, so the edge does not wrap.
            for (k, v) in [
                (glow::TEXTURE_MIN_FILTER, filter),
                (glow::TEXTURE_MAG_FILTER, filter),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
            }
        }
    }

    /// Draws the quad and leaves no program bound.
    ///
    /// # Safety
    /// As `use_on`, which comes first.
    pub(crate) unsafe fn draw(&self, gl: &glow::Context) {
        // SAFETY: as the caller promises, on objects this pass made.
        unsafe {
            gl.bind_vertex_array(self.vao);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.disable_vertex_attrib_array(0);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    }

    /// Frees the GL objects, with the context current.
    pub(crate) fn free(self, gl: &glow::Context) {
        // SAFETY: as in `draw`.
        unsafe {
            gl.delete_program(self.program);
            gl.delete_buffer(self.vbo);
            if let Some(vao) = self.vao {
                gl.delete_vertex_array(vao);
            }
        }
    }
}

pub struct AlphaPass {
    quad: Quad,
    u_tex: Option<glow::NativeUniformLocation>,
    u_mode: Option<glow::NativeUniformLocation>,
    u_light: Option<glow::NativeUniformLocation>,
    u_dark: Option<glow::NativeUniformLocation>,
    u_size: Option<glow::NativeUniformLocation>,
    u_origin: Option<glow::NativeUniformLocation>,
}

impl AlphaPass {
    /// Compiles the program. The GL context must be current.
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        let quad = Quad::new(gl, FRAGMENT).map_err(|e| format!("alpha pass {e}"))?;
        // SAFETY: GL calls with the context current, as the caller promises.
        let u = |name: &str| unsafe { gl.get_uniform_location(quad.program, name) };
        Ok(AlphaPass {
            u_tex: u("u_tex"),
            u_mode: u("u_mode"),
            u_light: u("u_light"),
            u_dark: u("u_dark"),
            u_size: u("u_size"),
            u_origin: u("u_origin"),
            quad,
        })
    }

    /// Draws `tex` into `dst` (x, y from the bottom, width, height in pixels) of the bound draw
    /// framebuffer. It leaves the program, viewport, blend and texture bindings changed; egui sets
    /// its own again after a paint callback.
    pub fn draw(&self, gl: &glow::Context, tex: glow::NativeTexture, dst: [i32; 4], look: Look) {
        let (mode, light, dark, size) = match look {
            Look::Fill(Backdrop::Color(c)) => (0.0, c, c, 1.0),
            Look::Fill(Backdrop::Tiles { light, dark, size }) => (1.0, light, dark, size.max(1.0)),
            Look::Key => (2.0, [0.0; 3], [0.0; 3], 1.0),
        };
        let [x, y, w, h] = dst;
        // SAFETY: GL calls with the context current, on objects this pass made.
        unsafe {
            gl.viewport(x, y, w, h);
            // Linear for the half-size split view.
            self.quad.use_on(gl, tex, glow::LINEAR);
            gl.uniform_1_i32(self.u_tex.as_ref(), 0);
            gl.uniform_1_f32(self.u_mode.as_ref(), mode);
            gl.uniform_3_f32_slice(self.u_light.as_ref(), &light);
            gl.uniform_3_f32_slice(self.u_dark.as_ref(), &dark);
            gl.uniform_1_f32(self.u_size.as_ref(), size);
            gl.uniform_2_f32(self.u_origin.as_ref(), x as f32, y as f32);
            self.quad.draw(gl);
        }
    }

    /// Frees the GL objects, with the context current.
    pub fn free(self, gl: &glow::Context) {
        self.quad.free(gl);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: Look = Look::Fill(Backdrop::Color([0.0; 3]));
    const WHITE: Look = Look::Fill(Backdrop::Color([1.0; 3]));
    const TILES: Look = Look::Fill(Backdrop::Tiles {
        light: [0.6; 3],
        dark: [0.3; 3],
        size: 16.0,
    });

    #[test]
    fn alpha_pass_fill_is_premultiplied_over() {
        let red = [1.0, 0.0, 0.0, 1.0];
        let clear = [0.0; 4];
        // Half-transparent red, premultiplied: 0.5 red with 0.5 alpha.
        let half = [0.5, 0.0, 0.0, 0.5];
        assert_eq!(composite(red, WHITE, [0.0; 2]), [1.0, 0.0, 0.0]);
        assert_eq!(composite(clear, WHITE, [0.0; 2]), [1.0; 3]);
        assert_eq!(composite(clear, BLACK, [0.0; 2]), [0.0; 3]);
        assert_eq!(composite(half, WHITE, [0.0; 2]), [1.0, 0.5, 0.5]);
        assert_eq!(composite(half, BLACK, [0.0; 2]), [0.5, 0.0, 0.0]);
    }

    #[test]
    fn alpha_pass_key_is_alpha_as_grey() {
        assert_eq!(
            composite([1.0, 0.0, 0.0, 1.0], Look::Key, [0.0; 2]),
            [1.0; 3]
        );
        assert_eq!(composite([0.0; 4], Look::Key, [0.0; 2]), [0.0; 3]);
        assert_eq!(
            composite([0.2, 0.1, 0.0, 0.25], Look::Key, [0.0; 2]),
            [0.25; 3]
        );
    }

    #[test]
    fn alpha_pass_tiles_alternate() {
        let clear = [0.0; 4];
        // Tile (0, 0) is light, its neighbours in x and y are dark, the diagonal is light.
        assert_eq!(composite(clear, TILES, [0.5, 0.5]), [0.6; 3]);
        assert_eq!(composite(clear, TILES, [15.5, 15.5]), [0.6; 3]);
        assert_eq!(composite(clear, TILES, [16.5, 0.5]), [0.3; 3]);
        assert_eq!(composite(clear, TILES, [0.5, 16.5]), [0.3; 3]);
        assert_eq!(composite(clear, TILES, [16.5, 16.5]), [0.6; 3]);
        // An opaque pixel hides the tiles.
        assert_eq!(
            composite([0.0, 1.0, 0.0, 1.0], TILES, [16.5, 0.5]),
            [0.0, 1.0, 0.0]
        );
    }
}
