//! AnyPlay spike. `spike play FILE [--quit-after S] [--shot PREFIX]` and `spike meter FILE [--chans N]`.
mod mpv;

use eframe::{egui, egui_glow, glow};
use glow::HasContext;
use std::ffi::{c_char, c_void};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Fbo {
    fbo: glow::NativeFramebuffer,
    tex: glow::NativeTexture,
    w: i32,
    h: i32,
}

struct App {
    mpv: Arc<Mutex<mpv::Mpv>>,
    fbo: Arc<Mutex<Option<Fbo>>>,
    start: Instant,
    quit_after: f64,
    shot_prefix: Option<String>,
    shots_done: u32,
    cb_ctx: *mut egui::Context,
}

extern "C" fn on_update(ud: *mut c_void) {
    // render.h: no client API calls here, only wake the UI thread.
    let ctx = unsafe { &*(ud as *const egui::Context) };
    ctx.request_repaint();
}

extern "C" fn get_proc(ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    let f = unsafe { &*(ctx as *const Box<dyn Fn(&std::ffi::CStr) -> *const c_void>) };
    f(unsafe { std::ffi::CStr::from_ptr(name) }) as *mut c_void
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, file: &str, quit_after: f64, shot: Option<String>) -> App {
        let gpa = cc.get_proc_address.clone().expect("glow backend");
        let mut m = mpv::Mpv::create().unwrap();
        for (k, v) in [("vo", "libmpv"), ("ao", "null"), ("hwdec", "auto-safe"), ("keep-open", "yes"), ("terminal", "no")] {
            m.option(k, v).unwrap();
        }
        m.init().unwrap();
        let boxed: Box<Box<dyn Fn(&std::ffi::CStr) -> *const c_void>> = Box::new(Box::new(move |c: &std::ffi::CStr| gpa(c)));
        let gpa_ctx = Box::into_raw(boxed) as *mut c_void; // leaked for process lifetime
        let cb_ctx = Box::into_raw(Box::new(cc.egui_ctx.clone()));
        m.create_render_ctx(get_proc, gpa_ctx, on_update, cb_ctx as *mut c_void).unwrap();
        m.command(&format!("loadfile \"{file}\"")).unwrap();
        App { mpv: Arc::new(Mutex::new(m)), fbo: Arc::new(Mutex::new(None)), start: Instant::now(), quit_after, shot_prefix: shot, shots_done: 0, cb_ctx }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let t = self.start.elapsed().as_secs_f64();
        egui::CentralPanel::default().frame(egui::Frame::NONE).show_inside(ui, |ui| {
            let rect = ui.max_rect();
            let mpv = self.mpv.clone();
            let slot = self.fbo.clone();
            let cb = egui_glow::CallbackFn::new(move |info, painter| {
                let gl = painter.gl();
                let vp = info.viewport_in_pixels();
                let (w, h) = (vp.width_px.max(1), vp.height_px.max(1));
                unsafe {
                    let prev_draw = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING);
                    let prev_read = gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING);
                    let mut s = slot.lock().unwrap();
                    if s.as_ref().map_or(true, |f| f.w != w || f.h != h) {
                        if let Some(f) = s.take() {
                            gl.delete_framebuffer(f.fbo);
                            gl.delete_texture(f.tex);
                        }
                        let tex = gl.create_texture().unwrap();
                        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
                        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
                        let fbo = gl.create_framebuffer().unwrap();
                        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
                        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
                        *s = Some(Fbo { fbo, tex, w, h });
                    }
                    let f = s.as_ref().unwrap();
                    gl.disable(glow::SCISSOR_TEST);
                    mpv.lock().unwrap().render(f.fbo.0.get() as i32, w, h);
                    gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(f.fbo));
                    gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, std::num::NonZeroU32::new(prev_draw as u32).map(glow::NativeFramebuffer));
                    gl.enable(glow::SCISSOR_TEST);
                    gl.blit_framebuffer(0, 0, w, h, vp.left_px, vp.from_bottom_px, vp.left_px + w, vp.from_bottom_px + h, glow::COLOR_BUFFER_BIT, glow::NEAREST);
                    gl.bind_framebuffer(glow::READ_FRAMEBUFFER, std::num::NonZeroU32::new(prev_read as u32).map(glow::NativeFramebuffer));
                }
            });
            ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(cb) });
            let pos = self.mpv.lock().unwrap().prop("time-pos").unwrap_or_default();
            egui::Area::new(egui::Id::new("overlay")).fixed_pos(egui::pos2(12.0, 12.0)).show(&ctx, |ui| {
                ui.label(egui::RichText::new(format!("egui overlay  time-pos={pos}")).size(22.0).color(egui::Color32::YELLOW).background_color(egui::Color32::from_black_alpha(160)));
            });
        });
        if let Some(p) = self.shot_prefix.clone() {
            let due = 3.0 + 3.0 * self.shots_done as f64;
            if self.shots_done < 2 && t > due {
                self.shots_done += 1;
                let n = self.shots_done;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                    let path = format!("{p}{n}.ppm");
                    let mut out = format!("P6\n{} {}\n255\n", img.size()[0], img.size()[1]).into_bytes();
                    for c in img.pixels().iter() { out.extend_from_slice(&[c.r(), c.g(), c.b()]); }
                    std::fs::write(&path, out).unwrap();
                    eprintln!("screenshot written {path}");
                })));
            }
        }
        if t > self.quit_after {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint_after(Duration::from_millis(100)); // time-pos label refresh
    }

    fn on_exit(&mut self, _gl: Option<&glow::Context>) {
        let t = Instant::now();
        self.mpv.lock().unwrap().shutdown();
        unsafe { drop(Box::from_raw(self.cb_ctx)) };
        eprintln!("shutdown (render ctx free + terminate_destroy) took {:?}", t.elapsed());
    }
}

