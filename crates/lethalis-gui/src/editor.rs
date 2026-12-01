// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

use std::time::Instant;

use iced_baseview::animation::Easing;
use iced_baseview::widget::{self, button, canvas, column, row, stack, text};
use iced_baseview::{
    poll_events, window_resized, Alignment, Animation, Background, Color, Element, Fill,
    Subscription, Task, Theme,
};
use lethalis_widgets::{present_label, CableOverlay, FramePacer, KnobScene};

/// What the editor needs from whoever embedded it.
///
/// Methods take `&self` because the nice-plug context is cloned and internally
/// synchronised. A different framework implements the same six calls.
pub trait EditorHost {
    /// User zoom on top of the system scale. `1.5` is 150%.
    fn user_scale_factor(&self) -> f32;
    /// Set the user zoom. Pair this with [`Editor::scale_factor`].
    fn set_user_scale_factor(&self, factor: f32);
    /// Remember the current window size so the next open restores it.
    fn sync_window_size(&self);
    /// Scale reported by the window, before the user zoom.
    fn system_scale_factor(&self) -> f32;
    /// Logical window size, width then height.
    fn logical_size(&self) -> (f32, f32);
    /// Normalised knob parameter, 0–1.
    fn parameter(&self) -> f32;
    /// Write the normalised knob parameter back to the host.
    fn set_parameter(&self, normalized: f32);
}

/// Editor messages. The canvas knob and the header both produce these.
#[derive(Debug, Clone, Copy)]
pub enum Message {
    /// The baseview poll fired. Advances the LFO and the frame pacer.
    Tick,
    /// The window size changed.
    Resized,
    /// Header zoom button.
    Scale(f32),
    /// Pointer went down on the knob.
    KnobPressed,
    /// Pointer moved while the knob is grabbed. The value is 0–1.
    Knob(f32),
    /// Pointer released.
    KnobReleased,
}

/// The spike editor. `H` is the thin host adapter.
pub struct Editor<H: EditorHost> {
    host: H,
    knob: Animation<f32>,
    target: f32,
    lfo: f32,
    dragging: bool,
    pacer: FramePacer,
    last_tick: Option<Instant>,
    started: Instant,
    fps: Option<f32>,
}

impl<H: EditorHost> Editor<H> {
    /// `host` supplies the parameter and the scale. The knob eases with
    /// iced's animation API (200 ms, cubic in-out — the plan's standard token).
    #[must_use]
    pub fn new(host: H) -> Self {
        let target = host.parameter().clamp(0.0, 1.0);
        Self {
            host,
            knob: Animation::new(target)
                .easing(Easing::EaseInOutCubic)
                .quick(),
            target,
            lfo: 0.0,
            dragging: false,
            pacer: FramePacer::at_hz(60.0),
            last_tick: None,
            started: Instant::now(),
            fps: None,
        }
    }

