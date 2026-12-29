//! The pilot's seat: keyboard, mouse, gamepad, stick, yoke, levers and pedals, and every camera.
//! It writes [`common::Pilot`], [`common::Do`], [`common::Paused`] and [`common::Eye`]. Bindings live in `controls.json`; see [`bindings`].
pub mod bindings;
mod camera;
mod devices;
mod hands;
mod response;
mod view;
pub use bindings::{Action, AxisBinding, Chord, Controls, Learn, Profile, Row, Target, default_profile};
pub use camera::{Cameras, ViewKind};
pub use devices::{Device, DeviceKind, Devices};
pub use hands::Input;
use bevy::prelude::*;
use common::{Frame, Stage};

pub struct PilotSeatPlugin;
impl Plugin for PilotSeatPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(camera::turn).insert_resource(Controls::load()).init_resource::<Devices>().init_resource::<devices::Pressed>().init_resource::<Input>().init_resource::<hands::Hands>().init_resource::<Cameras>().init_non_send::<devices::Reader>()
            .add_systems(OnEnter(Stage::Flying), hands::sit_down)
            .add_systems(Update, (
                (devices::read, bindings::keep, hands::learn, hands::adopt, hands::sense, (hands::fly, hands::ask).run_if(common::replay::flying), camera::steer).chain().in_set(Frame::Input),
                camera::place.in_set(Frame::Camera), hands::away,
            ));
    }
}
