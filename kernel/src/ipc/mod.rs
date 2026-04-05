//! Simple fixed-size mailboxes (port index) for kernel tasks and syscalls.
use abi::Message;
use spin::Mutex;

const PORTS: usize = 8;

static MAIL: Mutex<[Option<Message>; PORTS]> = Mutex::new([None; PORTS]);

pub fn send(port: usize, msg: Message) {
    if port >= PORTS {
        return;
    }
    MAIL.lock()[port] = Some(msg);
}

pub fn recv(port: usize) -> Message {
    if port >= PORTS {
        return Message::EMPTY;
    }
    loop {
        if let Some(m) = MAIL.lock()[port].take() {
            return m;
        }
        crate::task::yield_coop();
    }
}
