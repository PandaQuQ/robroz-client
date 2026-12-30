//! Pure-logic composition and soft-keyboard state machine for the web DOM
//! `<input>` / `<textarea>` IME bridge.
//!
//! Compiled on every target (native and `wasm32`) with zero `web-sys`
//! dependencies so the full CJK IME transition matrix is unit-tested natively.

use std::fmt;

/// Every text input rendered by `robroz-web`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldKind {
    Host,
    Token,
    Search,
    Composer,
}

impl FieldKind {
    /// Widget ID string shared with iced `text_input(...).id(...)`.
    pub const fn widget_id(self) -> &'static str {
        match self {
            Self::Host => "robroz-host-input",
            Self::Token => "robroz-token-input",
            Self::Search => robroz_ui::view::SEARCH_INPUT,
            Self::Composer => robroz_ui::view::COMPOSER_INPUT,
        }
    }

    /// Map an iced widget ID string back to a tracked field.
    pub fn from_widget_id(id: &str) -> Option<Self> {
        match id {
            "robroz-host-input" => Some(Self::Host),
            "robroz-token-input" => Some(Self::Token),
            s if s == robroz_ui::view::SEARCH_INPUT => Some(Self::Search),
            s if s == robroz_ui::view::COMPOSER_INPUT => Some(Self::Composer),
            _ => None,
        }
    }

    /// Token fields use `type="password"`, `autocomplete="off"`, and must
    /// never appear in logs or `Debug` output.
    pub const fn is_secret(self) -> bool {
        matches!(self, Self::Token)
    }

    /// Composer uses a `<textarea>` so `Shift+Enter` can insert a newline
    /// while plain `Enter` sends.
    pub const fn is_multiline(self) -> bool {
        matches!(self, Self::Composer)
    }

    /// Whether pressing `Enter` outside composition submits this field.
    pub const fn submits_on_enter(self) -> bool {
        matches!(self, Self::Composer | Self::Token)
    }

    /// Stable `data-robroz-field` attribute value (never contains user data).
    pub const fn attr_name(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Token => "token",
            Self::Search => "search",
            Self::Composer => "composer",
        }
    }
}

/// Logical CSS-pixel rectangle of an iced text input.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Expand height to at least `min_h` (centred vertically) so tapping
    /// anywhere inside a padded composer or search capsule hits the input
    /// without widening into adjacent buttons.
    pub fn with_min_height(self, min_h: f32) -> Self {
        if self.height >= min_h {
            return self;
        }
        let dy = (min_h - self.height) * 0.5;
        Self {
            x: self.x,
            y: (self.y - dy).max(0.0),
            width: self.width,
            height: min_h,
        }
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        self.width > 0.0
            && self.height > 0.0
            && px >= self.x
            && px <= self.x + self.width
            && py >= self.y
            && py <= self.y + self.height
    }
}

/// Side effect emitted by `ImeState` toward iced `App::update`.
#[derive(Clone, PartialEq, Eq)]
pub enum ImeEffect {
    None,
    UpdateText {
        field: FieldKind,
        text: String,
        preedit: String,
        composing: bool,
    },
    Submit(FieldKind),
    Blur(FieldKind),
}

impl fmt::Debug for ImeEffect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::None => write!(f, "ImeEffect::None"),
            Self::UpdateText {
                field,
                text,
                preedit,
                composing,
            } => {
                let mut s = f.debug_struct("UpdateText");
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
            Self::Blur(field) => f.debug_tuple("Blur").field(field).finish(),
        }
    }
}

/// Decision for a DOM `keydown` event on the active overlay element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    /// Let the browser / IME process the key normally.
    Ignore,
    /// Allow `Shift+Enter` to insert a newline in a multiline field.
    AllowNewline,
    /// Call `preventDefault()` and submit the field.
    Submit(FieldKind),
}

/// Composition state machine for the active DOM text overlay.
///
/// The DOM `<input>` / `<textarea>` is the source of truth for the field full
/// text value. Tracking the last emitted text ensures that the extra `input`
/// event browsers fire immediately before or after `compositionend` never
/// double-inserts committed CJK text.
#[derive(Default, Clone, PartialEq, Eq)]
pub struct ImeState {
    active: Option<FieldKind>,
    text: String,
    preedit: String,
    composing: bool,
}

