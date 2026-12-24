//! The page: starts the demo on the canvas, and keeps the page in step with it.

use crate::demo::Demo;
use crate::transport::DURATION;
use anyplay_ui::panels::tabs;
use eframe::egui::{self, Rect};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, js_sys::Promise, spawn_local};
use web_sys::{Document, HtmlCanvasElement, HtmlElement};

/// The smallest size, in points, that the shell lays out. A smaller canvas shows it scaled down.
const SMALLEST: egui::Vec2 = egui::vec2(1280.0, 720.0);

#[wasm_bindgen]
extern "C" {
    /// `web_sys` drops the promise, and then a refusal is an error in the console.
    type FullscreenElement;
    #[wasm_bindgen(method, catch, js_name = requestFullscreen)]
    fn request(this: &FullscreenElement) -> Result<Promise, JsValue>;
}

struct Page {
    demo: Demo,
    document: Document,
    canvas: HtmlCanvasElement,
    /// The browser showed the page in fullscreen in the last frame.
    was_full: bool,
    /// The fullscreen state that the demo had in the last frame, so that each change asks once.
    asked: bool,
    /// What `data` last wrote, so that a frame with no change writes nothing.
    written: std::collections::HashMap<&'static str, String>,
}

impl Page {
    /// Facts on the canvas that the page and the browser test read.
    fn data(&mut self, key: &'static str, value: String) {
        if self.written.get(key) != Some(&value) {
            let _ = self.canvas.dataset().set(key, &value);
            self.written.insert(key, value);
        }
    }

    fn sync_fullscreen(&mut self) {
        let is_full = self.document.fullscreen_element().is_some();
        if self.was_full && !is_full {
            // Escape is a key of the browser here, so the demo sees only its result.
            self.demo.fullscreen = false;
        } else if self.demo.fullscreen && !self.asked {
            // With a refusal the demo still fills its canvas.
            if let Ok(answer) = self.canvas.unchecked_ref::<FullscreenElement>().request() {
                spawn_local(async move {
                    let _ = JsFuture::from(answer).await;
                });
            }
        } else if !self.demo.fullscreen && is_full {
            self.document.exit_fullscreen();
        }
        self.asked = self.demo.fullscreen;
        self.was_full = is_full;
    }

    fn sync_page(&mut self, ctx: &egui::Context) {
        let text = self.demo.notice.unwrap_or_default();
        if self.written.get("notice").map_or("", String::as_str) != text
            && let Some(line) = self.document.get_element_by_id("notice")
        {
            line.set_text_content(Some(text));
            self.written.insert("notice", text.to_owned());
        }
        let theme = match ctx.theme() {
            egui::Theme::Dark => "dark",
            egui::Theme::Light => "light",
        };
        if self.written.get("theme").map(String::as_str) != Some(theme)
            && let Some(root) = self.document.document_element()
            && let Ok(root) = root.dyn_into::<HtmlElement>()
        {
            let _ = root.dataset().set("theme", theme);
            self.written.insert("theme", theme.to_owned());
        }
        // CSS pixels in the canvas.
        let zoom = ctx.zoom_factor();
        let css = |r: Rect| {
            let r = r * zoom;
            format!(
                "{:.1},{:.1},{:.1},{:.1}",
                r.min.x,
                r.min.y,
                r.width(),
                r.height()
            )
        };
        let layout = &self.demo.layout;
        let areas = [
            ("tabs", css(tabs::bar(layout.tabs))),
            ("timeline", css(layout.timeline)),
            ("transport", css(layout.transport)),
            ("alarms", css(layout.alarms)),
            ("picture", css(layout.picture)),
        ];
        for (key, value) in areas {
            self.data(key, value);
        }
        let t = &self.demo.transport;
        let (playing, position) = (t.playing(), t.position());
        self.data("open", self.demo.is_open().to_string());
        self.data("playing", playing.to_string());
        self.data("position", format!("{position:.2}"));
        self.data("duration", DURATION.to_string());
        self.data("tab", format!("{:?}", self.demo.shell.view.tab));
        self.data("ready", "true".into());
    }
}

impl eframe::App for Page {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // The window size without the zoom, so that a new zoom does not change its own input.
        let size = ctx.viewport_rect().size() * ctx.zoom_factor();
        let zoom = (size / SMALLEST).min_elem().clamp(0.25, 1.0);
        if (ctx.zoom_factor() - zoom).abs() > 1e-3 {
            ctx.set_zoom_factor(zoom);
        }
        self.demo.ui(ui);
        self.sync_fullscreen();
        self.sync_page(&ctx);
    }
}

/// Starts the demo on a canvas of the page.
#[wasm_bindgen]
pub async fn start(canvas: HtmlCanvasElement) -> Result<(), JsValue> {
    let document = canvas.owner_document().ok_or("the canvas has no page")?;
    let page_canvas = canvas.clone();
    eframe::WebRunner::new()
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(move |cc| {
                Ok(Box::new(Page {
                    demo: Demo::new(&cc.egui_ctx),
                    document,
                    canvas: page_canvas,
                    was_full: false,
                    asked: false,
                    written: Default::default(),
                }))
            }),
        )
        .await
}
