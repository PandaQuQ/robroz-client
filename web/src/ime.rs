//! Web DOM `<input>` / `<textarea>` soft-keyboard & CJK IME bridge.
//!
//! On `wasm32`, creates a transparent DOM `<input>` (for single-line fields:
//! host, token, search) and `<textarea>` (for the composer) overlaid at the
//! exact bounds of the active iced `text_input`. Focusing inside the
//! `pointerdown` user gesture raises the mobile soft keyboard on iOS Safari
//! and Android Chrome, and native DOM `compositionstart`/`update`/`end` +
//! `input` events drive `crate::ime_state::ImeState`.
//!
//! On native targets, all public functions are lightweight no-ops so
//! `cargo check --all-targets` succeeds on Linux, macOS, and Windows.

use std::fmt;

use iced::Subscription;

use crate::ime_state::{FieldKind, Rect};

/// Events pushed from the DOM IME bridge into iced `App::update`.
#[derive(Clone, PartialEq)]
pub enum ImeBridgeEvent {
    Focused(FieldKind),
    TextChanged {
        field: FieldKind,
        text: String,
        preedit: String,
        composing: bool,
    },
    Submit(FieldKind),
    Blurred(FieldKind),
    ViewportChanged {
        keyboard_inset: f32,
        keyboard_open: bool,
        safe_bottom: f32,
    },
}

impl fmt::Debug for ImeBridgeEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Focused(field) => f.debug_tuple("Focused").field(field).finish(),
            Self::TextChanged {
                field,
                text,
                preedit,
                composing,
            } => {
                let mut s = f.debug_struct("TextChanged");
                s.field("field", field).field("composing", composing);
                if field.is_secret() {
                    s.field("text", &"[REDACTED]")
                        .field("preedit", &"[REDACTED]");
                } else {
                    s.field("text", text).field("preedit", preedit);
                }
                s.finish()
            }
            Self::Submit(field) => f.debug_tuple("Submit").field(field).finish(),
            Self::Blurred(field) => f.debug_tuple("Blurred").field(field).finish(),
            Self::ViewportChanged {
                keyboard_inset,
                keyboard_open,
                safe_bottom,
            } => f
                .debug_struct("ViewportChanged")
                .field("keyboard_inset", keyboard_inset)
                .field("keyboard_open", keyboard_open)
                .field("safe_bottom", safe_bottom)
                .finish(),
        }
    }
}

/// Subscription that initializes the DOM IME bridge on `wasm32` and streams
/// `ImeBridgeEvent`s into iced.
pub fn subscription() -> Subscription<ImeBridgeEvent> {
    #[cfg(target_arch = "wasm32")]
    {
        Subscription::run(wasm_impl::bridge_stream)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Subscription::none()
    }
}

/// Recompute keyboard overlap from the current viewport.
/// Returns (inset, keyboard_open, safe_area_bottom).
pub fn viewport_keyboard(layout_height: f32) -> (f32, bool, f32) {
    #[cfg(target_arch = "wasm32")]
    {
        wasm_impl::viewport_keyboard(layout_height)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = layout_height;
        (0.0, false, 0.0)
    }
}

/// Keep the bridge cached copy of a field text in sync with iced state
/// (for example after sending clears the composer, or loading saved host).
pub fn sync_field_value(field: FieldKind, value: &str) {
    #[cfg(target_arch = "wasm32")]
    wasm_impl::sync_field_value(field, value);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (field, value);
    }
}

/// Update the caret colour used on the transparent DOM overlay when the theme
/// changes (light/dark).
pub fn set_caret_color(css_color: &str) {
    #[cfg(target_arch = "wasm32")]
    wasm_impl::set_caret_color(css_color);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = css_color;
    }
}

/// Hide and blur any active DOM overlay (e.g. on screen navigation).
pub fn hide_overlay() {
    #[cfg(target_arch = "wasm32")]
    wasm_impl::hide_overlay();
}

