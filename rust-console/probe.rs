use std::io;

#[derive(Clone, Copy, Debug)]
pub struct Report {
    pub host_pid: u32,
    pub client_pid: u32,
    pub connected: bool,
    pub mode_calls: u32,
    pub disconnected: bool,
    pub client_exit: u32,
}

impl Report {
    pub fn verify(&self, expected_host: u32) -> io::Result<()> {
        if expected_host == 0
            || self.host_pid != expected_host
            || self.client_pid == 0
            || self.client_pid == self.host_pid
            || !self.connected
            || self.mode_calls < 2
            || !self.disconnected
            || self.client_exit != 0
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "缺少 Rust host／原生 client 接入證據",
            ));
        }
        Ok(())
    }
}
