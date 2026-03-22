use rusb::{Context, DeviceHandle, UsbContext};
use std::time::Duration;
use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, InputEvent, AbsoluteAxisCode, UinputAbsSetup, EventType, AbsInfo, BusType, InputId, KeyCode};

// BEITONG IDs
const VID: u16 = 0x20BC;
const PID_DONGLE: u16 = 0x5146;     // Waiting/Pairing state
const PID_CONTROLLER: u16 = 0x20BC; // Active/Connected state

const ENDPOINT_IN: u8 = 0x81;
const ENDPOINT_OUT: u8 = 0x01;

fn main() {
    println!("🚀 KP40 Pro 'First Listener' Watchdog Started");
    println!("📡 Waiting for Controller to power on...");

    loop {
        let context = Context::new().expect("Failed to create USB context");

        if let Ok(devices) = context.devices() {
            for device in devices.iter() {
                if let Ok(desc) = device.device_descriptor() {

                    // println!("🔍 Scanning Device - VID: {:04X}, PID: {:04X}", desc.vendor_id(), desc.product_id());
                    if desc.vendor_id() == VID && (desc.product_id() == PID_DONGLE || desc.product_id() == PID_CONTROLLER) {
                        println!("🔍 Hardware detected (PID: {:04X}). Attempting Handshake...", desc.product_id());
                        
                        match device.open() {
                            Ok(mut handle) => {
                                if let Err(e) = test_driver(&mut handle) {
                                    eprintln!("🔌 Connection lost or Busy: {:?}", e);
                                }
                            }
                            Err(e) => {
                                // Usually means the kernel 'usbhid' hasn't released the lock yet
                                eprintln!("❌ Device found but 'Busy'. Retrying in 500ms... ({:?})", e);
                            }
                        }
                    }
                    
                }
            }
            //println!("");
        }
        // Poll frequency: check every half second
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn io_to_rusb(e: std::io::Error) -> rusb::Error {
    eprintln!("💻 OS/IO Error: {}", e);
    rusb::Error::Other
}

fn test_driver(handle: &mut DeviceHandle<Context>) -> rusb::Result<()> {
    // 1. THE FIX: Kick the kernel out and claim the interface
    // Without this, you get the "Busy" error every time.
    handle.set_auto_detach_kernel_driver(true).ok(); 
    handle.claim_interface(0)?; 

    println!("👀 Reading Raw Bytes (Press Ctrl+C to stop)...");

    let xbox_id = InputId::new(BusType::BUS_USB, 0x045E, 0x028E, 0x0114);

    let standard_abs = AbsInfo::new(128, 0, 255, 0, 0, 0); // (value, min, max, fuzz, flat, res)
    let hat_abs = AbsInfo::new(0, -1, 1, 0, 0, 0);

    // 4. BUILD THE VIRTUAL XBOX PAD
    let mut keys = AttributeSet::<KeyCode>::new();
    let btn_list = [
        KeyCode::BTN_SOUTH, KeyCode::BTN_EAST, KeyCode::BTN_WEST, KeyCode::BTN_NORTH,
        KeyCode::BTN_TL, KeyCode::BTN_TR, KeyCode::BTN_SELECT, KeyCode::BTN_START,
        KeyCode::BTN_MODE, KeyCode::BTN_THUMBL, KeyCode::BTN_THUMBR,
    ];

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
        .input_id(xbox_id)
        //.with_ff(&ff_effects).map_err(io_to_rusb)?
        .build().map_err(io_to_rusb)?;
    
    let mut buf = [0u8; 64];
    let mut last_buf = [0u8; 64];

    loop {
        // 2. THE FIX: Read into 'buf', not a temporary array
        match handle.read_interrupt(ENDPOINT_IN, &mut buf, Duration::from_millis(100)) {
            Ok(len) => {
                if buf[..len] != last_buf[..len] {
                    println!("📥 Raw Data: {:02X?}", &buf[..len]);

                    let dpad_raw = buf[2];
                    let b1 = buf[3];
                    let b2 = buf[4];

                    let mut evs = Vec::new();
                    // ABXY
                    evs.push(InputEvent::new(EventType::KEY.0, KeyCode::BTN_SOUTH.code(), if (b1 & 0x01) != 0 {1} else {0}));
                    evs.push(InputEvent::new(EventType::KEY.0, KeyCode::BTN_EAST.code(), if (b1 & 0x02) != 0 {1} else {0}));
                    evs.push(InputEvent::new(EventType::KEY.0, KeyCode::BTN_WEST.code(), if (b1 & 0x08) != 0 {1} else {0}));
                    evs.push(InputEvent::new(EventType::KEY.0, KeyCode::BTN_NORTH.code(), if (b1 & 0x10) != 0 {1} else {0}));
                    
                    // Sticks
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_X.0, buf[5] as i32));
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_Y.0, buf[6] as i32));
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RX.0, buf[7] as i32));
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RY.0, buf[8] as i32));

                    // D-Pad
                    let (mut hx, mut hy) = (0, 0);
                    match dpad_raw {
                        0 => hy = -1, 1 => { hy = -1; hx = 1 }, 2 => hx = 1,
                        3 => { hy = 1; hx = 1 }, 4 => hy = 1, 5 => { hy = 1; hx = -1 },
                        6 => hx = -1, 7 => { hy = -1; hx = -1 }, _ => ()
                    }
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_HAT0X.0, hx));
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_HAT0Y.0, hy));

                    virtual_device.emit(&evs).ok();
                    last_buf.copy_from_slice(&buf);

                    last_buf[..len].copy_from_slice(&buf[..len]);
                }
            },
            Err(rusb::Error::Timeout) => (), 
            Err(e) => {
                eprintln!("❌ Connection lost: {:?}", e);
                return Err(e);
            }
        }
    } 
}