impl fmt::Debug for ImeState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let secret = self.active.is_some_and(FieldKind::is_secret);
        let mut s = f.debug_struct("ImeState");
        s.field("active", &self.active)
            .field("composing", &self.composing);
        if secret {
            s.field("text", &"[REDACTED]")
                .field("preedit", &"[REDACTED]");
        } else {
            s.field("text", &self.text).field("preedit", &self.preedit);
        }
        s.finish()
    }
}

impl ImeState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn active(&self) -> Option<FieldKind> {
        self.active
    }

    pub fn is_composing(&self) -> bool {
        self.composing
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn preedit(&self) -> &str {
        &self.preedit
    }

    /// Activate `field` with its current iced text value.
    pub fn focus(&mut self, field: FieldKind, initial_text: &str) {
        self.active = Some(field);
        self.text.clear();
        self.text.push_str(initial_text);
        self.preedit.clear();
        self.composing = false;
    }

    /// Deactivate the active field when the DOM element loses focus.
    pub fn blur(&mut self) -> ImeEffect {
        let Some(field) = self.active.take() else {
            return ImeEffect::None;
        };
        self.composing = false;
        self.preedit.clear();
        ImeEffect::Blur(field)
    }

    /// DOM `compositionstart`.
    pub fn on_composition_start(&mut self) {
        if self.active.is_some() {
            self.composing = true;
            self.preedit.clear();
        }
    }

    /// DOM `compositionupdate`.
    ///
    /// `data` is `CompositionEvent.data` (the active preedit string).
    /// `dom_value` is the full `element.value` including the preedit.
    pub fn on_composition_update(&mut self, data: &str, dom_value: &str) -> ImeEffect {
        let Some(field) = self.active else {
            return ImeEffect::None;
        };
        self.composing = true;
        if self.text == dom_value && self.preedit == data {
            return ImeEffect::None;
        }
        self.text.clear();
        self.text.push_str(dom_value);
        self.preedit.clear();
        self.preedit.push_str(data);
        ImeEffect::UpdateText {
            field,
            text: self.text.clone(),
            preedit: self.preedit.clone(),
            composing: true,
        }
    }

    /// DOM `compositionend`.
    ///
    /// `dom_value` is the full `element.value` after commit (or revert on
    /// cancel). A subsequent `input` event with the same `dom_value` is a
    /// no-op, preventing double insertion.
    pub fn on_composition_end(&mut self, _data: &str, dom_value: &str) -> ImeEffect {
        let Some(field) = self.active else {
            return ImeEffect::None;
        };
        let was_composing = self.composing || !self.preedit.is_empty();
        self.composing = false;
        self.preedit.clear();
        if self.text == dom_value && !was_composing {
            return ImeEffect::None;
        }
        self.text.clear();
        self.text.push_str(dom_value);
        ImeEffect::UpdateText {
            field,
            text: self.text.clone(),
            preedit: String::new(),
            composing: false,
        }
    }

    /// DOM `input`.
    ///
    /// Handles both normal non-IME typing and browsers that emit `input`
    /// during or immediately after composition. Never double-inserts when
    /// `dom_value` matches the state already committed by `compositionend`.
    pub fn on_input(&mut self, dom_value: &str, event_is_composing: bool) -> ImeEffect {
        let Some(field) = self.active else {
            return ImeEffect::None;
        };
        let composing = self.composing || event_is_composing;
        if composing {
            if self.text == dom_value {
                return ImeEffect::None;
            }
            self.text.clear();
            self.text.push_str(dom_value);
            return ImeEffect::UpdateText {
                field,
                text: self.text.clone(),
                preedit: self.preedit.clone(),
                composing: true,
            };
        }
        if self.text == dom_value && self.preedit.is_empty() {
            return ImeEffect::None;
        }
        self.text.clear();
        self.text.push_str(dom_value);
        self.preedit.clear();
        ImeEffect::UpdateText {
            field,
            text: self.text.clone(),
            preedit: String::new(),
            composing: false,
        }
    }

    /// DOM `keydown`.
    ///
    /// `key_code == 229` is the standard IME "Process" key code emitted by
    /// Chromium/WebKit/Android Gboard during composition.
    pub fn on_keydown(
        &self,
        key: &str,
        shift: bool,
        event_is_composing: bool,
        key_code: u32,
    ) -> KeyAction {
        let Some(field) = self.active else {
            return KeyAction::Ignore;
        };
        if self.composing || event_is_composing || key_code == 229 || key == "Process" {
            return KeyAction::Ignore;
        }
        if key == "Enter" {
            if field.is_multiline() && shift {
                return KeyAction::AllowNewline;
            }
            if field.submits_on_enter() {
                return KeyAction::Submit(field);
            }
        }
        KeyAction::Ignore
    }

    /// Reconcile an external iced state update (e.g. clearing the composer
    /// after sending a message). Returns `true` when the DOM element
    /// `.value` should be updated.
    pub fn sync_external(&mut self, field: FieldKind, value: &str) -> bool {
        if self.active != Some(field) || self.composing {
            return false;
        }
        if self.text == value {
            return false;
        }
        self.text.clear();
        self.text.push_str(value);
        self.preedit.clear();
        true
    }

    /// Bottom inset (in CSS px) needed to keep the composer above the mobile
    /// soft keyboard when `visualViewport` shrinks without shrinking the
    /// layout viewport (e.g. iOS Safari).
    ///
    /// Returns `0.0` when the browser already resized the layout viewport
    /// (`window_inner_height == viewport_height`), preventing double padding.
    pub fn keyboard_inset(
        window_inner_height: f32,
        viewport_height: f32,
        viewport_offset_top: f32,
    ) -> f32 {
        if !window_inner_height.is_finite()
            || !viewport_height.is_finite()
            || !viewport_offset_top.is_finite()
            || viewport_height <= 0.0
        {
            return 0.0;
        }
        let raw = window_inner_height - viewport_height - viewport_offset_top.max(0.0);
        if raw >= 48.0 {
            raw.round()
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_typing_updates_text() {
        let mut s = ImeState::new();
        s.focus(FieldKind::Composer, "");
        assert_eq!(
            s.on_input("hello", false),
            ImeEffect::UpdateText {
                field: FieldKind::Composer,
                text: "hello".into(),
                preedit: String::new(),
                composing: false,
            }
        );
        assert_eq!(s.on_input("hello", false), ImeEffect::None);
    }

    #[test]
    fn cjk_composition_does_not_double_insert_on_end_plus_input() {
        let mut s = ImeState::new();
        s.focus(FieldKind::Composer, "hi ");

        s.on_composition_start();
        assert!(s.is_composing());

        assert_eq!(
            s.on_composition_update("ni", "hi ni"),
            ImeEffect::UpdateText {
                field: FieldKind::Composer,
                text: "hi ni".into(),
                preedit: "ni".into(),
                composing: true,
            }
        );
        assert_eq!(s.on_input("hi ni", true), ImeEffect::None);

        assert_eq!(s.on_keydown("Enter", false, true, 13), KeyAction::Ignore);
        assert_eq!(s.on_keydown("Enter", false, false, 229), KeyAction::Ignore);
        assert_eq!(s.on_keydown("Enter", false, false, 13), KeyAction::Ignore);

        assert_eq!(
            s.on_composition_end("你", "hi 你"),
            ImeEffect::UpdateText {
                field: FieldKind::Composer,
                text: "hi 你".into(),
                preedit: String::new(),
                composing: false,
            }
        );
        assert!(!s.is_composing());
        assert_eq!(s.preedit(), "");

        assert_eq!(s.on_input("hi 你", false), ImeEffect::None);
        assert_eq!(s.text(), "hi 你");

        assert_eq!(
            s.on_keydown("Enter", false, false, 13),
            KeyAction::Submit(FieldKind::Composer)
        );
    }

    #[test]
    fn safari_input_before_composition_end_does_not_double_insert() {
        let mut s = ImeState::new();
        s.focus(FieldKind::Composer, "");

        s.on_composition_start();
        let _ = s.on_composition_update("nihao", "nihao");
        assert_eq!(
            s.on_input("你好", true),
            ImeEffect::UpdateText {
                field: FieldKind::Composer,
                text: "你好".into(),
                preedit: "nihao".into(),
                composing: true,
            }
        );
        assert_eq!(
            s.on_composition_end("你好", "你好"),
            ImeEffect::UpdateText {
                field: FieldKind::Composer,
                text: "你好".into(),
                preedit: String::new(),
                composing: false,
            }
        );
        assert_eq!(s.on_input("你好", false), ImeEffect::None);
        assert_eq!(s.text(), "你好");
    }

    #[test]
    fn consecutive_cjk_compositions_accumulate_cleanly() {
        let mut s = ImeState::new();
        s.focus(FieldKind::Composer, "");

        s.on_composition_start();
        let _ = s.on_composition_update("nihao", "nihao");
        let _ = s.on_composition_end("你好", "你好");
        assert_eq!(s.on_input("你好", false), ImeEffect::None);

        s.on_composition_start();
        let _ = s.on_composition_update("shijie", "你好shijie");
        let _ = s.on_composition_end("世界", "你好世界");
        assert_eq!(s.on_input("你好世界", false), ImeEffect::None);
        assert_eq!(s.text(), "你好世界");
    }

    #[test]
    fn cancelled_composition_restores_previous_text() {
        let mut s = ImeState::new();
        s.focus(FieldKind::Composer, "保留");

        s.on_composition_start();
        let _ = s.on_composition_update("ceshi", "保留ceshi");
        assert_eq!(
            s.on_composition_end("", "保留"),
            ImeEffect::UpdateText {
                field: FieldKind::Composer,
                text: "保留".into(),
                preedit: String::new(),
                composing: false,
            }
        );
        assert_eq!(s.text(), "保留");
        assert!(!s.is_composing());
    }

    #[test]
    fn shift_enter_allows_newline_in_composer_only() {
        let mut s = ImeState::new();
        s.focus(FieldKind::Composer, "line 1");
        assert_eq!(
            s.on_keydown("Enter", true, false, 13),
            KeyAction::AllowNewline
        );
        assert_eq!(
            s.on_keydown("Enter", false, false, 13),
            KeyAction::Submit(FieldKind::Composer)
        );

        s.focus(FieldKind::Token, "rbzu_secret");
        assert_eq!(
            s.on_keydown("Enter", false, false, 13),
            KeyAction::Submit(FieldKind::Token)
        );
        assert_eq!(
            s.on_keydown("Enter", true, false, 13),
            KeyAction::Submit(FieldKind::Token)
        );

        s.focus(FieldKind::Search, "Ada");
        assert_eq!(s.on_keydown("Enter", false, false, 13), KeyAction::Ignore);

        s.focus(FieldKind::Host, "https://example.com");
        assert_eq!(s.on_keydown("Enter", false, false, 13), KeyAction::Ignore);
    }

    #[test]
    fn blur_clears_active_and_composition() {
        let mut s = ImeState::new();
        s.focus(FieldKind::Composer, "draft");
        s.on_composition_start();
        assert_eq!(s.blur(), ImeEffect::Blur(FieldKind::Composer));
        assert_eq!(s.active(), None);
        assert!(!s.is_composing());
        assert_eq!(s.blur(), ImeEffect::None);
    }

    #[test]
    fn sync_external_clears_composer_after_send_but_skips_during_composition() {
        let mut s = ImeState::new();
        s.focus(FieldKind::Composer, "你好");
        assert!(s.sync_external(FieldKind::Composer, ""));
        assert_eq!(s.text(), "");
        assert!(!s.sync_external(FieldKind::Composer, ""));

        s.on_composition_start();
        let _ = s.on_composition_update("ni", "ni");
        assert!(!s.sync_external(FieldKind::Composer, ""));
        assert_eq!(s.text(), "ni");
    }

    #[test]
    fn token_debug_output_never_leaks_secret() {
        let mut s = ImeState::new();
        s.focus(FieldKind::Token, "rbzu_super_secret_token");
        let effect = s.on_input("rbzu_super_secret_token_2", false);
        let state_dbg = format!("{s:?}");
        let effect_dbg = format!("{effect:?}");
        assert!(!state_dbg.contains("rbzu_super_secret"));
        assert!(!effect_dbg.contains("rbzu_super_secret"));
        assert!(state_dbg.contains("[REDACTED]"));
        assert!(effect_dbg.contains("[REDACTED]"));
    }

    #[test]
    fn keyboard_inset_handles_ios_and_android_viewports() {
        assert_eq!(ImeState::keyboard_inset(844.0, 520.0, 0.0), 324.0);
        assert_eq!(ImeState::keyboard_inset(844.0, 520.0, 20.0), 304.0);
        assert_eq!(ImeState::keyboard_inset(520.0, 520.0, 0.0), 0.0);
        assert_eq!(ImeState::keyboard_inset(844.0, 820.0, 0.0), 0.0);
    }

    #[test]
    fn rect_hit_testing() {
        let r = Rect::new(16.0, 700.0, 300.0, 44.0);
        assert!(r.contains(16.0, 700.0));
        assert!(r.contains(150.0, 722.0));
        assert!(!r.contains(350.0, 722.0));
        assert!(!r.contains(150.0, 650.0));
    }
}
