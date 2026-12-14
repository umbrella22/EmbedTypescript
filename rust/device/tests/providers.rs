use core::{
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
};
use embedts_device::{dispatch, Button, Command, Device, Service};

// A board without a screen, IMU, audio or battery. No HAL or executor needed.
struct Keypad;
impl Device for Keypad {
    const SERVICES: &'static [Service] = &[Service::Button];
    fn button(&self, key: Button) -> Option<bool> {
        Some(key == Button::Left)
    }
    fn tone(&self, _: u16, _: u16) -> Option<bool> {
        panic!("unadvertised service reached hardware")
    }
}
#[test]
fn capability_check_precedes_dispatch() {
    for key in [Button::Primary, Button::Left] {
        let mut cx = Context::from_waker(Waker::noop());
        let Poll::Ready(Some(packet)) = pin!(dispatch(&Keypad, Command::Button(key))).poll(&mut cx)
        else {
            panic!()
        };
        assert_eq!(
            packet.as_slice(),
            u32::from(key == Button::Left).to_le_bytes()
        );
        assert!(matches!(
            pin!(dispatch(&Keypad, Command::Tone { hz: 440, ms: 10 })).poll(&mut cx),
            Poll::Ready(None)
        ));
    }
}
#[test]
fn every_opcode_has_a_stable_shape_and_reserved_args_are_rejected() {
    for (cmd, op, arg, size) in [
        (Command::Touch(u32::MAX), 0, u32::MAX, 32),
        (Command::Motion(0), 1, 0, 96),
        (Command::Button(Button::Right), 2, 3, 4),
        (Command::Tone { hz: 440, ms: 30 }, 3, 0x001e01b8, 4),
        (Command::Feedback, 4, 0, 4),
        (Command::Battery, 5, 0, 20),
    ] {
        assert_eq!(cmd.encode(), (op, arg));
        assert_eq!(Command::decode(op, arg), Some(cmd));
        assert_eq!(cmd.reply_bytes(), size);
    }
    for (op, arg) in [(2, 4), (2, 61), (4, 1), (5, u32::MAX), (6, 0)] {
        assert_eq!(Command::decode(op, arg), None);
    }
}