/// Called by `crate::ime_widget` on every frame with the exact screen bounds
/// of every visible tracked `text_input`.
#[cfg(target_arch = "wasm32")]
pub(crate) fn update_layout_bounds(found: &[(FieldKind, Rect, bool)]) {
    wasm_impl::update_layout_bounds(found);
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(dead_code)]
pub(crate) fn update_layout_bounds(_found: &[(FieldKind, Rect, bool)]) {}

#[cfg(target_arch = "wasm32")]
mod wasm_impl {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use futures::channel::mpsc;
    use futures::Stream;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;
    use web_sys::{
        CompositionEvent, Event, FocusEvent, HtmlElement, HtmlInputElement, HtmlTextAreaElement,
        InputEvent, KeyboardEvent, PointerEvent,
    };

    use super::ImeBridgeEvent;
    use crate::ime_state::{FieldKind, ImeEffect, ImeState, KeyAction, Rect};

    struct DomBridge {
        input: HtmlInputElement,
        textarea: HtmlTextAreaElement,
        state: ImeState,
        bounds: HashMap<FieldKind, Rect>,
        values: HashMap<FieldKind, String>,
        caret_color: String,
        sender: Option<mpsc::UnboundedSender<ImeBridgeEvent>>,
        initialized: bool,
    }

    impl DomBridge {
        fn active_element(&self, field: FieldKind) -> HtmlElement {
            if field.is_multiline() {
                self.textarea.clone().unchecked_into()
            } else {
                self.input.clone().unchecked_into()
            }
        }

        fn inactive_element(&self, field: FieldKind) -> HtmlElement {
            if field.is_multiline() {
                self.input.clone().unchecked_into()
            } else {
                self.textarea.clone().unchecked_into()
            }
        }

        fn current_dom_value(&self, field: FieldKind) -> String {
            if field.is_multiline() {
                self.textarea.value()
            } else {
                self.input.value()
            }
        }

        fn set_dom_value(&self, field: FieldKind, value: &str) {
            if field.is_multiline() {
                self.textarea.set_value(value);
            } else {
                self.input.set_value(value);
            }
        }

        fn emit(&self, ev: ImeBridgeEvent) {
            if let Some(tx) = &self.sender {
                let _ = tx.unbounded_send(ev);
            }
        }

        fn emit_effect(&mut self, effect: ImeEffect) {
            match effect {
                ImeEffect::None => {}
                ImeEffect::UpdateText {
                    field,
                    text,
                    preedit,
                    composing,
                } => {
                    self.values.insert(field, text.clone());
                    self.emit(ImeBridgeEvent::TextChanged {
                        field,
                        text,
                        preedit,
                        composing,
                    });
                }
                ImeEffect::Submit(field) => {
                    self.emit(ImeBridgeEvent::Submit(field));
                }
                ImeEffect::Blur(field) => {
                    self.hide_elements();
                    self.emit(ImeBridgeEvent::Blurred(field));
                }
            }
        }

        fn position_element(&self, el: &HtmlElement, rect: Rect) {
            let style = el.style();
            let _ = style.set_property("left", &format!("{:.1}px", rect.x));
            let _ = style.set_property("top", &format!("{:.1}px", rect.y));
            let _ = style.set_property("width", &format!("{:.1}px", rect.width.max(1.0)));
            let _ = style.set_property("height", &format!("{:.1}px", rect.height.max(1.0)));
            let _ = style.set_property("caret-color", &self.caret_color);
        }

        fn hide_elements(&self) {
            let _ = self.input.style().set_property("display", "none");
            let _ = self.textarea.style().set_property("display", "none");
        }

