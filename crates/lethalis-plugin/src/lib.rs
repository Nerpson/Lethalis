// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! Thin nice-plug shell around [`lethalis_gui::Editor`].
//!
//! This is the only crate in the spike that names nice-plug. The editor itself
//! depends on [`lethalis_gui::EditorHost`], so the framework choice (ADR-0002)
//! can change without rewriting the knob or the cable shader.
//!
//! The CLAP id and the VST3 class id here are spike identifiers. They are not
//! the permanent product ids from ADR-0003.

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;

use lethalis_gui::{Editor, EditorHost};
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_iced::{
    application, create_iced_editor, IcedEditor, IcedEditorState, IcedNiceContext, IcedNiceSettings,
};

const INITIAL_SIZE: LogicalSize<f32> = LogicalSize::new(1080.0, 680.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(760.0, 480.0);

/// One normalised parameter so the knob is a real host parameter.
#[derive(Params)]
pub struct SpikeParams {
    /// Knob position, 0–1.
    #[id = "position"]
    pub position: FloatParam,
}

impl Default for SpikeParams {
    fn default() -> Self {
        Self {
            position: FloatParam::new("Position", 0.42, FloatRange::Linear { min: 0.0, max: 1.0 }),
        }
    }
}

/// Passthrough plugin whose only job is to open the iced editor.
pub struct GuiSpike {
    params: Arc<SpikeParams>,
    editor_state: Arc<IcedEditorState>,
    notifier: nice_plug_iced::iced::PollSubNotifier,
}

impl Default for GuiSpike {
    fn default() -> Self {
        Self {
            params: Arc::new(SpikeParams::default()),
            editor_state: IcedEditorState::from_size(INITIAL_SIZE, 1.0),
            notifier: nice_plug_iced::iced::PollSubNotifier::new(),
        }
    }
}

/// nice-plug side of [`EditorHost`].
struct NiceHost {
    ctx: IcedNiceContext,
    params: Arc<SpikeParams>,
}

impl EditorHost for NiceHost {
    fn user_scale_factor(&self) -> f32 {
        self.ctx.user_scale_factor()
    }

    fn set_user_scale_factor(&self, factor: f32) {
        self.ctx.set_user_scale_factor(factor);
    }

    fn sync_window_size(&self) {
        self.ctx.sync_window_size();
    }

    fn system_scale_factor(&self) -> f32 {
        self.ctx.window_size().scale_factor as f32
    }

    fn logical_size(&self) -> (f32, f32) {
        let size = self.ctx.window_size();
        (size.logical.width as f32, size.logical.height as f32)
    }

    fn parameter(&self) -> f32 {
        self.params.position.modulated_normalized_value()
    }

    fn set_parameter(&self, normalized: f32) {
        let setter = self.ctx.nice_context.param_setter();
        setter.begin_set_parameter(&self.params.position);
        setter.set_parameter_normalized(&self.params.position, normalized);
        setter.end_set_parameter(&self.params.position);
    }
}

impl Plugin for GuiSpike {
    const NAME: &'static str = "Lethalis";
    const VENDOR: &'static str = "Nerpson";
    const URL: &'static str = "https://gitlab.com/Nerpson/lethalis";
    const EMAIL: &'static str = "spike@example.com";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    type Editor = IcedEditor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        let params = Arc::clone(&self.params);
        let resize = ResizeHint::resizable().with_min_logical_size(MIN_SIZE);
        create_iced_editor(
            Arc::clone(&self.editor_state),
            (),
            self.notifier.clone(),
            IcedNiceSettings::new()
                .with_tile("Lethalis")
                .with_resize_hint(resize)
                .with_poll_interval(Duration::from_secs_f64(1.0 / 60.0)),
            move |persistent, ctx| {
                let params = Arc::clone(&params);
                Ok(application(
                    persistent,
                    ctx,
                    move |_persistent, ctx| {
                        Editor::new(NiceHost {
                            ctx,
                            params: Arc::clone(&params),
                        })
                    },
                    Editor::update,
                    Editor::view,
                )
                .theme(Editor::theme)
                .scale_factor(Editor::scale_factor)
                .subscription(Editor::subscription)
                .title("Lethalis")
                .antialiasing(true)
                .run())
            },
        )
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        // The spike does not synthesise. Leaving the buffer untouched keeps
        // the audio thread allocation-free. Notifying the editor is an atomic
        // store; the GUI poll interval (1/60 s) is what actually redraws, so
        // a faster audio callback cannot exceed the frame cap.
        let _ = buffer;
        if self.editor_state.is_open() {
            self.notifier.notify();
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for GuiSpike {
    const CLAP_ID: &'static str = "com.nerpson.lethalis.gui-spike";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("GUI spike: iced cables that fade at the cursor");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::Instrument, ClapFeature::Stereo];
}

impl Vst3Plugin for GuiSpike {
    const VST3_CLASS_ID: [u8; 16] = *b"LethalisGuiSpk01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Synth];
}

nice_export_clap!(GuiSpike);
nice_export_vst3!(GuiSpike);
