use ironrdp_core::WriteBuf;
use ironrdp_pdu::input::fast_path::{FastPathInputEvent, KeyboardFlags};
use ironrdp_pdu::input::mouse::PointerFlags;
use ironrdp_pdu::input::{InputEvent, InputEventPdu, MousePdu, ScanCodePdu, scan_code};
use ironrdp_pdu::rdp::capability_sets::InputFlags;
use ironrdp_pdu::rdp::headers::ShareDataPdu;
use ironrdp_session::{ActiveStage, SessionResult, encode_fastpath_input};

use crate::Handle;

pub(super) enum Input {
    Key {
        scancode: u8,
        extended: bool,
        down: bool,
    },
    Mouse(MousePdu),
}

impl Handle {
    fn send(&self, input: Input) {
        // UI calls never block. If the server stops draining a full queue,
        // tear down rather than lose key-up events and leave modifiers stuck.
        if self.input.try_send(input).is_err() {
            self.disconnect();
        }
    }

    pub fn key(&self, scancode: u8, extended: bool, down: bool) {
        self.send(Input::Key {
            scancode,
            extended,
            down,
        });
    }

    fn mouse(&self, flags: PointerFlags, x: u16, y: u16, delta: i16) {
        self.send(Input::Mouse(MousePdu {
            flags,
            x_position: x,
            y_position: y,
            number_of_wheel_rotation_units: delta,
        }));
    }

    pub fn mouse_move(&self, x: u16, y: u16) {
        self.mouse(PointerFlags::MOVE, x, y, 0);
    }

    /// Button numbers are left (0), right (1) and middle (2).
    pub fn mouse_button(&self, button: u8, down: bool, x: u16, y: u16) {
        let mut flags = match button {
            0 => PointerFlags::LEFT_BUTTON,
            1 => PointerFlags::RIGHT_BUTTON,
            2 => PointerFlags::MIDDLE_BUTTON_OR_WHEEL,
            _ => return,
        };
        flags.set(PointerFlags::DOWN, down);
        self.mouse(flags, x, y, 0);
    }

    /// Positive deltas scroll up. One notch is 120 units.
    pub fn wheel(&self, mut delta: i16, x: u16, y: u16) {
        while delta != 0 {
            let step = delta.clamp(-240, 240);
            self.mouse(PointerFlags::VERTICAL_WHEEL, x, y, step);
            delta -= step;
        }
    }
}

impl Input {
    fn fast(self) -> FastPathInputEvent {
        match self {
            Self::Key {
                scancode,
                extended,
                down,
            } => {
                let mut flags = KeyboardFlags::empty();
                flags.set(KeyboardFlags::RELEASE, !down);
                flags.set(KeyboardFlags::EXTENDED, extended);
                FastPathInputEvent::KeyboardEvent(flags, scancode)
            }
            Self::Mouse(mouse) => FastPathInputEvent::MouseEvent(mouse),
        }
    }

    fn slow(self) -> InputEvent {
        match self {
            Self::Key {
                scancode,
                extended,
                down,
            } => {
                let mut flags = scan_code::KeyboardFlags::empty();
                flags.set(scan_code::KeyboardFlags::RELEASE, !down);
                flags.set(scan_code::KeyboardFlags::EXTENDED, extended);
                InputEvent::ScanCode(ScanCodePdu {
                    flags,
                    key_code: scancode.into(),
                })
            }
            Self::Mouse(mouse) => InputEvent::Mouse(mouse),
        }
    }
}

pub(super) fn encode(
    stage: &ActiveStage,
    flags: InputFlags,
    batch: &mut Vec<Input>,
) -> SessionResult<Vec<Vec<u8>>> {
    if flags.intersects(InputFlags::FASTPATH_INPUT | InputFlags::FASTPATH_INPUT_2) {
        let events: Vec<_> = batch.drain(..).map(Input::fast).collect();
        encode_fastpath_input(&events)
    } else {
        let events = InputEventPdu(batch.drain(..).map(Input::slow).collect());
        let mut buf = WriteBuf::new();
        stage.encode_static(&mut buf, ShareDataPdu::Input(events))?;
        Ok(vec![buf.into_inner()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tokio::sync::{Notify, mpsc};

    #[test]
    fn extended_key_up_is_preserved_in_both_protocols() {
        let release = || Input::Key {
            scancode: 0x53,
            extended: true,
            down: false,
        };
        assert_eq!(
            release().fast(),
            FastPathInputEvent::KeyboardEvent(
                KeyboardFlags::EXTENDED | KeyboardFlags::RELEASE,
                0x53
            )
        );
        assert_eq!(
            release().slow(),
            InputEvent::ScanCode(ScanCodePdu {
                flags: scan_code::KeyboardFlags::EXTENDED | scan_code::KeyboardFlags::RELEASE,
                key_code: 0x53,
            })
        );
    }

    #[test]
    fn pointer_and_wheel_events_fit_the_wire_format() {
        let (input, mut rx) = mpsc::channel(8);
        let handle = Handle {
            input,
            stop: Arc::new(Notify::new()),
        };
        handle.mouse_button(1, true, 10, 20);
        handle.wheel(-600, 10, 20);
        let mut mouse = || match rx.try_recv().unwrap() {
            Input::Mouse(mouse) => mouse,
            _ => panic!("expected pointer input"),
        };
        let right = mouse();
        assert_eq!(right.flags, PointerFlags::DOWN | PointerFlags::RIGHT_BUTTON);
        assert_eq!((right.x_position, right.y_position), (10, 20));
        for delta in [-240, -240, -120] {
            let event = mouse();
            assert_eq!(event.number_of_wheel_rotation_units, delta);
            ironrdp_core::encode_vec(&event).unwrap();
        }
    }
}
