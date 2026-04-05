//! Programmable interval timer (channel 0) ~100 Hz.
use x86_64::instructions::port::Port;

const CHANNEL0: u16 = 0x40;
const CMD: u16 = 0x43;

pub unsafe fn init_frequency(hz: u32) {
    let divisor = (1193182 / hz).max(1) as u16;
    Port::<u8>::new(CMD).write(0x36u8);
    Port::<u8>::new(CHANNEL0).write((divisor & 0xFF) as u8);
    Port::<u8>::new(CHANNEL0).write((divisor >> 8) as u8);
}
