use super::{NestingInfo, reset};
use alvr_packets::{PathSegment, PathValuePair};
use eframe::{
    egui::{ComboBox, Layout, TextEdit, Ui},
    emath::Align,
};
use serde_json as json;

#[derive(Clone, Copy)]
enum AudioDeviceKind {
    Output,
    Input,
}

// Detect the "By name" text field of a CustomAudioDeviceConfig:
// audio.game_audio.device (output), audio.microphone.devices.Custom.sink (output) and
// audio.microphone.devices.Custom.source (input).
fn audio_device_kind(path: &[PathSegment]) -> Option<AudioDeviceKind> {
    let names = path
        .iter()
        .filter_map(|segment| match segment {
            PathSegment::Name(name) => Some(name.as_str()),
            PathSegment::Index(_) => None,
        })
        .collect::<Vec<_>>();

    if names.last() != Some(&"NameSubstring") || !names.contains(&"audio") {
        return None;
    }

    if names.contains(&"source") {
        Some(AudioDeviceKind::Input)
    } else if names.contains(&"sink") || names.contains(&"device") {
        Some(AudioDeviceKind::Output)
    } else {
        None
    }
}

struct AudioDevicePicker {
    kind: AudioDeviceKind,
    combobox_id: usize,
    // Enumerated lazily when the list is opened, cleared by the refresh button
    cached_names: Option<Result<Vec<String>, String>>,
}

impl AudioDevicePicker {
    fn device_names(&mut self) -> &Result<Vec<String>, String> {
        self.cached_names.get_or_insert_with(|| {
            match self.kind {
                AudioDeviceKind::Output => alvr_audio::output_device_names(),
                AudioDeviceKind::Input => alvr_audio::input_device_names(),
            }
            .map_err(|e| e.to_string())
        })
    }

    // Returns the name of the device picked by the user, if any
    fn ui(&mut self, ui: &mut Ui, current_name: &str) -> Option<String> {
        let mut picked = None;

        let hover_text = match self.kind {
            AudioDeviceKind::Output => "Pick an output (playback) device from the list",
            AudioDeviceKind::Input => "Pick an input (recording) device from the list",
        };

        ComboBox::from_id_salt(self.combobox_id)
            .selected_text("Pick device…")
            .width(150.)
            .show_ui(ui, |ui| match self.device_names() {
                Ok(names) if names.is_empty() => {
                    ui.label("No devices found");
                }
                Ok(names) => {
                    for name in names {
                        if ui.selectable_label(name == current_name, name).clicked() {
                            picked = Some(name.clone());
                        }
                    }
                }
                Err(e) => {
                    ui.label(format!("Cannot list devices: {e}"));
                }
            })
            .response
            .on_hover_text(hover_text);

        if ui
            .button("⟳")
            .on_hover_text("Refresh device list")
            .clicked()
        {
            self.cached_names = None;
        }

        picked
    }
}

pub struct Control {
    nesting_info: NestingInfo,
    editing_value: Option<String>,
    default: String,
    default_string: String,
    audio_device_picker: Option<AudioDevicePicker>,
}

impl Control {
    pub fn new(nesting_info: NestingInfo, default: String) -> Self {
        let default_string = format!("\"{default}\"");

        let audio_device_picker =
            audio_device_kind(&nesting_info.path).map(|kind| AudioDevicePicker {
                kind,
                combobox_id: alvr_gui_common::get_id(),
                cached_names: None,
            });

        Self {
            nesting_info,
            editing_value: None,
            default,
            default_string,
            audio_device_picker,
        }
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        session_fragment: &mut json::Value,
        allow_inline: bool,
    ) -> Option<PathValuePair> {
        super::grid_flow_inline(ui, allow_inline);

        let json::Value::String(text_mut) = session_fragment else {
            unreachable!()
        };

        let mut request = None;

        fn get_request(nesting_info: &NestingInfo, text: &str) -> Option<PathValuePair> {
            Some(PathValuePair {
                path: nesting_info.path.clone(),
                value: json::Value::String(text.to_owned()),
            })
        }

        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let textbox = if let Some(editing_value_mut) = &mut self.editing_value {
                TextEdit::singleline(editing_value_mut)
            } else {
                TextEdit::singleline(text_mut)
            };

            let response = ui.add(textbox.desired_width(250.));
            if response.lost_focus() {
                if let Some(editing_value_mut) = &mut self.editing_value {
                    request = get_request(&self.nesting_info, editing_value_mut);
                    text_mut.clone_from(editing_value_mut);
                }

                self.editing_value = None;
            }
            if response.gained_focus() {
                self.editing_value = Some(text_mut.clone());
            };

            if let Some(picker) = &mut self.audio_device_picker
                && let Some(name) = picker.ui(ui, text_mut)
            {
                // The full device name is a valid (and unambiguous) name substring
                self.editing_value = None;
                text_mut.clone_from(&name);
                request = get_request(&self.nesting_info, &name);
            }

            if reset::reset_button(ui, *text_mut != self.default, &self.default_string).clicked() {
                request = get_request(&self.nesting_info, &self.default);
            }
        });

        request
    }
}