    /// Elm update. Returns no task; redraws come from the message itself.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        let now = Instant::now();
        match message {
            Message::Tick => {
                if self.pacer.on_wake(now) {
                    let dt = self
                        .last_tick
                        .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
                        .unwrap_or(1.0 / 60.0);
                    self.last_tick = Some(now);
                    self.lfo = (self.lfo + dt * 0.22) % 1.0;
                    self.fps = self.pacer.mean_hz();
                    if !self.dragging {
                        let incoming = self.host.parameter().clamp(0.0, 1.0);
                        if (incoming - self.target).abs() > 0.001 {
                            self.target = incoming;
                            self.knob.go_mut(incoming, now);
                        }
                    }
                }
            }
            Message::Resized => self.host.sync_window_size(),
            Message::Scale(scale) => {
                if scale.is_finite() && scale > 0.0 {
                    self.host.set_user_scale_factor(scale);
                }
            }
            Message::KnobPressed => self.dragging = true,
            Message::Knob(value) => {
                self.dragging = true;
                let value = value.clamp(0.0, 1.0);
                self.target = value;
                self.knob.go_mut(value, now);
                self.host.set_parameter(value);
            }
            Message::KnobReleased => self.dragging = false,
        }
        Task::none()
    }

    /// Dark shell, the knob canvas, and the cable shader stacked on top of it.
    #[must_use]
    pub fn view(&self) -> Element<'_, Message> {
        let now = Instant::now();
        let shown = if self.dragging {
            self.target
        } else {
            self.knob.interpolate_with(|value| value, now)
        };
        let age = self.started.elapsed().as_secs_f32();
        let scene = canvas(KnobScene::new(
            shown,
            self.lfo,
            Message::pressed,
            Message::dragged,
            Message::released,
        ))
        .width(Fill)
        .height(Fill);
        let overlay = CableOverlay::new(self.lfo, age, self.dragging)
            .widget()
            .width(Fill)
            .height(Fill);
        let body = stack([scene.into(), overlay.into()])
            .width(Fill)
            .height(Fill);

        let fps = self
            .fps
            .map(|hz| format!("{hz:.0} fps"))
            .unwrap_or_else(|| "— fps".to_owned());
        let zoom = format!("{}%", (self.host.user_scale_factor() * 100.0).round());
        let (win_w, win_h) = self.host.logical_size();
        let screen = format!(
            "{win_w:.0}×{win_h:.0}  ·  screen {:.2}×",
            self.host.system_scale_factor()
        );
        let policy = present_label();

        let header = row![
            column![
                text("LETHALIS").size(20).color(INK),
                text("modulation cables").size(13).color(MUTED),
            ]
            .spacing(2),
            iced_baseview::widget::space().width(Fill),
            text(format!("{fps}  ·  {screen}  ·  {policy}"))
                .size(13)
                .color(MUTED),
            button(text("100%").size(13)).on_press(Message::Scale(1.0)),
            button(text("150%").size(13)).on_press(Message::Scale(1.5)),
            button(text("200%").size(13)).on_press(Message::Scale(2.0)),
            text(zoom).size(13).color(INK),
        ]
        .spacing(10)
        .padding([14, 18])
        .align_y(Alignment::Center);

        widget::container(column![header, body].spacing(0).width(Fill).height(Fill))
            .width(Fill)
            .height(Fill)
            .style(|_| widget::container::Style {
                background: Some(Background::Color(BG)),
                text_color: Some(INK),
                ..widget::container::Style::default()
            })
            .into()
    }

    /// Baseview poll plus a resize subscription. The poll interval is set by
    /// the plugin adapter (1/60 s), which is the frame cap.
    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::batch(vec![
            poll_events().map(|_| Message::Tick),
            window_resized().map(|_| Message::Resized),
        ])
    }

    /// User zoom, applied on top of the system scale.
    #[must_use]
    pub fn scale_factor(&self) -> f32 {
        self.host.user_scale_factor()
    }

    /// Always the dark theme. The canvas paints its own colours on top.
    pub fn theme(&self) -> Option<Theme> {
        Some(Theme::Dark)
    }
}

impl Message {
    fn pressed() -> Self {
        Self::KnobPressed
    }

    fn dragged(value: f32) -> Self {
        Self::Knob(value)
    }

    fn released() -> Self {
        Self::KnobReleased
    }
}

const BG: Color = Color::from_rgb(0.055, 0.060, 0.078);
const INK: Color = Color::from_rgb(0.93, 0.91, 0.87);
const MUTED: Color = Color::from_rgb(0.62, 0.60, 0.56);

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn knob_eases_instead_of_jumping() {
        let start = Instant::now();
        let mut anim = Animation::new(0.0_f32)
            .easing(Easing::EaseInOutCubic)
            .quick();
        anim.go_mut(1.0, start);
        let early = anim.interpolate_with(|value| value, start);
        let mid = anim.interpolate_with(|value| value, start + Duration::from_millis(100));
        let late = anim.interpolate_with(|value| value, start + Duration::from_millis(400));
        assert!(early < 0.05, "{early}");
        assert!((mid - 0.5).abs() < 0.2, "{mid}");
        assert!((late - 1.0).abs() < 0.02, "{late}");
    }
}
