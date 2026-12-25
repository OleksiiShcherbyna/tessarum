//! The on/off switch of the settings pages: the knob glides across and the track changes colour
//! instead of jumping.
//!
//! A switch has no state of its own in the widget tree, so the position of every knob is kept
//! here, by page and place on the page. The page calls [`begin_page`] before it builds its
//! switches; the app steps the values on each frame while [`active`] says something moves.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use crate::press::button;
use iced::widget::{Space, container};
use iced::{Background, Border, Color, Element, Length, Padding, Theme};

use crate::kit::tk;

const W: f32 = 38.0;
const H: f32 = 22.0;
const KNOB: f32 = 16.0;
const MARGIN: f32 = 3.0;
/// How fast a knob closes the distance, per second.
const RATE: f32 = 22.0;
const EPSILON: f32 = 0.004;

#[derive(Default)]
struct Store {
    page: u8,
    next: usize,
    /// (page, place) to (shown, aimed at).
    values: HashMap<(u8, usize), (f32, f32)>,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    let mut guard = STORE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Store::default))
}

/// Starts numbering the switches of a page, so each keeps its place between redraws.
pub fn begin_page(page: u8) {
    with(|s| {
        s.page = page;
        s.next = 0;
    });
}

/// The shown position (0 off, 1 on) of the next switch, aimed at `on`. A switch met for the
/// first time is already where it should be.
fn shown(on: bool) -> f32 {
    with(|s| {
        let key = (s.page, s.next);
        s.next += 1;
        let target = if on { 1.0 } else { 0.0 };
        let e = s.values.entry(key).or_insert((target, target));
        e.1 = target;
        e.0
    })
}

/// True while a knob is still on its way.
pub fn active() -> bool {
    with(|s| s.values.values().any(|(v, t)| (v - t).abs() > EPSILON))
}

/// Moves every knob on by `dt`.
pub fn step(dt: Duration) {
    let k = 1.0 - (-RATE * dt.as_secs_f32().min(0.1)).exp();
    with(|s| {
        for (v, t) in s.values.values_mut() {
            *v += (*t - *v) * k;
            if (*v - *t).abs() <= EPSILON {
                *v = *t;
            }
        }
    });
}

/// A switch about to get its message.
pub struct Switch {
    on: bool,
    t: f32,
}

pub fn switch(on: bool) -> Switch {
    Switch { on, t: shown(on) }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

impl Switch {
    fn body<'a, M: 'a>(&self) -> Element<'a, M> {
        let t = self.t;
        let knob = container(Space::new().width(KNOB).height(KNOB)).style(move |theme: &Theme| {
            let k = tk(theme);
            container::Style {
                background: Some(Background::Color(mix(k.text_muted, Color::WHITE, t))),
                border: Border {
                    radius: (KNOB / 2.0).into(),
                    ..Border::default()
                },
                ..container::Style::default()
            }
        });
        container(knob)
            .width(W)
            .height(H)
            .padding(Padding {
                top: MARGIN,
                bottom: MARGIN,
                right: 0.0,
                left: MARGIN + t * (W - KNOB - 2.0 * MARGIN),
            })
            .style(move |theme: &Theme| {
                let k = tk(theme);
                container::Style {
                    background: Some(Background::Color(mix(k.surface_4, k.accent, t))),
                    border: Border {
                        radius: (H / 2.0).into(),
                        width: 1.0,
                        color: mix(k.border_strong, Color::TRANSPARENT, t),
                    },
                    ..container::Style::default()
                }
            })
            .into()
    }

    /// Pressing it sends the message for the opposite state.
    pub fn on_toggle<'a, M: Clone + 'a>(self, f: impl Fn(bool) -> M + 'a) -> Element<'a, M> {
        let msg = f(!self.on);
        button(self.body())
            .padding(0)
            .width(Length::Shrink)
            .style(|_, _| iced::widget::button::Style {
                background: None,
                ..iced::widget::button::Style::default()
            })
            .on_press(msg)
            .into()
    }
}

impl<'a, M: 'a> From<Switch> for Element<'a, M> {
    /// Without a message: a switch that only shows.
    fn from(s: Switch) -> Self {
        s.body()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_knob_glides_and_the_clock_stops() {
        begin_page(200);
        let _ = shown(false);
        begin_page(200);
        let before = shown(true);
        assert_eq!(before, 0.0, "it is still where it was");
        assert!(active());
        for _ in 0..120 {
            step(Duration::from_millis(16));
        }
        begin_page(200);
        assert_eq!(shown(true), 1.0);
    }

    #[test]
    fn text_fields_are_the_rounded_ones() {
        let app = include_str!("app.rs");
        for (at, _) in app.match_indices("text_input(") {
            assert!(
                app[..at].ends_with("kit::"),
                "a square text field near byte {at}"
            );
        }
    }

    #[test]
    fn the_settings_use_this_switch_and_no_other() {
        for file in [include_str!("app.rs"), include_str!("settings_ui.rs")] {
            assert!(!file.contains("widget::toggler"), "use switch::switch");
        }
    }
}
