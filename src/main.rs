use rusb::{Context, DeviceHandle, UsbContext};
use std::time::Duration;
use uinput::event::Event::Controller;
use uinput::event::controller::Controller::{GamePad, DPad};
use uinput::event::controller::GamePad::{
    A, B, X, Y, TL, TL2, TR, TR2, Select, Start, Mode, ThumbL, ThumbR,
};
use uinput::event::controller::DPad::{Up, Down, Left, Right};
use uinput::event::absolute::Position::{
    X as LeftX, Y as LeftY, RX as RightX, RY as RightY, Z, RZ,
};

// The exact IDs from your hardware
const VID_IDLE: u16 = 0x20DD;   
const VID_ACTIVE: u16 = 0x20BC; 
const PID: u16 = 0x5146;
const ENDPOINT_IN: u8 = 0x81;
const PACKET_SIZE: usize = 64;

fn main() {
    let context = Context::new().expect("Failed to create USB context");
    println!("🚀 Driver Started. Waiting for KP40 Pro Dongle...");

    // PHASE 1: STARTING & RECONNECTION LOOP
    loop {
        if let Some(mut handle) = context.open_device_with_vid_pid(VID_ACTIVE, PID) {
            println!("\n🎮 Controller is ON and Synced! Initiating Handshake...");
            if let Err(e) = run_driver(&mut handle) {
                eprintln!("\n🔌 Connection Dropped: {}", e);
            }
        } else if let Some(_) = context.open_device_with_vid_pid(VID_IDLE, PID) {
            print!("\r⏳ Dongle detected. Please turn ON your KP40 controller...   ");
            use std::io::{self, Write};
            io::stdout().flush().unwrap();
        } else {
            print!("\r❌ Dongle missing. Please plug it in...                  ");
            use std::io::{self, Write};
            io::stdout().flush().unwrap();
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn run_driver(handle: &mut DeviceHandle<Context>) -> rusb::Result<()> {
    let _ = handle.detach_kernel_driver(0);
    handle.set_active_configuration(1)?;
    handle.claim_interface(0)?;

    println!("✅ Handshake Complete. Listening for High-Speed NearLink Data...");

    // 🎮 CREATE THE VIRTUAL CONTROLLER
    let mut virtual_pad = uinput::default().unwrap()
        .name("Microsoft X-Box 360 pad").unwrap()
        .bus(3)                  // Removed unwrap!
        .vendor(0x045E)          // Removed unwrap!
        .product(0x028E)         // Removed unwrap!
        .version(0x0114)         // Removed unwrap!
        // Face Buttons & Bumpers & System
        .event(Controller(GamePad(A))).unwrap()
        .event(Controller(GamePad(B))).unwrap()
        .event(Controller(GamePad(X))).unwrap()
        .event(Controller(GamePad(Y))).unwrap()
        .event(Controller(GamePad(TL))).unwrap()   
        .event(Controller(GamePad(TR))).unwrap()   
        .event(Controller(GamePad(TL2))).unwrap()  
        .event(Controller(GamePad(TR2))).unwrap()  
        .event(Controller(GamePad(Select))).unwrap() 
        .event(Controller(GamePad(Start))).unwrap()  
        .event(Controller(GamePad(Mode))).unwrap()   
        .event(Controller(GamePad(ThumbL))).unwrap() 
        .event(Controller(GamePad(ThumbR))).unwrap() 
        // D-Pad (Digital Buttons)
        .event(Controller(DPad(Up))).unwrap()
        .event(Controller(DPad(Down))).unwrap()
        .event(Controller(DPad(Left))).unwrap()
        .event(Controller(DPad(Right))).unwrap()
        // Analog Triggers (0-255 limit)
        .event(Z).unwrap().min(0).max(255)
        .event(RZ).unwrap().min(0).max(255)
        // Joysticks (Steam REQUIRES these)
        .event(LeftX).unwrap().min(0).max(255)
        .event(LeftY).unwrap().min(0).max(255)
        .event(RightX).unwrap().min(0).max(255)
        .event(RightY).unwrap().min(0).max(255)
        .create().unwrap();

    let mut buf = [0u8; PACKET_SIZE];
    let mut last_buf = [0u8; PACKET_SIZE];
    let timeout = Duration::from_millis(10);

    // PHASE 3: DATA LOOP
    loop {
        match handle.read_interrupt(ENDPOINT_IN, &mut buf, timeout) {
            Ok(len) => {
                if buf[..len] != last_buf[..len] {

                    let dpad_raw = buf[2]; 
                    let buttons1 = buf[3]; 
                    let buttons2 = buf[4]; 

                    // 1. Face Buttons
                    virtual_pad.send(A, if (buttons1 & 0x01) != 0 { 1 } else { 0 }).unwrap();
                    virtual_pad.send(B, if (buttons1 & 0x02) != 0 { 1 } else { 0 }).unwrap();
                    virtual_pad.send(X, if (buttons1 & 0x08) != 0 { 1 } else { 0 }).unwrap();
                    virtual_pad.send(Y, if (buttons1 & 0x10) != 0 { 1 } else { 0 }).unwrap();

                    // 2. Bumpers
                    virtual_pad.send(TL, if (buttons1 & 0x40) != 0 { 1 } else { 0 }).unwrap();
                    virtual_pad.send(TR, if (buttons1 & 0x80) != 0 { 1 } else { 0 }).unwrap();

                    // 3. Triggers (Digital Click)
                    virtual_pad.send(TL2, if (buttons2 & 0x01) != 0 { 1 } else { 0 }).unwrap();
                    virtual_pad.send(TR2, if (buttons2 & 0x02) != 0 { 1 } else { 0 }).unwrap();

                    // 4. System Buttons
                    virtual_pad.send(Select, if (buttons2 & 0x04) != 0 { 1 } else { 0 }).unwrap();
                    virtual_pad.send(Start,  if (buttons2 & 0x08) != 0 { 1 } else { 0 }).unwrap();
                    virtual_pad.send(Mode,   if (buttons2 & 0x10) != 0 { 1 } else { 0 }).unwrap(); 
                    virtual_pad.send(ThumbL, if (buttons2 & 0x20) != 0 { 1 } else { 0 }).unwrap(); 
                    virtual_pad.send(ThumbR, if (buttons2 & 0x40) != 0 { 1 } else { 0 }).unwrap(); 

                    // 5. Triggers (Analog Pull)
                    virtual_pad.send(Z, buf[9] as i32).unwrap();
                    virtual_pad.send(RZ, buf[10] as i32).unwrap();

                    // 6. Joysticks
                    virtual_pad.send(LeftX, buf[5] as i32).unwrap();
                    virtual_pad.send(LeftY, buf[6] as i32).unwrap();
                    virtual_pad.send(RightX, buf[7] as i32).unwrap();
                    virtual_pad.send(RightY, buf[8] as i32).unwrap();

                    // 7. D-Pad (Hat Switch Logic mapped to Digital Buttons)
                    let up    = match dpad_raw { 0x00 | 0x01 | 0x07 => 1, _ => 0 };
                    let right = match dpad_raw { 0x01 | 0x02 | 0x03 => 1, _ => 0 };
                    let down  = match dpad_raw { 0x03 | 0x04 | 0x05 => 1, _ => 0 };
                    let left  = match dpad_raw { 0x05 | 0x06 | 0x07 => 1, _ => 0 };
                    
                    virtual_pad.send(Up, up).unwrap();
                    virtual_pad.send(Right, right).unwrap();
                    virtual_pad.send(Down, down).unwrap();
                    virtual_pad.send(Left, left).unwrap();

                    virtual_pad.synchronize().unwrap();

                    // --- DEBUG PRINTING ---
                    println!("Data: {:02X?}", &buf[0..12]); 
                    
                    last_buf.copy_from_slice(&buf);
                }
            }
            Err(rusb::Error::NoDevice) => return Err(rusb::Error::NoDevice),
            Err(rusb::Error::Timeout) => continue,
            Err(e) => return Err(e),
        }
    }
}