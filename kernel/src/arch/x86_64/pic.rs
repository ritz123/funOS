//! 8259 PIC: remap to vectors 0x20–0x2f and mask lines.
use x86_64::instructions::port::Port;

const PIC1_CMD: u16 = 0x20;
const PIC1_DATA: u16 = 0x21;
const PIC2_CMD: u16 = 0xA0;
const PIC2_DATA: u16 = 0xA1;

pub unsafe fn init(offset1: u8, offset2: u8) {
    let mut wait_port: Port<u8> = Port::<u8>::new(0x80);
    let mut wait = || wait_port.write(0);

    let a1 = Port::<u8>::new(PIC1_DATA).read();
    let a2 = Port::<u8>::new(PIC2_DATA).read();

    Port::<u8>::new(PIC1_CMD).write(0x11u8);
    wait();
    Port::<u8>::new(PIC2_CMD).write(0x11u8);
    wait();

    Port::<u8>::new(PIC1_DATA).write(offset1);
    wait();
    Port::<u8>::new(PIC2_DATA).write(offset2);
    wait();

    Port::<u8>::new(PIC1_DATA).write(4u8);
    wait();
    Port::<u8>::new(PIC2_DATA).write(2u8);
    wait();

    Port::<u8>::new(PIC1_DATA).write(0x01u8);
    wait();
    Port::<u8>::new(PIC2_DATA).write(0x01u8);
    wait();

    Port::<u8>::new(PIC1_DATA).write(a1);
    Port::<u8>::new(PIC2_DATA).write(a2);
}

pub unsafe fn mask_line(line: u8, masked: bool) {
    let port = if line < 8 { PIC1_DATA } else { PIC2_DATA };
    let l = line % 8;
    let mut p = Port::<u8>::new(port);
    let mut v = p.read();
    if masked {
        v |= 1 << l;
    } else {
        v &= !(1 << l);
    }
    p.write(v);
}

pub fn end_of_interrupt(irq: u8) {
    if irq >= 8 {
        unsafe { Port::<u8>::new(PIC2_CMD).write(0x20) };
    }
    unsafe { Port::<u8>::new(PIC1_CMD).write(0x20) };
}