fn arg_val(args: &[String], k: &str) -> Option<String> {
    args.iter().position(|a| a == k).and_then(|i| args.get(i + 1).cloned())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("");
    let file = args.get(2).cloned().unwrap_or_default();
    match mode {
        "play" => {
            let quit: f64 = arg_val(&args, "--quit-after").and_then(|s| s.parse().ok()).unwrap_or(1e9);
            let shot = arg_val(&args, "--shot");
            let opts = eframe::NativeOptions {
                viewport: egui::ViewportBuilder::default().with_inner_size([960.0, 540.0]).with_title("anyplay spike"),
                ..Default::default()
            };
            eframe::run_native("anyplay-spike", opts, Box::new(move |cc| Ok(Box::new(App::new(cc, &file, quit, shot))))).unwrap();
            eprintln!("run_native returned, exiting cleanly");
        }
        "meter" => meter(&file, &args),
        _ => eprintln!("usage: spike play FILE [--quit-after S] [--shot PREFIX] | spike meter FILE [--chans N] [--out PATH]"),
    }
}

struct Tap {
    sock: std::net::UdpSocket,
    buf: String,
}
impl Tap {
    fn new(port: u16) -> Tap {
        let sock = std::net::UdpSocket::bind(("127.0.0.1", port)).unwrap();
        sock.set_nonblocking(true).unwrap();
        Tap { sock, buf: String::new() }
    }
    /// Datagrams are slices of one byte stream (records span packets), so reassemble before parsing.
    fn poll(&mut self) -> Vec<(f64, Vec<(String, f64)>)> {
        let mut b = [0u8; 65536];
        while let Ok(n) = self.sock.recv(&mut b) {
            self.buf.push_str(&String::from_utf8_lossy(&b[..n]));
        }
        let mut recs = vec![];
        while let Some(i) = self.buf[1.min(self.buf.len())..].find("frame:").map(|i| i + 1) {
            let rec: String = self.buf.drain(..i).collect();
            let mut lines = rec.lines();
            let head = lines.next().unwrap_or("");
            let pts: f64 = head.rsplit("pts_time:").next().and_then(|v| v.trim().parse().ok()).unwrap_or(-1.0);
            let kv = lines
                .filter_map(|l| l.split_once('='))
                .map(|(k, v)| (k.to_string(), if v == "-inf" { f64::NEG_INFINITY } else { v.parse().unwrap_or(f64::NAN) }))
                .collect();
            recs.push((pts, kv));
        }
        recs
    }
}

