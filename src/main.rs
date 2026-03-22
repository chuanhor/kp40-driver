use rusb::{Context, DeviceHandle, UsbContext};
use std::time::Duration;
use evdev::uinput::VirtualDevice;
use evdev::{AbsInfo, AbsoluteAxisCode, AttributeSet, BusType, EventType, FFEffectCode, InputEvent, InputId, KeyCode, UinputAbsSetup};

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
                                if let Err(e) = run_driver(&mut handle) {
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

fn run_driver(handle: &mut DeviceHandle<Context>) -> rusb::Result<()> {
    println!("running driver ... ");
    // 1. Force Auto-Detach (Essential for hijacking from kernel)
    let _ = handle.set_auto_detach_kernel_driver(true);

    // 2. The Brute Force Claim Loop
    println!("🛠️  Attempting to snatch device from Kernel...");
    let mut claimed = false;
    for _ in 0..10 { // Try 10 times
        match handle.claim_interface(0) {
            Ok(_) => {
                claimed = true;
                break;
            }
            Err(rusb::Error::Busy) => {
                // If busy, manually try to detach and wait 100ms
                let _ = handle.detach_kernel_driver(0);
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(e),
        }
    }

    if !claimed {
        return Err(rusb::Error::Busy);
    }

    // 3. Hardware Reset (Clear any hanging states)
    handle.reset().ok();
    std::thread::sleep(Duration::from_millis(200));

    println!("✅ Interface claimed successfully.");

    println!("👀 Reading Raw Bytes (Press Ctrl+C to stop)...");

    //let xbox_id = InputId::new(BusType::BUS_USB, 0x045E, 0x028E, 0x0114);
    let xbox_id = InputId::new(BusType::BUS_BLUETOOTH, 0x045E, 0x0B13, 0x0515);

    // 4. BUILD THE VIRTUAL XBOX PAD
    let mut keys = AttributeSet::<KeyCode>::new();
    let btn_list = [
        KeyCode::BTN_SOUTH, 
        KeyCode::BTN_EAST, 
        KeyCode::BTN_WEST, 
        KeyCode::BTN_NORTH,
        KeyCode::BTN_TL, 
        KeyCode::BTN_TR, 
        KeyCode::BTN_SELECT, 
        KeyCode::BTN_START,
        KeyCode::BTN_MODE, 
        KeyCode::BTN_THUMBL, 
        KeyCode::BTN_THUMBR,
    ];

    for b in btn_list { 
        keys.insert(b); 
    }

    // Ensure all standard Xbox axes are present
    let standard_abs = AbsInfo::new(128, 0, 255, 0, 0, 0); 
    let trigger_abs = AbsInfo::new(0, 0, 255, 0, 0, 0); // Triggers start at 0
    let hat_abs = AbsInfo::new(0, -1, 1, 0, 0, 0);

    //let mut ff_effects = AttributeSet::<FFEffectCode>::new();
    //ff_effects.insert(FFEffectCode::FF_RUMBLE);

    let mut virtual_device = VirtualDevice::builder()
        .map_err(io_to_rusb)?
        .name("Xbox 360 Controller")
        .with_keys(&keys).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_X, standard_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_Y, standard_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_RX, standard_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_RY, standard_abs)).map_err(io_to_rusb)?
        // Triggers are ABS_Z and ABS_RZ on Xbox 360 drivers
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_Z, trigger_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_RZ, trigger_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_HAT0X, hat_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_HAT0Y, hat_abs)).map_err(io_to_rusb)?
        //.with_ff(&ff_effects).map_err(io_to_rusb)?
        //.with_ff_effects_max(16)
        .input_id(xbox_id)
        .build().map_err(io_to_rusb)?; 

    // 2. THE CRITICAL INITIAL CALIBRATION STATE
    // This tells Steam: "I am a real controller, my sticks are centered, I am ready."
    println!("✨ Sending initial neutral state to Steam...");
    let init_evs = [
        InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_X.0, 128),
        InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_Y.0, 128),
        InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RX.0, 128),
        InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RY.0, 128),
        InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_Z.0, 0),
        InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RZ.0, 0),
        InputEvent::new(EventType::SYNCHRONIZATION.0, 0, 0),
    ];
    virtual_device.emit(&init_evs).ok();
    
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
                    
                    println!("b1: {}, b2: {}, b1 output: {}", b1, b2, if (b1 & 0x08) != 0 {1} else {0});

                    let mut evs = Vec::new();
                    // ABXY
                    evs.push(InputEvent::new(EventType::KEY.0, KeyCode::BTN_SOUTH.code(), if (b1 & 0x01) != 0 {1} else {0}));
                    evs.push(InputEvent::new(EventType::KEY.0, KeyCode::BTN_EAST.code(), if (b1 & 0x02) != 0 {1} else {0}));

                    //not very sure why this flipped
                    evs.push(InputEvent::new(EventType::KEY.0, KeyCode::BTN_NORTH.code(), if (b1 & 0x08) != 0 {1} else {0}));
                    evs.push(InputEvent::new(EventType::KEY.0, KeyCode::BTN_WEST.code(), if (b1 & 0x10) != 0 {1} else {0}));

                    //LB RB
                    evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_TL.code(), if (b1 & 0x40) != 0 {1} else {0}));
                    evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_TR.code(), if (b1 & 0x80) != 0 {1} else {0}));

                    //L3 R3
                    evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_THUMBL.code(), if (b2 & 0x20) != 0 {1} else {0}));
                    evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_THUMBR.code(), if (b2 & 0x40) != 0 {1} else {0}));

                    
                    //Select, Start, Mode
                    evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_SELECT.code(), if (b2 & 0x04) != 0 {1} else {0}));
                    evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_START.code(), if (b2 & 0x08) != 0 {1} else {0}));
                    evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_MODE.code(), if (b2 & 0x10) != 0 {1} else {0}));
                    
                    // Sticks
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_X.0, buf[5] as i32));
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_Y.0, buf[6] as i32));
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RX.0, buf[7] as i32));
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RY.0, buf[8] as i32));
                    
                    //L2 R2
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_Z.0, buf[9] as i32));
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RZ.0, buf[10] as i32));

                    // D-Pad
                    let (mut hx, mut hy) = (0, 0);
                    match dpad_raw {
                        0 => hy = -1, 1 => { hy = -1; hx = 1 }, 2 => hx = 1,
                        3 => { hy = 1; hx = 1 }, 4 => hy = 1, 5 => { hy = 1; hx = -1 },
                        6 => hx = -1, 7 => { hy = -1; hx = -1 }, _ => ()
                    }
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_HAT0X.0, hx));
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_HAT0Y.0, hy));

                    // 🚨 THE CRITICAL FIX: Add Synchronization Report
                    evs.push(InputEvent::new(EventType::SYNCHRONIZATION.0, 0, 0));

                    virtual_device.emit(&evs).ok();
                    last_buf.copy_from_slice(&buf);

                }
            },
            Err(rusb::Error::NoDevice) | Err(rusb::Error::Io) => {
                // 🚨 THE DISCONNECT HANDLER 🚨
                println!("🔌 Controller Disconnected! Cleaning up connections...");
                
                // 1. Explicitly give the interface back to the OS
                let _ = handle.release_interface(0);
                
                // 2. Return Ok(()) so the function exits normally.
                // Rust will now automatically destroy `virtual_device`, removing the Xbox pad from Steam!
                return Ok(()); 
            },
            Err(e) => {
                eprintln!("❌ Unexpected error: {:?}", e);
                let _ = handle.release_interface(0);
                return Err(e);
            }
        }
    } 
}
