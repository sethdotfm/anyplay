# 067 Keep long menus and long button labels inside the window

## Goal

A menu with many items never runs off the screen, and a button never draws text outside itself.

## Problem

- Long menus (camera, mode and audio lists in the live input bar, the audio output list in settings, the OPEN menu) grow past the window edge with no scroll bar, so the operator cannot reach the last items.
- Long names, such as microphone names, run out of the side of their buttons.

Each panel builds its own menu with an `egui::Area` (`top_bar::open_menu`, `live_bar::list`, `settings::audio_list`).

## Design

- One menu widget, `crates/ui/src/widgets/menu.rs`, used by every menu. It opens below its anchor, or above when there is more room there. Its height is at most the room between the anchor and the window edge less a margin token. When the items do not fit, it scrolls with a visible scroll bar (DESIGN.md scroll bar look) and keeps the selected item in view when it opens.
- Width: at least the anchor's width, at most a new token `MENU_MAX_WIDTH`, and never past the window's right edge.
- Button and menu item labels that do not fit end with an ellipsis ("…"). Hover shows the full text. Device names elide in the middle like the file name in the top bar (`top_bar::middle_elide`), so the distinguishing end stays visible. Move `middle_elide` to a shared place.
- New tokens go to `theme.rs` and `DESIGN.md` together.

## Owns

- `crates/ui/src/widgets/menu.rs` (new), `crates/ui/src/widgets/button.rs`, `crates/ui/src/widgets/mod.rs`
- `crates/ui/src/panels/top_bar.rs`, `crates/ui/src/panels/live_bar.rs`, `crates/ui/src/panels/settings.rs` (switch to the menu widget)
- `crates/ui/src/theme.rs`, `DESIGN.md`, `docs/design/mock.html`

## Depends on

Nothing. If 065 lands first, move its speed menu to this widget too.

## Parallel with

All tickets. Rebase on `settings.rs` after 064 and on `top_bar.rs` after 061.

## Acceptance tests

- `menu_with_40_items_fits_window_and_scrolls`
- `menu_last_item_reachable_by_scroll`
- `menu_opens_above_when_no_room_below`
- `menu_shows_selected_item_on_open`
- `menu_stays_inside_right_edge`
- `button_label_elides_when_too_long`: the drawn galley is no wider than the button's text area.
- `button_long_label_shows_full_text_on_hover`
- `device_name_elides_in_middle`
- `live_bar_menus_use_menu_widget`, `settings_audio_list_uses_menu_widget`, `open_menu_uses_menu_widget`
