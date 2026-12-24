use std::io::{self, ErrorKind};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixDatagram};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum View {
    Hidden,
    Summary,
    Detail,
}

impl View {
    fn from_byte(byte: u8) -> Option<Self> {
        [Self::Hidden, Self::Summary, Self::Detail]
            .into_iter()
            .find(|view| *view as u8 == byte)
    }
}

pub struct ViewSender {
    socket: UnixDatagram,
    receiver: SocketAddr,
}

impl ViewSender {
    pub fn new() -> io::Result<Self> {
        let socket = UnixDatagram::unbound()?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            receiver: address()?,
        })
    }

    pub fn send(&self, view: View) -> io::Result<()> {
        match self.socket.send_to_addr(&[view as u8], &self.receiver) {
            Err(error) if error.kind() != ErrorKind::ConnectionRefused => Err(error),
            _ => Ok(()),
        }
    }
}

pub struct ViewReceiver(UnixDatagram);

impl ViewReceiver {
    pub fn bind() -> io::Result<Self> {
        let socket = UnixDatagram::bind_addr(&address()?)?;
        socket.set_nonblocking(true)?;
        Ok(Self(socket))
    }

    pub fn latest(&self) -> io::Result<Option<View>> {
        let mut latest = None;
        let mut byte = [0];
        loop {
            match self.0.recv(&mut byte) {
                Ok(_) => latest = View::from_byte(byte[0]).or(latest),
                Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(latest),
                Err(error) => return Err(error),
            }
        }
    }
}

impl AsFd for ViewReceiver {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

fn address() -> io::Result<SocketAddr> {
    SocketAddr::from_abstract_name("disturbar")
}

#[cfg(test)]
mod tests {
    use super::View;

    #[test]
    fn views_survive_the_wire_format() {
        for view in [View::Hidden, View::Summary, View::Detail] {
            assert_eq!(View::from_byte(view as u8), Some(view));
        }
        assert_eq!(View::from_byte(3), None);
    }
}
