use std::fs::OpenOptions;
use std::os::fd::OwnedFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use anyhow::{Context, anyhow};
use input::event::device::DeviceEvent;
use input::event::keyboard::{KeyState, KeyboardEvent, KeyboardEventTrait};
use input::event::{Event, EventTrait};
use input::{Libinput, LibinputInterface, SendEventsMode};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::fs::OFlags;
use rustix::io::{Errno, retry_on_intr};

use crate::view::{View, ViewSender};

const KEY_LEFTSHIFT: u32 = 42;
const KEY_RIGHTSHIFT: u32 = 54;
const KEY_LEFTMETA: u32 = 125;
const KEY_RIGHTMETA: u32 = 126;

struct DeviceOpener;

impl LibinputInterface for DeviceOpener {
    fn open_restricted(&mut self, path: &Path, flags: i32) -> Result<OwnedFd, i32> {
        let mode = OFlags::from_bits_retain(flags.cast_unsigned()) & OFlags::RWMODE;
        OpenOptions::new()
            .custom_flags(flags)
            .read(mode != OFlags::WRONLY)
            .write(mode != OFlags::RDONLY)
            .open(path)
            .map(OwnedFd::from)
            .map_err(|error| error.raw_os_error().unwrap_or(Errno::ACCESS.raw_os_error()))
    }

    fn close_restricted(&mut self, fd: OwnedFd) {
        drop(fd);
    }
}

#[derive(Default)]
struct HeldModifiers {
    left_meta: bool,
    right_meta: bool,
    left_shift: bool,
    right_shift: bool,
}

impl HeldModifiers {
    fn update(&mut self, key: u32, pressed: bool) {
        match key {
            KEY_LEFTMETA => self.left_meta = pressed,
            KEY_RIGHTMETA => self.right_meta = pressed,
            KEY_LEFTSHIFT => self.left_shift = pressed,
            KEY_RIGHTSHIFT => self.right_shift = pressed,
            _ => {}
        }
    }

    fn view(&self) -> View {
        match (
            self.left_meta || self.right_meta,
            self.left_shift || self.right_shift,
        ) {
            (false, _) => View::Hidden,
            (true, false) => View::Summary,
            (true, true) => View::Detail,
        }
    }
}

pub fn run() -> anyhow::Result<()> {
    let sender = ViewSender::new().context("create view socket")?;
    let mut input = Libinput::new_with_udev(DeviceOpener);
    input
        .udev_assign_seat("seat0")
        .map_err(|()| anyhow!("assign libinput seat0"))?;

    let mut held = HeldModifiers::default();
    let mut view = View::Hidden;

    loop {
        input.dispatch().context("dispatch libinput")?;
        for event in &mut input {
            match event {
                Event::Device(DeviceEvent::Added(event)) => {
                    let device = event.device();
                    if !device.keyboard_has_key(KEY_LEFTMETA).unwrap_or(false) {
                        let _ = device.config_send_events_set_mode(SendEventsMode::DISABLED);
                    }
                }
                Event::Keyboard(KeyboardEvent::Key(event)) => {
                    held.update(event.key(), event.key_state() == KeyState::Pressed);
                    let next = held.view();
                    if next != view {
                        view = next;
                        if let Err(error) = sender.send(view) {
                            eprintln!("disturbar: send view: {error}");
                        }
                    }
                }
                _ => {}
            }
        }
        retry_on_intr(|| poll(&mut [PollFd::new(&input, PollFlags::IN)], None))
            .context("poll libinput")?;
    }
}

#[cfg(test)]
mod tests {
    use super::{HeldModifiers, KEY_LEFTMETA, KEY_LEFTSHIFT, KEY_RIGHTMETA};
    use crate::view::View;

    #[test]
    fn view_follows_held_modifiers() {
        let mut held = HeldModifiers::default();
        let steps = [
            (KEY_LEFTSHIFT, true, View::Hidden),
            (KEY_LEFTMETA, true, View::Detail),
            (KEY_LEFTSHIFT, false, View::Summary),
            (KEY_RIGHTMETA, true, View::Summary),
            (KEY_LEFTMETA, false, View::Summary),
            (KEY_RIGHTMETA, false, View::Hidden),
        ];
        for (key, pressed, expected) in steps {
            held.update(key, pressed);
            assert_eq!(held.view(), expected);
        }
    }
}
