use rusb::{Context, DeviceHandle, UsbContext};
use std::time::Duration;
use uinput::event::Event::Controller;
use uinput::event::controller::Controller::GamePad;
use uinput::event::controller::GamePad::{A, B, X, Y,TL, TL2, TR, TR2, Select, Start, Mode, ThumbL, ThumbR};
use uinput::event::controller::DPad::{Up, Down, Left, Right};
use uinput::event::absolute;

// The exact IDs from your Wireshark / lsusb dumps
const VID: u16 = 0x20BC;
const PID: u16 = 0x5146;
const ENDPOINT_IN: u8 = 0x81;
const PACKET_SIZE: usize = 64;

fn main() {
    let context = Context::new().expect("Failed to create USB context");

    println!("🚀 Driver Started. Waiting for KP40 Pro Dongle...");

    // PHASE 1: STARTING & RECONNECTION LOOP
    // This outer loop ensures the driver stays alive even if the controller is unplugged.
    loop {
        if let Some(mut handle) = context.open_device_with_vid_pid(VID, PID) {
            println!("✅ Device Detected. Initiating Handshake...");
            
            // Pass control to the driver logic. If it returns an error (like a disconnect), 
            // we catch it and loop back to waiting.
            if let Err(e) = run_driver(&mut handle) {
                eprintln!("\n🔌 Disconnected or Error: {}", e);
            }
            
            println!("\n🔄 Waiting for device to be re-plugged...");
        }
        
        // Sleep for 1 second before checking again so we don't burn CPU cycles
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn run_driver(handle: &mut DeviceHandle<Context>) -> rusb::Result<()> {
    // PHASE 2: THE HANDSHAKE
    // 1. Detach the Linux kernel driver so it doesn't fight us for the data
    let _ = handle.detach_kernel_driver(0);

    // 2. Set the active configuration (the '09 01 00' from your hex dump)
    handle.set_active_configuration(1)?;
    
    // 3. Claim the interface to open the data pipe
    handle.claim_interface(0)?;
    println!("✅ Handshake Complete. Listening for High-Speed NearLink Data...");


    // 🎮 CREATE THE VIRTUAL CONTROLLER

    // 🎮 CREATE THE VIRTUAL CONTROLLER
    let mut virtual_pad = uinput::default().unwrap()
        .name("Betop KP40 Pro (Virtual)").unwrap()
        .event(Controller(GamePad(A))).unwrap() // A
        .event(Controller(GamePad(B))).unwrap()  // B
        .event(Controller(GamePad(X))).unwrap()  // X
        .event(Controller(GamePad(Y))).unwrap() // Y
        .event(Controller(GamePad(TL))).unwrap() // LB
        .event(Controller(GamePad(TL2))).unwrap() // LT
        .event(Controller(GamePad(TR))).unwrap() // RB 
        .event(Controller(GamePad(TR2))).unwrap() // RT
        .event(Controller(GamePad(Start))).unwrap() // Start
        .event(Controller(GamePad(Select))).unwrap() // Select
        .event(Controller(GamePad(ThumbL))).unwrap() // L3
        .event(Controller(GamePad(ThumbR))).unwrap() // R3
        .event(Controller(GamePad(Mode))).unwrap() // Mode
        // Add analog axes for triggers. Z for Left, RZ for Right.
        .event(absolute::Position::Z).unwrap().min(0).max(255)
        .event(absolute::Position::RZ).unwrap().min(0).max(255)
        .create().unwrap();

    let mut buf = [0u8; PACKET_SIZE];
    let mut last_buf = [0u8; PACKET_SIZE]; // Used to track changes
    let timeout = Duration::from_millis(10);

    // PHASE 3: DATA LOOP
    loop {
        match handle.read_interrupt(ENDPOINT_IN, &mut buf, timeout) {
            Ok(len) => {
                // DELTA FILTER: Only print if the data actually changed
                if buf[..len] != last_buf[..len] {

                    // --- TRANSLATION LOGIC ---
                    let buttons1 = buf[3]; // A, B, X, Y, LB, RB
                    let buttons2 = buf[4]; // LT, RT (Digital clicks)
                    let dpad: u8 = buf[2]; // D-Pad (4 bits)

                    // 1. Face Buttons
                    virtual_pad.send(A, if (buttons1 & 0x01) != 0 { 1 } else { 0 }).unwrap(); // A
                    virtual_pad.send(B, if (buttons1 & 0x02) != 0 { 1 } else { 0 }).unwrap();  // B
                    virtual_pad.send(X, if (buttons1 & 0x08) != 0 { 1 } else { 0 }).unwrap();  // X
                    virtual_pad.send(Y, if (buttons1 & 0x10) != 0 { 1 } else { 0 }).unwrap(); // Y

                    // 2. Bumpers (LB / RB)
                    virtual_pad.send(TL, if (buttons1 & 0x40) != 0 { 1 } else { 0 }).unwrap();
                    virtual_pad.send(TR, if (buttons1 & 0x80) != 0 { 1 } else { 0 }).unwrap();

                    // 3. Triggers (Digital Click)
                    virtual_pad.send(TL2, if (buttons2 & 0x01) != 0 { 1 } else { 0 }).unwrap();
                    virtual_pad.send(TR2, if (buttons2 & 0x02) != 0 { 1 } else { 0 }).unwrap();

                    // 4. Triggers (Analog Pull: 0 to 255)
                    virtual_pad.send(absolute::Position::Z, buf[9] as i32).unwrap();
                    virtual_pad.send(absolute::Position::RZ, buf[10] as i32).unwrap();

                    // 5. D-Pad (4 bits)
                    virtual_pad.send(Up, if (dpad & 0x00) != 0 { 1 } else { 0 }).unwrap();
                    virtual_pad.send(Down, if (dpad & 0x04) != 0 { 1 } else { 0 }).unwrap();
                    virtual_pad.send(Left, if (dpad & 0x06) != 0 { 1 } else { 0 }).unwrap();
                    virtual_pad.send(Right, if (dpad & 0x02) != 0 { 1 } else { 0 }).unwrap();

                    virtual_pad.synchronize().unwrap();


                    // Print the buffer in clean, 2-digit Hex format
                    println!("Data: {:02X?}", &buf[..len]); 
                    
                    // Save the current state for the next comparison
                    last_buf.copy_from_slice(&buf);
                }
            }
            // PHASE 4: CONTROLLER DISCONNECT
            Err(rusb::Error::NoDevice) => {
                // Returning this error breaks the inner loop and tells the main() 
                // function that the device was unplugged.
                return Err(rusb::Error::NoDevice);
            }
            Err(rusb::Error::Timeout) => {
                // Timeouts are completely normal if the controller has nothing new to say
                continue; 
            }
            Err(e) => {
                // Any other critical USB error
                return Err(e);
            }
        }
    }
}