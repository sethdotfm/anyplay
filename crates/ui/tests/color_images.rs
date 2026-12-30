//! Images of the COLOR tab and the COLOR cell, drawn without a window into `target/ui-images`.

mod common;
#[path = "common/raster.rs"]
mod raster;

use anyplay_ui::model::*;
use anyplay_ui::panels::{fact_strip, tabs};
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Pos2, Rect, vec2};
use raster::Image;

/// The narrowest right column.
const TAB: [f32; 2] = [theme::RIGHT_COLUMN_MIN_WIDTH, 620.0];
const SCALE: f32 = 2.0;

fn tag(tag: ColorTag, value: &str) -> ColorTagRow {
    let choices: &[&str] = match tag {
        ColorTag::Primaries => &["BT.709", "BT.2020", "DISPLAY P3", "DCI-P3"],
        ColorTag::Transfer => &["BT.709", "PQ (SMPTE ST 2084)", "HLG (ARIB STD-B67)"],
        ColorTag::Matrix => &["BT.709", "BT.601", "BT.2020 NC", "YCGCO"],
        ColorTag::Range => &["LIMITED", "FULL"],
    };
    ColorTagRow {
        in_use: Some(value.into()),
        choices: choices.iter().map(|c| (*c).to_owned()).collect(),
        ..ColorTagRow::new(tag, Field::Header(value.into()))
    }
}

fn file(cell_tag: Option<&str>) -> ViewModel {
    let mut vm = testing::normal_file();
    let row = |n, v: &str| Row::new(n, Field::Header(v.into()));
    vm.tabs.color = ColorTab {
        tags: vec![
            tag(ColorTag::Primaries, "BT.709"),
            tag(ColorTag::Transfer, "BT.709"),
            tag(ColorTag::Matrix, "BT.709"),
            tag(ColorTag::Range, "LIMITED"),
        ],
        rows: vec![
            row(labels::PIXEL_FORMAT, "yuv420p"),
            row(labels::BIT_DEPTH, "8 bit"),
            row(labels::CHROMA_SUBSAMPLING, "4:2:0"),
        ],
        ..ColorTab::default()
    };
    vm.fact_strip.cells.retain(|c| c.id != FactId::Color);
    vm.fact_strip.cells.push(FactCell {
        id: FactId::Color,
        value: FactValue::Text("BT.709 LIMITED SDR".into()),
        tags: cell_tag.map(FactTag::new).into_iter().collect(),
    });
    vm
}

fn conflict() -> ViewModel {
    let mut vm = file(Some(labels::CONFLICT));
    let t = &mut vm.tabs.color.tags;
    t[0].conflict = Some(("BT.2020".into(), "BT.709".into()));
    t[1].conflict = Some(("PQ (SMPTE ST 2084)".into(), "BT.709".into()));
    t[2].conflict = Some(("BT.2020 NC".into(), "BT.709".into()));
    vm
}

fn overridden() -> ViewModel {
    let mut vm = file(Some(labels::OVERRIDE));
    let t = &mut vm.tabs.color.tags;
    t[2].in_use = Some("BT.601".into());
    t[2].chosen = Some(1);
    t[3].in_use = Some("FULL".into());
    t[3].chosen = Some(1);
    vm.fact_strip.cells.last_mut().unwrap().value = FactValue::Text("BT.709 FULL SDR".into());
    vm
}

fn tab_image(vm: ViewModel, menu: Option<ColorTag>, name: &str) -> Image {
    let area = Rect::from_min_size(Pos2::ZERO, TAB.into());
    let mut h = harness_at(
        vm,
        TAB,
        SCALE,
        |_| Rect::from_min_size(Pos2::ZERO, TAB.into()),
        tabs::show,
    );
    h.state_mut().view.tab = Tab::Color;
    h.state_mut().view.color_menu = menu;
    h.run();
    let image = raster::draw(&h, area, SCALE);
    image.save(name);
    image
}

fn strip_image(vm: ViewModel, name: &str) -> Image {
    let mut h = harness_at(
        vm,
        [1280.0, 720.0],
        SCALE,
        |r| r.fact_strip,
        fact_strip::show,
    );
    h.run();
    let strip =
        anyplay_ui::shell::Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0)))
            .fact_strip;
    let image = raster::draw(&h, strip, SCALE);
    image.save(name);
    image
}

#[test]
fn color_tab_images() {
    let auto = tab_image(file(None), None, "color-auto");
    let caution = tab_image(conflict(), None, "color-caution");
    let over = tab_image(overridden(), None, "color-override");
    tab_image(file(None), Some(ColorTag::Matrix), "color-menu");
    // Dark cockpit: the normal state has no caution color, and the other two have it.
    assert!(auto.has(theme::TEXT_MUTED) || auto.has(theme::TEXT));
    assert!(!auto.has(theme::STATUS_WARN));
    assert!(caution.has(theme::STATUS_WARN));
    assert!(over.has(theme::STATUS_WARN));

    let auto = strip_image(file(None), "strip-auto");
    let caution = strip_image(conflict(), "strip-caution");
    let over = strip_image(overridden(), "strip-override");
    assert!(!auto.has(theme::STATUS_WARN));
    assert!(caution.has(theme::STATUS_WARN));
    assert!(over.has(theme::STATUS_WARN));
}