fn run_driver(handle: &mut DeviceHandle<Context>) -> rusb::Result<()> {
    // 1. THE HIJACK: Automatically kick 'usbhid' off the device
    // 3. Manual Fallback: Explicitly kick usbhid off interface 0
    match handle.detach_kernel_driver(0) {
        Ok(_) => println!("🛠️ Kernel driver detached manually."),
        Err(rusb::Error::NotFound) => println!("✅ Interface was already free."),
        Err(e) => {
            eprintln!("⚠️ Detach warning: {:?} (This is often okay if auto-detach is on)", e);
        }
    }

    // 4. Claim the interface: This makes you the "First Listener"
    handle.set_active_configuration(1).ok();
    handle.claim_interface(0).map_err(|e| {
        eprintln!("❌ Failed to claim interface! Resource is still busy: {:?}", e);
        e
    })?;

    // 2. Hardware Reset
    handle.reset().ok();
    std::thread::sleep(Duration::from_millis(200));

    // 3. Claim Interface
    handle.claim_interface(0)?;
    println!("🏆 Handshake Successful! We are the Primary Listener.");

    // 4. BUILD THE VIRTUAL XBOX PAD
    let mut keys = AttributeSet::<KeyCode>::new();
    let btn_list = [
        KeyCode::BTN_SOUTH, KeyCode::BTN_EAST, KeyCode::BTN_WEST, KeyCode::BTN_NORTH,
        KeyCode::BTN_TL, KeyCode::BTN_TR, KeyCode::BTN_SELECT, KeyCode::BTN_START,
        KeyCode::BTN_MODE, KeyCode::BTN_THUMBL, KeyCode::BTN_THUMBR,
    ];
    for b in btn_list { keys.insert(b); }

    let mut ff_effects = AttributeSet::<evdev::FFEffectCode>::new();
    ff_effects.insert(evdev::FFEffectCode::FF_RUMBLE);

    let standard_abs = AbsInfo::new(0, 255, 0, 0, 0, 0);
    let hat_abs = AbsInfo::new(-1, 1, 0, 0, 0, 0);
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
        .input_id(xbox_id)
        //.with_ff(&ff_effects).map_err(io_to_rusb)?
        .build().map_err(io_to_rusb)?;

    let mut buf = [0u8; 64];
    let mut last_buf = [0u8; 64];

    loop {
        // 1. INPUT (Controller -> Virtual Pad)
        match handle.read_interrupt(ENDPOINT_IN, &mut buf, Duration::from_millis(5)) {
            Ok(len) => {
                if buf[..len] != last_buf[..len] {
                    println!("📥 Raw Data: {:02X?}", &buf[..len]);

                    let dpad_raw = buf[2];
                    let b1 = buf[3];
                    let b2 = buf[4];

                    let mut evs = Vec::new();
                    // ABXY
                    evs.push(InputEvent::new(EventType::KEY.0, KeyCode::BTN_SOUTH.code(), if (b1 & 0x01) != 0 {1} else {0}));
                    evs.push(InputEvent::new(EventType::KEY.0, KeyCode::BTN_EAST.code(), if (b1 & 0x02) != 0 {1} else {0}));
                    evs.push(InputEvent::new(EventType::KEY.0, KeyCode::BTN_WEST.code(), if (b1 & 0x08) != 0 {1} else {0}));
                    evs.push(InputEvent::new(EventType::KEY.0, KeyCode::BTN_NORTH.code(), if (b1 & 0x10) != 0 {1} else {0}));
                    
                    // Sticks
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_X.0, buf[5] as i32));
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_Y.0, buf[6] as i32));
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RX.0, buf[7] as i32));
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RY.0, buf[8] as i32));

                    // D-Pad
                    let (mut hx, mut hy) = (0, 0);
                    match dpad_raw {
                        0 => hy = -1, 1 => { hy = -1; hx = 1 }, 2 => hx = 1,
                        3 => { hy = 1; hx = 1 }, 4 => hy = 1, 5 => { hy = 1; hx = -1 },
                        6 => hx = -1, 7 => { hy = -1; hx = -1 }, _ => ()
                    }
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_HAT0X.0, hx));
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_HAT0Y.0, hy));

                    virtual_device.emit(&evs).ok();
                    last_buf.copy_from_slice(&buf);
                }
            }
            Err(rusb::Error::Timeout) => (),
            Err(_) => return Ok(()), // Disconnected
        }

        // 2. RUMBLE (Virtual Pad -> Hardware)
        match virtual_device.fetch_events() {
            Ok(events) => {
                for event in events {
                    if event.event_type() == EventType::FORCEFEEDBACK {
                        println!("💓 Rumble Triggered!");
                        let rumble_packet = [0x03, 0x01, 0x08, 0x00, 0x00, 0x08, 0x00, 0x7F, 0x7F];
                        let _ = handle.write_interrupt(ENDPOINT_OUT, &rumble_packet, Duration::from_millis(10));
                    }
                }
            }
            _ => (), // Ignore WouldBlock
        }
    }
}