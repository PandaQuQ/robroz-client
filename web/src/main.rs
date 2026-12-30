use iced::{window, Size};
use robroz_web::app::App;

fn initial_window_size() -> Size {
    #[cfg(target_arch = "wasm32")]
    {
        let win = web_sys::window();
        let w = win
            .as_ref()
            .and_then(|w| w.inner_width().ok())
            .and_then(|v| v.as_f64())
            .map(|v| v as f32)
            .unwrap_or(1040.0);
        let h = win
            .as_ref()
            .and_then(|w| w.inner_height().ok())
            .and_then(|v| v.as_f64())
            .map(|v| v as f32)
            .unwrap_or(760.0);
        Size::new(w, h)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Size::new(1040.0, 760.0)
    }
}

pub fn main() -> iced::Result {
    #[cfg(target_arch = "wasm32")]
    console_error_panic_hook::set_once();

    iced::application(App::boot, App::update, App::view)
        .title("robroz")
        // Embedded so both Regular (400) and Medium (500) CJK faces are in the
        // font database before the first frame.
        .font(include_bytes!("../fonts/robroz-cjk-sc-subset.otf").as_slice())
        .font(include_bytes!("../fonts/robroz-cjk-sc-medium-subset.otf").as_slice())
        .default_font(robroz_ui::view::regular())
        .subscription(App::subscription)
        .theme(App::theme)
        .window(window::Settings {
            size: initial_window_size(),
            ..window::Settings::default()
        })
        .run()
}
