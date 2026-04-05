//! Simple fixed-size mailboxes (port index) for kernel tasks and syscalls.
use abi::Message;
use spin::Mutex;

const PORTS: usize = 8;

static MAIL: Mutex<[Option<Message>; PORTS]> = Mutex::new([None; PORTS]);

/// Non-blocking take of one message from `port`, if any.
pub fn recv_try(port: usize) -> Option<Message> {
    if port >= PORTS {
        return None;
    }
    MAIL.lock()[port].take()
}

pub fn send(port: usize, msg: Message) {
    if port >= PORTS {
        return;
    }
    MAIL.lock()[port] = Some(msg);
    crate::syscall::notify_after_send(port);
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
