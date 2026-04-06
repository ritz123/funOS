//! COM1 serial (0x3F8) for early logging.
use spin::Mutex;
use uart_16550::SerialPort;
use x86_64::instructions::interrupts;
use x86_64::instructions::port::Port;

static SERIAL: Mutex<Option<SerialPort>> = Mutex::new(None);

pub fn init() {
    let mut serial = unsafe { SerialPort::new(0x3F8) };
    serial.init();
    *SERIAL.lock() = Some(serial);
}

pub fn print(args: core::fmt::Arguments) {
    use core::fmt::Write;
    interrupts::without_interrupts(|| {
        if let Some(s) = SERIAL.lock().as_mut() {
            let _ = s.write_fmt(args);
        }
    });
}

#[macro_export]
macro_rules! serial_print {
    ($($arg:tt)*) => ($crate::arch::x86_64::serial::_print(format_args!($($arg)*)));
}

#[macro_export]
macro_rules! serial_println {
    () => ($crate::serial_print!("\n"));
    ($($arg:tt)*) => ($crate::serial_print!("{}\n", format_args!($($arg)*)));
}

pub fn _print(args: core::fmt::Arguments) {
    print(args);
}

/// Best-effort non-blocking read from COM1.
pub fn try_read_byte() -> Option<u8> {
    interrupts::without_interrupts(|| unsafe {
        let mut lsr: Port<u8> = Port::new(0x3F8 + 5);
        // LSR bit 0: data ready.
        if (lsr.read() & 0x01) == 0 {
            return None;
        }
        let mut data: Port<u8> = Port::new(0x3F8);
        Some(data.read())
    })
}
