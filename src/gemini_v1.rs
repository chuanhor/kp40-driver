use rusb::{Context, DeviceHandle, UsbContext};
use std::time::Duration;
use evdev::uinput::VirtualDevice;
use evdev::{AbsInfo, AbsoluteAxisCode, AttributeSet, BusType, EventType, FFEffectCode, InputEvent, InputId, KeyCode, UinputAbsSetup};

// 🌟 FIX 1: Added imports for Multithreading and the libc Non-Blocking fix
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::thread;
use std::os::unix::io::AsRawFd;

// BEITONG IDs
const VID: u16 = 0x20BC;
const PID_DONGLE: u16 = 0x5146;     // Waiting/Pairing state
const PID_CONTROLLER: u16 = 0x20BC; // Active/Connected state

const ENDPOINT_IN: u8 = 0x81;
const ENDPOINT_OUT: u8 = 0x01;

fn main() {
    println!("🚀 KP40 Pro Multi-Controller Watchdog Started");
    println!("📡 Scanning for devices...");

    // 🌟 FIX 2: Multithreading Setup. Tracks connected controllers by their USB port address.
    let active_devices = Arc::new(Mutex::new(HashSet::new()));

    loop {
        if let Ok(devices) = rusb::devices() {
            for device in devices.iter() {
                if let Ok(desc) = device.device_descriptor() {
                    if desc.vendor_id() == VID && (desc.product_id() == PID_DONGLE || desc.product_id() == PID_CONTROLLER) {
                        
                        let dev_id = (device.bus_number(), device.address());
                        let mut active = active_devices.lock().unwrap();

                        if !active.contains(&dev_id) {
                            println!("🎮 New Hardware detected at Bus {} Address {}", dev_id.0, dev_id.1);
                            active.insert(dev_id); 

                            let active_clone = Arc::clone(&active_devices);
                            let device_clone = device.clone();

                            // 🌟 FIX 3: Spawn a background thread for each controller plugged in
                            thread::spawn(move || {
                                match device_clone.open() {
                                    Ok(mut handle) => {
                                        let _ = run_driver(&mut handle);
                                    }
                                    Err(e) => eprintln!("❌ Failed to open controller: {:?}", e),
                                }
                                
                                // When disconnected, remove it from the active list
                                active_clone.lock().unwrap().remove(&dev_id);
                                println!("🧹 Cleared controller from memory. Ready for reconnect.");
                            });
                        }
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn io_to_rusb(e: std::io::Error) -> rusb::Error {
    eprintln!("💻 OS/IO Error: {}", e);
    rusb::Error::Other
}

fn run_driver(handle: &mut DeviceHandle<Context>) -> rusb::Result<()> {
    println!("⚙️ Running driver handshakes...");
    
    // 🌟 FIX 4: Hostile Kernel Takeover (Auto-Detach & Retry Loop)
    let _ = handle.set_auto_detach_kernel_driver(true);

    println!("🛠️  Attempting to snatch device from Kernel...");
    let mut claimed = false;
    for _ in 0..10 { 
        match handle.claim_interface(0) {
            Ok(_) => {
                claimed = true;
                break;
            }
            Err(rusb::Error::Busy) => {
                let _ = handle.detach_kernel_driver(0);
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(e),
        }
    }

    if !claimed {
        return Err(rusb::Error::Busy);
    }

    handle.reset().ok();
    std::thread::sleep(Duration::from_millis(200));
    println!("✅ Interface claimed successfully.");

    let xbox_id = InputId::new(BusType::BUS_BLUETOOTH, 0x045E, 0x0B13, 0x0515);

    let mut keys = AttributeSet::<KeyCode>::new();
    let btn_list = [
        KeyCode::BTN_SOUTH, KeyCode::BTN_EAST, KeyCode::BTN_WEST, KeyCode::BTN_NORTH,
        KeyCode::BTN_TL, KeyCode::BTN_TR, KeyCode::BTN_SELECT, KeyCode::BTN_START,
        KeyCode::BTN_MODE, KeyCode::BTN_THUMBL, KeyCode::BTN_THUMBR,
    ];
    for b in btn_list { keys.insert(b); }

    let standard_abs = AbsInfo::new(128, 0, 255, 0, 0, 0); 
    let trigger_abs = AbsInfo::new(0, 0, 255, 0, 0, 0); 
    let hat_abs = AbsInfo::new(0, -1, 1, 0, 0, 0);

    // 🌟 FIX 5: Enable Rumble support in the Virtual Device
    let mut ff_effects = AttributeSet::<FFEffectCode>::new();
    ff_effects.insert(FFEffectCode::FF_RUMBLE);

    let mut virtual_device = VirtualDevice::builder()
        .map_err(io_to_rusb)?
        .name("Xbox 360 Controller")
        .with_keys(&keys).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_X, standard_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_Y, standard_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_RX, standard_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_RY, standard_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_Z, trigger_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_RZ, trigger_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_HAT0X, hat_abs)).map_err(io_to_rusb)?
        .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_HAT0Y, hat_abs)).map_err(io_to_rusb)?
        .with_ff(&ff_effects).map_err(io_to_rusb)?
        .with_ff_effects_max(16) // Allocating memory for rumble
        .input_id(xbox_id)
        .build().map_err(io_to_rusb)?; 

    // 🌟 FIX 6: The "Non-Blocking" Fix. Prevents fetch_events from freezing the controller.
    unsafe {
        let fd = virtual_device.as_raw_fd();
        let flags = libc::fcntl(fd, libc::F_GETFL, 0);
        libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
    }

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

    println!("🎮 Driver Live! Listening for inputs and rumble...");

    loop {
        // --- 1. READ PHYSICAL INPUTS ---
        // 🌟 FIX 7: Lowered timeout to 10ms to prevent input lag when checking rumble
        match handle.read_interrupt(ENDPOINT_IN, &mut buf, Duration::from_millis(10)) {
            Ok(len) => {
                if buf[..len] != last_buf[..len] {
                    let dpad_raw = buf[2];
                    let b1 = buf[3];
                    let b2 = buf[4];
                    
                    let mut evs = Vec::new();
                    
                    // ABXY
                    evs.push(InputEvent::new(EventType::KEY.0, KeyCode::BTN_SOUTH.code(), if (b1 & 0x01) != 0 {1} else {0})); // A
                    evs.push(InputEvent::new(EventType::KEY.0, KeyCode::BTN_EAST.code(),  if (b1 & 0x02) != 0 {1} else {0})); // B
                    // 🌟 FIX 8: Swapped X and Y bits to match standard Xbox layout
                    evs.push(InputEvent::new(EventType::KEY.0, KeyCode::BTN_WEST.code(),  if (b1 & 0x10) != 0 {1} else {0})); // X
                    evs.push(InputEvent::new(EventType::KEY.0, KeyCode::BTN_NORTH.code(), if (b1 & 0x08) != 0 {1} else {0})); // Y

                    // Shoulders & Sticks Clicks
                    evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_TL.code(), if (b1 & 0x40) != 0 {1} else {0}));
                    evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_TR.code(), if (b1 & 0x80) != 0 {1} else {0}));
                    evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_THUMBL.code(), if (b2 & 0x20) != 0 {1} else {0}));
                    evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_THUMBR.code(), if (b2 & 0x40) != 0 {1} else {0}));

                    // System Buttons
                    evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_SELECT.code(), if (b2 & 0x04) != 0 {1} else {0}));
                    evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_START.code(), if (b2 & 0x08) != 0 {1} else {0}));
                    evs.push(InputEvent::new(EventType::KEY.0, evdev::KeyCode::BTN_MODE.code(), if (b2 & 0x10) != 0 {1} else {0}));
                    
                    // Analog Sticks
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_X.0, buf[5] as i32));
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_Y.0, buf[6] as i32));
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RX.0, buf[7] as i32));
                    evs.push(InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_RY.0, buf[8] as i32));
                    
                    // 🌟 FIX 9: Mapped Analog Triggers (L2 / R2)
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

                    evs.push(InputEvent::new(EventType::SYNCHRONIZATION.0, 0, 0));
                    virtual_device.emit(&evs).ok();
                    last_buf.copy_from_slice(&buf);
                }
            },
            // 🌟 FIX 10: Disconnect Handler. Safely releases interface on unplug.
            Err(rusb::Error::NoDevice) | Err(rusb::Error::Io) => {
                println!("🔌 Controller Disconnected! Cleaning up virtual device...");
                let _ = handle.release_interface(0);
                return Ok(()); 
            },
            Err(rusb::Error::Timeout) => (), 
            Err(e) => {
                eprintln!("❌ Unexpected error: {:?}", e);
                let _ = handle.release_interface(0);
                return Err(e);
            }
        }

        // --- 2. READ RUMBLE EVENTS FROM GAME ---
        // 🌟 FIX 11: Checking Steam for Force Feedback instructions
        match virtual_device.fetch_events() {
            Ok(events) => {
                for event in events {
                    if event.event_type() == EventType::FORCEFEEDBACK {
                        
                        // If value > 0, the game wants rumble. Otherwise, stop.
                        let is_rumbling = event.value() > 0;
                        let motor_speed = if is_rumbling { 0x7F } else { 0x00 };
                        
                        let rumble_packet = [
                            0x03, 0x01, 0x08, 0x00, 0x00, 0x08, 0x00, 
                            motor_speed, // Left Motor
                            motor_speed  // Right Motor
                        ];

                        println!("💓 Rumble State: {}", if is_rumbling { "ON" } else { "OFF" });
                        let _ = handle.write_interrupt(ENDPOINT_OUT, &rumble_packet, Duration::from_millis(10));
                    }
                }
            }
            // Because of our libc O_NONBLOCK fix, it gracefully ignores this and loops again!
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => {}
        }
    } 
}