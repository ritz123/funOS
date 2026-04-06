//! Tiny in-kernel serial shell.
use crate::arch::x86_64::{serial, vga};
use crate::{serial_print, serial_println};

const MAX_LINE: usize = 128;

fn print_prompt() {
    serial_print!("os> ");
}

fn execute_command(line: &str) {
    let mut parts = line.split_whitespace();
    let Some(cmd) = parts.next() else {
        return;
    };

    match cmd {
        "help" => {
            serial_println!("commands: help echo ticks clear halt reboot");
        }
        "echo" => {
            let rest = line.strip_prefix("echo").unwrap_or("").trim_start();
            serial_println!("{}", rest);
        }
        "ticks" => {
            serial_println!("ticks={}", crate::timer::ticks());
        }
        "clear" => {
            vga::clear();
            serial_println!("[screen cleared]");
        }
        "halt" => {
            serial_println!("halting CPU");
            loop {
                x86_64::instructions::hlt();
            }
        }
        "reboot" => {
            serial_println!("rebooting...");
            unsafe {
                let mut port = x86_64::instructions::port::Port::<u8>::new(0x64);
                // 0xFE to keyboard controller CPU reset line.
                port.write(0xfe);
            }
            loop {
                x86_64::instructions::hlt();
            }
        }
        _ => {
            serial_println!("unknown command: {}", cmd);
        }
    }
}

pub fn run() -> ! {
    vga::clear();
    vga::write_str("FunOS kernel booted.\n");
    vga::write_str("Type commands on serial console.\n");

    serial_println!("Welcome to FunOS.");
    serial_println!("Type 'help' for commands.");
    print_prompt();

    let mut line = [0u8; MAX_LINE];
    let mut len = 0usize;

    loop {
        if let Some(b) = serial::try_read_byte() {
            match b {
                b'\r' | b'\n' => {
                    serial_println!();
                    let cmd = core::str::from_utf8(&line[..len]).unwrap_or("");
                    execute_command(cmd);
                    len = 0;
                    print_prompt();
                }
                8 | 127 => {
                    if len > 0 {
                        len -= 1;
                        serial_print!("\x08 \x08");
                    }
                }
                b if (0x20..=0x7e).contains(&b) => {
                    if len < MAX_LINE - 1 {
                        line[len] = b;
                        len += 1;
                        serial_print!("{}", b as char);
                    }
                }
                _ => {}
            }
        } else {
            x86_64::instructions::hlt();
        }
    }
}

