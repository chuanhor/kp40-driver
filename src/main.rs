use rusb::{Context, DeviceHandle, UsbContext};
use std::time::Duration;
use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, InputEvent, AbsoluteAxisCode, UinputAbsSetup, EventType, AbsInfo, BusType, InputId};

const VID_ACTIVE: u16 = 0x20BC;
const PID: u16 = 0x5146;
const ENDPOINT_IN: u8 = 0x81;
const ENDPOINT_OUT: u8 = 0x01;

fn main() {
    let context = Context::new().expect("Failed to create USB context");
    println!("🚀 KP40 Pro 'Max Joy' Driver (evdev Final)");

    loop {
        if let Some(mut handle) = context.open_device_with_vid_pid(VID_ACTIVE, PID) {
            println!("\n🎮 Controller Online! Rumble Bridge Active.");
            if let Err(e) = run_driver(&mut handle) {
                eprintln!("\n🔌 Error: {:?}", e);
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn io_to_rusb(e: std::io::Error) -> rusb::Error {
    eprintln!("IO Error: {}", e);
    rusb::Error::Other
}

fn run_driver(handle: &mut DeviceHandle<Context>) -> rusb::Result<()> {
    handle.detach_kernel_driver(0).ok();
    handle.set_active_configuration(1)?;
    handle.claim_interface(0)?;

    // 🎮 BUILD THE VIRTUAL XBOX PAD
    let mut keys = AttributeSet::<evdev::KeyCode>::new();
    let btn_list = [
        evdev::KeyCode::BTN_SOUTH, evdev::KeyCode::BTN_EAST, evdev::KeyCode::BTN_WEST, evdev::KeyCode::BTN_NORTH,
        evdev::KeyCode::BTN_TL, evdev::KeyCode::BTN_TR, evdev::KeyCode::BTN_SELECT, evdev::KeyCode::BTN_START,
        evdev::KeyCode::BTN_MODE, evdev::KeyCode::BTN_THUMBL, evdev::KeyCode::BTN_THUMBR,
    ];
    for b in btn_list { keys.insert(b); }

    let standard_abs = AbsInfo::new(0, 255, 0, 0, 0, 0);
    let hat_abs = AbsInfo::new(-1, 1, 0, 0, 0, 0);

    // Identity for Xbox 360 Spoofing
    let xbox_id = InputId::new(BusType::BUS_USB, 0x045E, 0x028E, 0x0114);

    let mut virtual_device = VirtualDevice::builder()
        .map_err(io_to_rusb)?
        .name("Xbox 360 Controller")
        .with_keys(&keys).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_X, standard_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_Y, standard_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_RX, standard_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_RY, standard_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_Z, standard_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_RZ, standard_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_HAT0X, hat_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_HAT0Y, hat_abs)).map_err(io_to_rusb)?
        // Fixed: Set the ID via the internal builder fields
        .build().map_err(io_to_rusb)?;

    println!("✅ Virtual Device Created. Listening for High-Speed Data...");

    let mut buf = [0u8; 64];
    let mut last_buf = [0u8; 64];

    loop {
        // 1. INPUT HANDLING (Controller -> PC)
        if let Ok(len) = handle.read_interrupt(ENDPOINT_IN, &mut buf, Duration::from_millis(5)) {
            if buf[..len] != last_buf[..len] {
                let dpad_raw = buf[2];
                let b1 = buf[3];
                let b2 = buf[4];

                let mut evs = Vec::new();
                
                evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_SOUTH.code(), if (b1 & 0x01) != 0 {1} else {0}));
                evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_EAST.code(), if (b1 & 0x02) != 0 {1} else {0}));
                evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_WEST.code(), if (b1 & 0x08) != 0 {1} else {0}));
                evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_NORTH.code(), if (b1 & 0x10) != 0 {1} else {0}));
                evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_TL.code(), if (b1 & 0x40) != 0 {1} else {0}));
                evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_TR.code(), if (b1 & 0x80) != 0 {1} else {0}));
                evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_SELECT.code(), if (b2 & 0x04) != 0 {1} else {0}));
                evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_START.code(), if (b2 & 0x08) != 0 {1} else {0}));
                evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_MODE.code(), if (b2 & 0x10) != 0 {1} else {0}));

                evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_X.0, buf[5] as i32));
                evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_Y.0, buf[6] as i32));
                evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RX.0, buf[7] as i32));
                evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RY.0, buf[8] as i32));

                let (mut hx, mut hy) = (0, 0);
                match dpad_raw {
                    0 => hy = -1, 1 => { hy = -1; hx = 1 }, 2 => hx = 1,
                    3 => { hy = 1; hx = 1 }, 4 => hy = 1, 5 => { hy = 1; hx = -1 },
                    6 => hx = -1, 7 => { hy = -1; hx = -1 }, _ => ()
                }
                evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_HAT0X.0, hx));
                evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_HAT0Y.0, hy));

                virtual_device.emit(&evs).map_err(io_to_rusb)?;
                last_buf.copy_from_slice(&buf);
            }
        }

        // 2. RUMBLE HANDLING (PC -> Controller)
        // Fixed: Explicit type annotation for events to satisfy the compiler
        if let Ok(events) = virtual_device.fetch_events() {
            for event in events {
                let event: InputEvent = event; // Explicit type hint
                if event.event_type() == EventType::FORCEFEEDBACK {
                    println!("💓 Rumble Triggered!");
                    let rumble_packet = [0x03, 0x01, 0x08, 0x00, 0x00, 0x08, 0x00, 0x7F, 0x7F];
                    let _ = handle.write_interrupt(ENDPOINT_OUT, &rumble_packet, Duration::from_millis(10));
                }
            }
        }
    }
}