//! Minimal VGA text-mode writer (0xb8000).
use core::sync::atomic::{AtomicUsize, Ordering};
use x86_64::instructions::interrupts;

const VGA_BUFFER: usize = 0xb8000;
const WIDTH: usize = 80;
const HEIGHT: usize = 25;
const ATTR: u8 = 0x0f; // bright white on black

static ROW: AtomicUsize = AtomicUsize::new(0);
static COL: AtomicUsize = AtomicUsize::new(0);

#[inline]
fn cell_ptr(row: usize, col: usize) -> *mut u8 {
    (VGA_BUFFER + (row * WIDTH + col) * 2) as *mut u8
}

fn scroll_up() {
    for row in 1..HEIGHT {
        for col in 0..WIDTH {
            unsafe {
                let src = cell_ptr(row, col);
                let dst = cell_ptr(row - 1, col);
                core::ptr::write_volatile(dst, core::ptr::read_volatile(src));
                core::ptr::write_volatile(dst.add(1), core::ptr::read_volatile(src.add(1)));
            }
        }
    }
    for col in 0..WIDTH {
        unsafe {
            let p = cell_ptr(HEIGHT - 1, col);
            core::ptr::write_volatile(p, b' ');
            core::ptr::write_volatile(p.add(1), ATTR);
        }
    }
}

fn put_byte(byte: u8) {
    let mut row = ROW.load(Ordering::Relaxed);
    let mut col = COL.load(Ordering::Relaxed);

    match byte {
        b'\n' => {
            row += 1;
            col = 0;
        }
        b'\r' => {
            col = 0;
        }
        b => unsafe {
            let p = cell_ptr(row, col);
            core::ptr::write_volatile(p, b);
            core::ptr::write_volatile(p.add(1), ATTR);
            col += 1;
        },
    }

    if col >= WIDTH {
        col = 0;
        row += 1;
    }
    if row >= HEIGHT {
        scroll_up();
        row = HEIGHT - 1;
    }

    ROW.store(row, Ordering::Relaxed);
    COL.store(col, Ordering::Relaxed);
}

pub fn clear() {
    interrupts::without_interrupts(|| {
        for row in 0..HEIGHT {
            for col in 0..WIDTH {
                unsafe {
                    let p = cell_ptr(row, col);
                    core::ptr::write_volatile(p, b' ');
                    core::ptr::write_volatile(p.add(1), ATTR);
                }
            }
        }
        ROW.store(0, Ordering::Relaxed);
        COL.store(0, Ordering::Relaxed);
    });
}

pub fn write_str(s: &str) {
    interrupts::without_interrupts(|| {
        for b in s.bytes() {
            put_byte(b);
        }
    });
}