        fn activate(&mut self, field: FieldKind, rect: Rect) {
            let initial = self.values.get(&field).cloned().unwrap_or_default();
            self.state.focus(field, &initial);

            let other = self.inactive_element(field);
            let _ = other.style().set_property("display", "none");

            if !field.is_multiline() {
                if field.is_secret() {
                    self.input.set_type("password");
                    self.input.set_autocomplete("off");
                } else {
                    self.input.set_type("text");
                    self.input.set_autocomplete("off");
                }
            }
            self.set_dom_value(field, &initial);

            let el = self.active_element(field);
            let _ = el.set_attribute("data-robroz-field", field.attr_name());
            self.position_element(&el, rect);
            let _ = el.style().set_property("display", "block");
            let _ = el.focus();

            let end = initial.encode_utf16().count() as u32;
            if field.is_multiline() {
                let _ = self.textarea.set_selection_range(end, end);
            } else {
                let _ = self.input.set_selection_range(end, end);
            }

            self.emit(ImeBridgeEvent::Focused(field));
        }

        fn is_own_target(&self, target: Option<web_sys::EventTarget>) -> bool {
            let Some(t) = target else {
                return false;
            };
            let input_target: &web_sys::EventTarget = self.input.as_ref();
            let area_target: &web_sys::EventTarget = self.textarea.as_ref();
            t == *input_target || t == *area_target
        }
    }

    thread_local! {
        static BRIDGE: RefCell<Option<DomBridge>> = const { RefCell::new(None) };
        static PENDING_BOUNDS: RefCell<HashMap<FieldKind, Rect>> = RefCell::new(HashMap::new());
        static PENDING_VALUES: RefCell<HashMap<FieldKind, String>> = RefCell::new(HashMap::new());
        static PENDING_CARET: RefCell<String> = RefCell::new(String::from("#b84d1b"));
        static BASELINE_HEIGHT: RefCell<f32> = const { RefCell::new(0.0) };
    }

    pub fn bridge_stream() -> impl Stream<Item = ImeBridgeEvent> {
        let (tx, rx) = mpsc::unbounded();
        ensure_initialized(tx);
        rx
    }

    fn ensure_initialized(tx: mpsc::UnboundedSender<ImeBridgeEvent>) {
        let already = BRIDGE.with(|cell| {
            if let Some(b) = cell.borrow_mut().as_mut() {
                b.sender = Some(tx.clone());
                return b.initialized;
            }
            false
        });
        if already {
            return;
        }

        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(document) = window.document() else {
            return;
        };
        let Some(body) = document.body() else {
            return;
        };

        let Ok(input_el) = document.create_element("input") else {
            return;
        };
        let Ok(input) = input_el.dyn_into::<HtmlInputElement>() else {
            return;
        };
        input.set_class_name("robroz-ime-overlay");
        input.set_type("text");
        input.set_autocomplete("off");
        let _ = input.set_attribute("autocorrect", "off");
        let _ = input.set_attribute("autocapitalize", "off");
        let _ = input.set_attribute("spellcheck", "false");
        let _ = input.set_attribute("data-robroz-ime", "input");

        let Ok(area_el) = document.create_element("textarea") else {
            return;
        };
        let Ok(textarea) = area_el.dyn_into::<HtmlTextAreaElement>() else {
            return;
        };
        textarea.set_class_name("robroz-ime-overlay");
        textarea.set_rows(1);
        let _ = textarea.set_attribute("autocomplete", "off");
        let _ = textarea.set_attribute("autocorrect", "off");
        let _ = textarea.set_attribute("spellcheck", "false");
        let _ = textarea.set_attribute("enterkeyhint", "send");
        let _ = textarea.set_attribute("data-robroz-ime", "textarea");

        let _ = body.append_child(&input);
        let _ = body.append_child(&textarea);

        attach_element_listeners(input.as_ref());
        attach_element_listeners(textarea.as_ref());
        attach_pointer_listener(&document);
        if let Some(h) = window.inner_height().ok().and_then(|v| v.as_f64()) {
            BASELINE_HEIGHT.with(|cell| *cell.borrow_mut() = h as f32);
        }
        attach_viewport_listeners(&window);

        let bounds = PENDING_BOUNDS.with(|c| c.borrow().clone());
        let values = PENDING_VALUES.with(|c| c.borrow().clone());
        let caret_color = PENDING_CARET.with(|c| c.borrow().clone());
        BRIDGE.with(|cell| {
            *cell.borrow_mut() = Some(DomBridge {
                input,
                textarea,
                state: ImeState::new(),
                bounds,
                values,
                caret_color,
                sender: Some(tx),
                initialized: true,
            });
        });
    }

