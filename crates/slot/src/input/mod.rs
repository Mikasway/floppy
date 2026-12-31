mod bind;
mod device;
pub mod evdev;
pub mod gamepad;
#[cfg(feature = "host")]
mod host;
#[cfg(feature = "host")]
mod keys;
mod mask;
#[cfg(feature = "host")]
mod pad;
pub mod pads;
pub mod sticks;
mod table;
pub mod touch;
pub mod trace;

pub(crate) use bind::chord;
pub use bind::{btn_device, device_btn};
pub use device::DeviceInput;
#[cfg(feature = "host")]
pub use host::HostInput;
pub use mask::{buttons_of, Pad};
pub use pads::Pads;
pub use table::Table;
