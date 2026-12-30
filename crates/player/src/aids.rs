//! The view aid pass: false color and focus peaking over mpv's picture, into a second texture, so
//! the frame that the scopes read stays the picture. The math is that of `anyplay-scopes`.

use crate::alpha::Quad;
use glow::HasContext;

/// What the pass draws. Colors and levels are 0 to 1 code values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AidLook {
    /// Luma weights of the picture's matrix.
    pub luma: [f32; 3],
    /// False color: from, to (not with) and color of each band. The rest shows as grey.
    pub bands: Option<[(f32, f32, [f32; 3]); 6]>,
    /// Peaking: the luma step that makes an edge, and its color.
    pub peaking: Option<(f32, [f32; 3])>,
}

/// Screen pixels that one source pixel covers, 1 at the least. The long sides are compared, so a
/// turned picture gives the same value.
pub fn source_step(used: (i32, i32), native: (i32, i32), zoom: f32) -> f32 {
    let source = native.0.max(native.1);
    if source <= 0 {
        return 1.0;
    }
    (used.0.max(used.1) as f32 / source as f32 * zoom.max(1.0)).max(1.0)
}

// mpv's output is premultiplied: the levels are those of the straight color.
const FRAGMENT: &str = "
uniform sampler2D u_tex;
uniform vec2 u_tex_size;
uniform vec2 u_used;
uniform vec3 u_luma;
uniform float u_false;
uniform vec2 u_range[6];
uniform vec3 u_band[6];
uniform float u_threshold;
// An upscale spreads an edge, so the neighbors are one source pixel away.
uniform float u_step;
uniform vec3 u_peak;
IN_F vec2 v_uv;
vec4 at(vec2 d) {
    return TEX(u_tex, clamp(gl_FragCoord.xy + d, vec2(0.5), u_used - 0.5) / u_tex_size);
}
vec3 straight(vec4 c) {
    return c.a > 0.0 ? c.rgb / c.a : c.rgb;
}
float level(vec2 d) {
    return dot(straight(at(d)), u_luma);
}
void main() {
    vec4 c = at(vec2(0.0));
    vec3 rgb = straight(c);
    float y = dot(rgb, u_luma);
    if (u_false > 0.5) {
        rgb = vec3(y);
        for (int i = 0; i < 6; i++) {
            if (y >= u_range[i].x && y < u_range[i].y) rgb = u_band[i];
        }
    }
    if (u_threshold > 0.0) {
        float step_ = max(
            max(abs(y - level(vec2(u_step, 0.0))), abs(y - level(vec2(-u_step, 0.0)))),
            max(abs(y - level(vec2(0.0, u_step))), abs(y - level(vec2(0.0, -u_step)))));
        if (step_ > u_threshold) rgb = u_peak;
    }
    FRAG_COLOR = vec4(rgb * c.a, c.a);
}
";

pub struct AidPass {
    quad: Quad,
    u_tex: Option<glow::NativeUniformLocation>,
    u_tex_size: Option<glow::NativeUniformLocation>,
    u_used: Option<glow::NativeUniformLocation>,
    u_luma: Option<glow::NativeUniformLocation>,
    u_false: Option<glow::NativeUniformLocation>,
    u_range: Option<glow::NativeUniformLocation>,
    u_band: Option<glow::NativeUniformLocation>,
    u_threshold: Option<glow::NativeUniformLocation>,
    u_step: Option<glow::NativeUniformLocation>,
    u_peak: Option<glow::NativeUniformLocation>,
}

impl AidPass {
    /// Compiles the program. The GL context must be current.
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        let quad = Quad::new(gl, FRAGMENT).map_err(|e| format!("view aid pass {e}"))?;
        // SAFETY: GL calls with the context current, as the caller promises.
        let u = |name: &str| unsafe { gl.get_uniform_location(quad.program, name) };
        Ok(AidPass {
            u_tex: u("u_tex"),
            u_tex_size: u("u_tex_size"),
            u_used: u("u_used"),
            u_luma: u("u_luma"),
            u_false: u("u_false"),
            u_range: u("u_range"),
            u_band: u("u_band"),
            u_threshold: u("u_threshold"),
            u_step: u("u_step"),
            u_peak: u("u_peak"),
            quad,
        })
    }

    /// Draws the bottom left `used` pixels of `tex`, which is `size` large, at the same place of
    /// the bound draw framebuffer. It leaves state changed, as the alpha pass does.
    pub fn draw(
        &self,
        gl: &glow::Context,
        tex: glow::NativeTexture,
        size: (i32, i32),
        used: (i32, i32),
        look: &AidLook,
        step: f32,
    ) {
        let bands = look.bands.unwrap_or_default();
        let range: Vec<f32> = bands.iter().flat_map(|b| [b.0, b.1]).collect();
        let color: Vec<f32> = bands.iter().flat_map(|b| b.2).collect();
        let (threshold, peak) = look.peaking.unwrap_or((0.0, [0.0; 3]));
        // SAFETY: GL calls with the context current, on objects this pass made.
        unsafe {
            gl.viewport(0, 0, used.0, used.1);
            self.quad.use_on(gl, tex, glow::NEAREST);
            gl.uniform_1_i32(self.u_tex.as_ref(), 0);
            gl.uniform_2_f32(self.u_tex_size.as_ref(), size.0 as f32, size.1 as f32);
            gl.uniform_2_f32(self.u_used.as_ref(), used.0 as f32, used.1 as f32);
            gl.uniform_3_f32_slice(self.u_luma.as_ref(), &look.luma);
            gl.uniform_1_f32(
                self.u_false.as_ref(),
                f32::from(u8::from(look.bands.is_some())),
            );
            gl.uniform_2_f32_slice(self.u_range.as_ref(), &range);
            gl.uniform_3_f32_slice(self.u_band.as_ref(), &color);
            gl.uniform_1_f32(self.u_threshold.as_ref(), threshold);
            gl.uniform_1_f32(self.u_step.as_ref(), step);
            gl.uniform_3_f32_slice(self.u_peak.as_ref(), &peak);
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
    use super::source_step;

    #[test]
    fn source_step_follows_the_upscale_and_the_zoom() {
        assert_eq!(source_step((960, 540), (1920, 1080), 1.0), 1.0);
        assert_eq!(source_step((960, 540), (1920, 1080), 8.0), 4.0);
        assert_eq!(source_step((160, 90), (32, 18), 1.0), 5.0);
        assert_eq!(source_step((90, 160), (32, 18), 1.0), 5.0);
        assert_eq!(source_step((160, 90), (0, 0), 1.0), 1.0);
    }
}