    fn attach_element_listeners(target: &web_sys::EventTarget) {
        for name in ["keyup", "keypress", "paste", "cut", "copy"] {
            let cb = Closure::<dyn FnMut(Event)>::new(|e: Event| {
                e.stop_propagation();
            });
            let _ = target.add_event_listener_with_callback(name, cb.as_ref().unchecked_ref());
            cb.forget();
        }

        let on_comp_start = Closure::<dyn FnMut(CompositionEvent)>::new(|e: CompositionEvent| {
            e.stop_propagation();
            BRIDGE.with(|cell| {
                if let Some(b) = cell.borrow_mut().as_mut() {
                    b.state.on_composition_start();
                }
            });
        });
        let _ = target.add_event_listener_with_callback(
            "compositionstart",
            on_comp_start.as_ref().unchecked_ref(),
        );
        on_comp_start.forget();

        let on_comp_update = Closure::<dyn FnMut(CompositionEvent)>::new(|e: CompositionEvent| {
            e.stop_propagation();
            let data = e.data().unwrap_or_default();
            BRIDGE.with(|cell| {
                if let Some(b) = cell.borrow_mut().as_mut() {
                    if let Some(field) = b.state.active() {
                        let val = b.current_dom_value(field);
                        let eff = b.state.on_composition_update(&data, &val);
                        b.emit_effect(eff);
                    }
                }
            });
        });
        let _ = target.add_event_listener_with_callback(
            "compositionupdate",
            on_comp_update.as_ref().unchecked_ref(),
        );
        on_comp_update.forget();

        let on_comp_end = Closure::<dyn FnMut(CompositionEvent)>::new(|e: CompositionEvent| {
            e.stop_propagation();
            let data = e.data().unwrap_or_default();
            BRIDGE.with(|cell| {
                if let Some(b) = cell.borrow_mut().as_mut() {
                    if let Some(field) = b.state.active() {
                        let val = b.current_dom_value(field);
                        let eff = b.state.on_composition_end(&data, &val);
                        b.emit_effect(eff);
                    }
                }
            });
        });
        let _ = target.add_event_listener_with_callback(
            "compositionend",
            on_comp_end.as_ref().unchecked_ref(),
        );
        on_comp_end.forget();

        let on_input = Closure::<dyn FnMut(InputEvent)>::new(|e: InputEvent| {
            e.stop_propagation();
            let is_comp = e.is_composing();
            BRIDGE.with(|cell| {
                if let Some(b) = cell.borrow_mut().as_mut() {
                    if let Some(field) = b.state.active() {
                        let val = b.current_dom_value(field);
                        let eff = b.state.on_input(&val, is_comp);
                        b.emit_effect(eff);
                    }
                }
            });
        });
        let _ = target.add_event_listener_with_callback("input", on_input.as_ref().unchecked_ref());
        on_input.forget();

        let on_keydown = Closure::<dyn FnMut(KeyboardEvent)>::new(|e: KeyboardEvent| {
            e.stop_propagation();
            let key = e.key();
            let shift = e.shift_key();
            let is_comp = e.is_composing();
            let key_code = e.key_code();
            let action = BRIDGE.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .map(|b| b.state.on_keydown(&key, shift, is_comp, key_code))
                    .unwrap_or(KeyAction::Ignore)
            });
            match action {
                KeyAction::Submit(field) => {
                    e.prevent_default();
                    BRIDGE.with(|cell| {
                        if let Some(b) = cell.borrow_mut().as_mut() {
                            b.emit(ImeBridgeEvent::Submit(field));
                        }
                    });
                }
                KeyAction::AllowNewline | KeyAction::Ignore => {}
            }
        });
        let _ =
            target.add_event_listener_with_callback("keydown", on_keydown.as_ref().unchecked_ref());
        on_keydown.forget();

        let on_blur = Closure::<dyn FnMut(FocusEvent)>::new(|_e: FocusEvent| {
            BRIDGE.with(|cell| {
                if let Some(b) = cell.borrow_mut().as_mut() {
                    let eff = b.state.blur();
                    b.emit_effect(eff);
                }
            });
        });
        let _ = target.add_event_listener_with_callback("blur", on_blur.as_ref().unchecked_ref());
        on_blur.forget();
    }

    fn attach_pointer_listener(document: &web_sys::Document) {
        let on_pointer = Closure::<dyn FnMut(PointerEvent)>::new(|e: PointerEvent| {
            let x = e.client_x() as f32;
            let y = e.client_y() as f32;
            let target = e.target();
            let hit = BRIDGE.with(|cell| {
                let mut guard = cell.borrow_mut();
                let Some(b) = guard.as_mut() else {
                    return false;
                };
                if b.is_own_target(target) {
                    return false;
                }
                let matched = b
                    .bounds
                    .iter()
                    .find(|(_, rect)| rect.contains(x, y))
                    .map(|(field, rect)| (*field, *rect));
                if let Some((field, rect)) = matched {
                    b.activate(field, rect);
                    true
                } else {
                    false
                }
            });
            if hit {
                e.prevent_default();
                e.stop_propagation();
            }
        });
        let _ = document.add_event_listener_with_callback_and_bool(
            "pointerdown",
            on_pointer.as_ref().unchecked_ref(),
            true,
        );
        on_pointer.forget();
    }

    fn safe_area_inset_bottom() -> f32 {
        let Some(window) = web_sys::window() else {
            return 0.0;
        };
        let Some(document) = window.document() else {
            return 0.0;
        };
        let Some(probe) = document.get_element_by_id("robroz-safe-probe") else {
            return 0.0;
        };
        window
            .get_computed_style(&probe)
            .ok()
            .flatten()
            .and_then(|style| style.get_property_value("padding-bottom").ok())
            .and_then(|v| v.trim_end_matches("px").parse::<f32>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(0.0)
    }

    fn keyboard_is_open(inner_height: f32, inset: f32, focused: bool) -> bool {
        if !inner_height.is_finite() || inner_height <= 0.0 {
            return inset > 0.0;
        }
        let shrunk = BASELINE_HEIGHT.with(|cell| {
            let mut baseline = cell.borrow_mut();
            if *baseline <= 0.0 || inner_height > *baseline {
                *baseline = inner_height;
            }
            *baseline - inner_height >= 48.0
        });
        inset > 0.0 || (focused && shrunk)
    }

    fn attach_viewport_listeners(window: &web_sys::Window) {
        let notify = || {
            let Some(win) = web_sys::window() else {
                return;
            };
            let win_h = win
                .inner_height()
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as f32;
            let (vv_h, vv_top) = win
                .visual_viewport()
                .map(|vv| (vv.height() as f32, vv.offset_top() as f32))
                .unwrap_or((win_h, 0.0));
            let inset = ImeState::keyboard_inset(win_h, vv_h, vv_top);
            let safe_bottom = safe_area_inset_bottom();
            let focused = BRIDGE.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .is_some_and(|b| b.state.active().is_some())
            });
            let open = keyboard_is_open(win_h, inset, focused);
            BRIDGE.with(|cell| {
                if let Some(b) = cell.borrow_mut().as_mut() {
                    b.emit(ImeBridgeEvent::ViewportChanged {
                        keyboard_inset: inset,
                        keyboard_open: open,
                        safe_bottom,
                    });
                }
            });
        };

        if let Some(vv) = window.visual_viewport() {
            for ev_name in ["resize", "scroll"] {
                let cb = Closure::<dyn FnMut(Event)>::new(move |_e: Event| {
                    notify();
                });
                let _ = vv.add_event_listener_with_callback(ev_name, cb.as_ref().unchecked_ref());
                cb.forget();
            }
        }
        let win_cb = Closure::<dyn FnMut(Event)>::new(move |_e: Event| {
            notify();
        });
        let _ = window.add_event_listener_with_callback("resize", win_cb.as_ref().unchecked_ref());
        win_cb.forget();
    }

    pub fn viewport_keyboard(layout_height: f32) -> (f32, bool, f32) {
        let Some(win) = web_sys::window() else {
            return (0.0, false, 0.0);
        };
        let win_h = win
            .inner_height()
            .ok()
            .and_then(|v| v.as_f64())
            .map(|v| v as f32)
            .unwrap_or(layout_height);
        let (vv_h, vv_top) = win
            .visual_viewport()
            .map(|vv| (vv.height() as f32, vv.offset_top() as f32))
            .unwrap_or((win_h, 0.0));
        let inset = ImeState::keyboard_inset(win_h, vv_h, vv_top);
        let safe_bottom = safe_area_inset_bottom();
        let focused = BRIDGE.with(|cell| {
            cell.borrow()
                .as_ref()
                .is_some_and(|b| b.state.active().is_some())
        });
        let open = keyboard_is_open(win_h, inset, focused);
        (inset, open, safe_bottom)
    }

    pub fn sync_field_value(field: FieldKind, value: &str) {
        PENDING_VALUES.with(|c| {
            c.borrow_mut().insert(field, value.to_owned());
        });
        BRIDGE.with(|cell| {
            if let Some(b) = cell.borrow_mut().as_mut() {
                b.values.insert(field, value.to_owned());
                if b.state.sync_external(field, value) {
                    b.set_dom_value(field, value);
                }
            }
        });
    }

    pub fn set_caret_color(css_color: &str) {
        PENDING_CARET.with(|c| {
            let mut s = c.borrow_mut();
            s.clear();
            s.push_str(css_color);
        });
        BRIDGE.with(|cell| {
            if let Some(b) = cell.borrow_mut().as_mut() {
                b.caret_color.clear();
                b.caret_color.push_str(css_color);
                if let Some(field) = b.state.active() {
                    let el = b.active_element(field);
                    let _ = el.style().set_property("caret-color", css_color);
                }
            }
        });
    }

    pub fn hide_overlay() {
        BRIDGE.with(|cell| {
            if let Some(b) = cell.borrow_mut().as_mut() {
                if let Some(field) = b.state.active() {
                    let el = b.active_element(field);
                    let _ = el.blur();
                }
                b.hide_elements();
                let eff = b.state.blur();
                b.emit_effect(eff);
            }
        });
    }

    pub fn update_layout_bounds(found: &[(FieldKind, Rect, bool)]) {
        PENDING_BOUNDS.with(|c| {
            let mut m = c.borrow_mut();
            m.clear();
            for (field, rect, _) in found {
                m.insert(*field, rect.with_min_height(44.0));
            }
        });
        BRIDGE.with(|cell| {
            if let Some(b) = cell.borrow_mut().as_mut() {
                b.bounds.clear();
                for (field, rect, _iced_focused) in found {
                    b.bounds.insert(*field, rect.with_min_height(44.0));
                }
                if let Some(active) = b.state.active() {
                    if let Some(&rect) = b.bounds.get(&active) {
                        let el = b.active_element(active);
                        b.position_element(&el, rect);
                    } else {
                        let el = b.active_element(active);
                        let _ = el.blur();
                        b.hide_elements();
                        let eff = b.state.blur();
                        b.emit_effect(eff);
                    }
                }
            }
        });
    }
}