/// Headless libmpv: the lavfi-complex/af strings set via mpv_set_option_string, metadata over UDP, lead vs time-pos.
fn meter(file: &str, args: &[String]) {
    let chans: usize = arg_val(args, "--chans").and_then(|s| s.parse().ok()).unwrap_or(16);
    let ao = arg_val(args, "--ao").unwrap_or("null".into());
    let ins: String = (1..=chans).map(|n| format!("[aid{n}]")).collect();
    // Two escaping levels (filtergraph, then option): each ':' in the URL needs '\\:'.
    let complex = format!(
        "{ins}amerge=inputs={chans}[m];[m]astats=metadata=1:reset=1:measure_perchannel=Peak_level+RMS_level+Flat_factor+Peak_count:measure_overall=none,ametadata=mode=print:file=udp\\\\://127.0.0.1\\\\:9123,ebur128=metadata=1:peak=true,ametadata=mode=print:file=udp\\\\://127.0.0.1\\\\:9124[ao]"
    );
    let mut astats = Tap::new(9123);
    let mut ebu = Tap::new(9124);
    let m = mpv::Mpv::create().unwrap();
    for (k, v) in [("vo", "null"), ("ao", ao.as_str()), ("volume", "0"), ("terminal", "no"), ("lavfi-complex", complex.as_str()), ("af", "lavfi=[pan=stereo|c0=c0|c1=c1]")] {
        m.option(k, v).unwrap();
    }
    m.init().unwrap();
    m.command(&format!("loadfile \"{file}\"")).unwrap();
    let t0 = Instant::now();
    let mut switched = false;
    let (mut leads, mut n_ebu, mut maxerr, mut inf7, mut clip2) = (vec![], 0, 0.0f64, 0, 0);
    let mut ebu_sample = String::new();
    let mut first_rec: Option<Vec<(String, f64)>> = None;
    while t0.elapsed() < Duration::from_secs(8) {
        let ev = m.wait_event(0.02);
        if ev == mpv::EV_SHUTDOWN || ev == mpv::EV_END_FILE { break; }
        let tp: f64 = m.prop("time-pos").and_then(|s| s.parse().ok()).unwrap_or(0.0);
        for (pts, kv) in astats.poll() {
            leads.push((pts - tp) * 1000.0);
            if first_rec.is_none() { first_rec = Some(kv.clone()); }
            if chans == 16 {
                for (k, v) in &kv {
                    let Some(rest) = k.strip_prefix("lavfi.astats.") else { continue };
                    let Some((ch, what)) = rest.split_once('.') else { continue };
                    let ch: usize = ch.parse().unwrap();
                    if what == "Peak_level" {
                        match ch {
                            7 => { if *v == f64::NEG_INFINITY { inf7 += 1 } }
                            2 => { if *v >= -0.001 { clip2 += 1 } }
                            _ => maxerr = maxerr.max((v - (-(ch as f64 + 2.0))).abs()),
                        }
                    }
                }
            }
        }
        for (pts, kv) in ebu.poll() {
            n_ebu += 1;
            if n_ebu == 30 { ebu_sample = format!("pts_time={pts} {:?}", kv.iter().filter(|(k, _)| !k.contains("true_peaks_ch")).collect::<Vec<_>>()); }
        }
        if !switched && t0.elapsed() > Duration::from_secs(3) {
            switched = true;
            m.command("af set lavfi=[pan=stereo|c0=c4|c1=c4]").unwrap();
            println!("switched af at runtime; audio-out-params={}", m.prop("audio-out-params").unwrap_or_default());
        }
    }
    leads.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = leads.len();
    println!("astats records={n} ebur128 records={n_ebu}");
    if n > 0 {
        println!("lead (record pts_time - time-pos at arrival, ms): min={:.0} median={:.0} max={:.0}", leads[0], leads[n / 2], leads[n - 1]);
    }
    println!("max |peak err| over channels (excl 2,7) = {maxerr:.4} dB; ch7 -inf frames={inf7}; ch2 frames at 0 dBFS={clip2}");
    println!("ebur128 sample: {ebu_sample}");
    if let Some(r) = first_rec { println!("first astats record: {} keys, e.g. {:?}", r.len(), &r[..4.min(r.len())]); }
    println!("audio-params={}", m.prop("audio-params").unwrap_or_default());
    println!("audio-out-params={}", m.prop("audio-out-params").unwrap_or_default());
    let mut m = m;
    m.shutdown();
}
