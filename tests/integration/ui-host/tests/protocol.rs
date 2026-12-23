use embedts_device::view_wire::{
    self as wire, Appearance, Change, Kind, Request, Style, WidgetSpec,
};

#[test]
fn legacy_bytes_are_stable_and_extended_mount_rejects_partial_data() {
    let node = |kind, image| WidgetSpec {
        canvas: None,
        appearance: Appearance {
            kind,
            image,
            ..Default::default()
        },
        value: 0,
        position: [0, 0],
        size: [1, 2],
        text: "",
    };
    let plain = wire::encode_mount([node(Kind::Button, &[])].into_iter()).unwrap();
    assert_eq!(
        plain,
        [
            1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 0, 0
        ]
    );
    let mut control = node(Kind::Switch, &[]);
    control.appearance.style = Style {
        color: 0xff112233,
        accent: 0xffaabbcc,
        font: 2,
        radius: 10,
    };
    control.value = 1;
    let image = node(Kind::Image, &[2, 1, 0, 0, 255, 255]);
    let mount = wire::encode_mount([control, image].into_iter()).unwrap();
    for n in 0..mount.len() {
        assert!(Request::decode(&mount[..n]).is_err());
    }
    let Request::Mount(specs) = Request::decode(&mount).unwrap() else {
        panic!()
    };
    assert_eq!(specs[0].appearance.style.accent, 0xffaabbcc);
    assert_eq!(specs[0].value, 1);
    assert_eq!(specs[1].appearance.image, &[2, 1, 0, 0, 255, 255]);
    for (offset, v) in [(2, 127), (6, 1), (11, 4), (13, 2), (33, 0), (34, 33)] {
        let mut bad = mount.clone();
        bad[offset] = v;
        assert!(Request::decode(&bad).is_err(), "offset {offset}");
    }
    let data = [32u8; 2050];
    assert!(wire::encode_mount((0..8).map(|_| node(Kind::Image, &data))).is_err());
    assert!(Request::decode(&[wire::POLL_VALUES, 0]).is_err());
}

#[test]
fn upper_half_indices_are_unique_and_bounded() {
    let change = |index| Change {
        canvas: None,
        index,
        value: Some(71),
        text: None,
        position: None,
        size: None,
    };
    for (ids, ok) in [([0, 31], true), ([31, 31], false), ([0, 32], false)] {
        let bytes = wire::encode_render(ids.map(change)).unwrap().unwrap();
        assert_eq!(Request::decode(&bytes).is_ok(), ok);
    }
}

#[test]
fn embedded_display_lists_are_bounded_and_self_delimiting() {
    use std::rc::Rc;
    let rect = wire::Rect {
        x: -1,
        y: 2,
        width: 3,
        height: 4,
        rgb565: 0xf800,
    };
    let list = |n| {
        Rc::new(wire::Canvas {
            clear: 0x1234,
            rects: vec![rect; n],
        })
    };
    let mount = |n| {
        wire::encode_mount(
            [WidgetSpec {
                appearance: Appearance {
                    kind: Kind::Canvas,
                    ..Default::default()
                },
                position: [1, 2],
                size: [32, 32],
                text: "",
                value: 0,
                canvas: Some(list(n)),
            }]
            .into_iter(),
        )
    };
    let render = |n| {
        wire::encode_render([Change {
            index: 0,
            position: None,
            size: None,
            value: None,
            text: None,
            canvas: Some(list(n)),
        }])
    };
    assert_eq!(
        render(1).unwrap().unwrap(),
        [
            2, 1, 0, 16, 1, 0x34, 0x12, 255, 255, 2, 0, 3, 0, 4, 0, 0, 248
        ]
    );
    assert!(mount(33).is_err() && render(33).is_err());
    let empty = |index| Change {
        index,
        position: None,
        size: None,
        value: None,
        text: None,
        canvas: None,
    };
    assert_eq!(wire::encode_render([empty(0)]).unwrap(), None);
    let packet = wire::encode_render([
        empty(0),
        Change {
            text: Some("23"),
            ..empty(1)
        },
        Change {
            position: Some([-1, 2]),
            size: Some([32, 64]),
            canvas: Some(list(2)),
            ..empty(2)
        },
        Change {
            canvas: Some(list(32)),
            ..empty(3)
        },
    ])
    .unwrap()
    .unwrap();
    assert_eq!(&packet[..8], &[2, 3, 1, 4, 2, 0, b'2', b'3']);
    let Request::Render(changes) = Request::decode(&packet).unwrap() else {
        panic!()
    };
    assert_eq!(changes[1].position, Some([-1, 2]));
    assert_eq!(changes[1].size, Some([32, 64]));
    assert_eq!(changes[1].canvas, Some(list(2)));
    assert_eq!(changes[2].canvas, Some(list(32)));
    assert_eq!(wire::encode_render(changes).unwrap().unwrap(), packet);
    let oversized = "a".repeat(wire::REQUEST_BYTES_MAX);
    for n in [2, 33] {
        assert_eq!(
            wire::encode_render([Change {
                text: Some(&oversized),
                canvas: Some(list(n)),
                ..empty(0)
            }]),
            Err("view request exceeds its byte limit")
        );
    }
    for n in [0, 1, 2, 32] {
        for (mut packet, offset) in [(mount(n).unwrap(), 3), (render(n).unwrap().unwrap(), 4)] {
            let list_on_host = match Request::decode(&packet).unwrap() {
                Request::Mount(mut v) => v.pop().unwrap().canvas,
                Request::Render(mut v) => v.pop().unwrap().canvas,
                _ => unreachable!(),
            };
            for len in 0..packet.len() {
                assert!(Request::decode(&packet[..len]).is_err());
            }
            packet[offset] = 33;
            assert!(Request::decode(&packet).is_err());
            packet.fill(0);
            assert_eq!(list_on_host.unwrap(), list(n));
        }
    }
}
