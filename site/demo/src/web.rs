//! The page: starts the demo on the canvas, and keeps the page in step with it.

use crate::demo::Demo;
use crate::transport::DURATION;
use anyplay_ui::action::{Action, Setting};
use anyplay_ui::panels::tabs;
use anyplay_ui::theme::ThemeSetting;
use eframe::egui::{self, Rect, Shape};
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
    /// `data-theme` of the page in the last frame.
    page_theme: Option<egui::Theme>,
    /// What `data` last wrote, so that a frame with no change writes nothing.
    written: std::collections::HashMap<&'static str, String>,
}

fn name(theme: egui::Theme) -> &'static str {
    match theme {
        egui::Theme::Dark => "dark",
        egui::Theme::Light => "light",
    }
}

/// Where this frame shows `text`, from the bottom layer to the top one.
fn places_of(ctx: &egui::Context, text: &str) -> Vec<Rect> {
    fn walk(shape: &Shape, clip: Rect, text: &str, out: &mut Vec<Rect>) {
        match shape {
            Shape::Vec(all) => all.iter().for_each(|s| walk(s, clip, text, out)),
            Shape::Text(t) if t.galley.text() == text => {
                let rect = t.visual_bounding_rect();
                if clip.contains(rect.center()) {
                    out.push(rect);
                }
            }
            _ => {}
        }
    }
    let layers: Vec<_> = ctx.memory(|m| m.layer_ids().collect());
    let mut out = Vec::new();
    ctx.graphics(|g| {
        for list in layers.into_iter().filter_map(|l| g.get(l)) {
            for s in list.all_entries() {
                walk(&s.shape, s.clip_rect, text, &mut out);
            }
        }
    });
    out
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

    /// THEME in the demo and the theme button of the page change each other. The last change wins.
    fn sync_theme(&mut self, ctx: &egui::Context) {
        let Some(root) = self.document.document_element() else {
            return;
        };
        let of_page = match root.get_attribute("data-theme").as_deref() {
            Some("light") => Some(egui::Theme::Light),
            Some("dark") => Some(egui::Theme::Dark),
            _ => None,
        };
        if of_page != self.page_theme {
            self.page_theme = of_page;
            if let Some(theme) = of_page.filter(|t| *t != ctx.theme()) {
                let setting = match theme {
                    egui::Theme::Light => ThemeSetting::Light,
                    egui::Theme::Dark => ThemeSetting::Dark,
                };
                self.demo
                    .act(ctx, Action::SetSetting(Setting::Theme(setting)));
                ctx.request_repaint();
            }
        } else if of_page.or(ctx.system_theme()) != Some(ctx.theme()) {
            let button = self.document.query_selector("[data-theme-button]");
            if let Ok(Some(button)) = button
                && let Ok(button) = button.dyn_into::<HtmlElement>()
            {
                // The button of the docs site also changes its label and keeps the choice.
                button.click();
            } else {
                let _ = root.set_attribute("data-theme", name(ctx.theme()));
            }
            self.page_theme = Some(ctx.theme());
        }
        self.data("theme", name(ctx.theme()).to_owned());
    }

    fn sync_page(&mut self, ctx: &egui::Context) {
        let text = self.demo.notice.unwrap_or_default();
        if self.written.get("notice").map_or("", String::as_str) != text
            && let Some(line) = self.document.get_element_by_id("demo-notice")
        {
            line.set_text_content(Some(text));
            self.written.insert("notice", text.to_owned());
        }
        self.sync_theme(ctx);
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
            ("meters", css(layout.meters)),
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
        // The browser test names a text in `data-find` and presses where it is, so that a new
        // place of a control does not break it.
        let dataset = self.canvas.dataset();
        if let Some(text) = dataset.get("find") {
            let places: Vec<String> = places_of(ctx, &text).into_iter().map(css).collect();
            let _ = dataset.set("found", &places.join(";"));
            dataset.delete("find");
        }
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

std::thread_local! {
    static CONTEXT: std::cell::OnceCell<egui::Context> = const { std::cell::OnceCell::new() };
}

/// Draws a frame, for a change on the page that the demo cannot see while it sleeps.
#[wasm_bindgen]
pub fn wake() {
    CONTEXT.with(|c| {
        if let Some(ctx) = c.get() {
            ctx.request_repaint();
        }
    });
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
                CONTEXT.with(|c| c.set(cc.egui_ctx.clone())).ok();
                Ok(Box::new(Page {
                    demo: Demo::new(&cc.egui_ctx),
                    document,
                    canvas: page_canvas,
                    was_full: false,
                    asked: false,
                    page_theme: None,
                    written: Default::default(),
                }))
            }),
        )
        .await
}
