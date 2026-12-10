//! 只供隔離 probe 使用：固定 modes／UTF-8，輸出丟棄，並非 Ptyra runtime adapter。
//!
//! `run(args)` 會啟動目前 executable；caller 必須識別該組 args，呼叫 `client()` 後退出。
//! IO 取消無法確認時會終止目前 process；唔應嵌入互動 app 嘅主 process。

use std::io;

mod native;
pub use native::{client, run};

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
