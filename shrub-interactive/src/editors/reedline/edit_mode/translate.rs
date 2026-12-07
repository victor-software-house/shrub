//! Translation between shrub's key bindings and reedline's events.

mod from_reedline;
mod to_reedline;

pub(super) use from_reedline::{translate_reedline_event_to_action, translate_reedline_keycode};
pub(super) use to_reedline::{
    translate_action_to_reedline_event, translate_key_sequence_to_reedline,
};
