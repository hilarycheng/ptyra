//! 每個 Helper 獨佔一個無名 Job。建立程序時已經加入，避免啟動後先綁定嘅競態。
use super::*;
use windows_sys::Win32::{
    Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation},
    System::{
        JobObjects::*,
        Threading::{
            CREATE_NO_WINDOW, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST,
        },
    },
};

pub(super) fn start(plan: &mut Plan, stdio: [OwnedHandle; 3]) -> io::Result<(Child, OwnedHandle)> {
    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    let handles = stdio.each_ref().map(AsRawHandle::as_raw_handle);
    [
        startup.StartupInfo.hStdInput,
        startup.StartupInfo.hStdOutput,
        startup.StartupInfo.hStdError,
    ] = handles;
    let mut process = PROCESS_INFORMATION::default();
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: 無名 Job 不可繼承。只有三個即將移交嘅 pipe 端可以繼承；
    // attribute list、handle 陣列、已驗證嘅 UTF-16 緩衝維持到同步呼叫完成。
    unsafe {
        let raw = CreateJobObjectW(null(), null());
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = OwnedHandle::from_raw_handle(raw);
        if SetInformationJobObject(
            raw,
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of_val(&limits) as u32,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut bytes = 0;
        InitializeProcThreadAttributeList(null_mut(), 2, 0, &mut bytes);
        if bytes == 0 || bytes > 65536 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut storage = vec![0usize; bytes.div_ceil(size_of::<usize>())];
        if InitializeProcThreadAttributeList(storage.as_mut_ptr().cast(), 2, 0, &mut bytes) == 0 {
            return Err(io::Error::last_os_error());
        }
        let list = Attributes { storage };
        for (key, values) in [
            (PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &handles[..]),
            (PROC_THREAD_ATTRIBUTE_JOB_LIST, std::slice::from_ref(&raw)),
        ] {
            if UpdateProcThreadAttribute(
                list.pointer(),
                0,
                key as usize,
                values.as_ptr().cast(),
                size_of_val(values),
                null_mut(),
                null(),
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        startup.lpAttributeList = list.pointer();
        for handle in handles {
            if SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) == 0 {
                return Err(io::Error::last_os_error());
            }
        }
        if CreateProcessW(
            plan.program.as_ptr(),
            plan.command_line.as_mut_ptr(),
            null(),
            null(),
            1,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW,
            plan.environment.as_ptr().cast(),
            plan.cwd.as_ptr(),
            &startup.StartupInfo,
            &mut process,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        drop(OwnedHandle::from_raw_handle(process.hThread));
        Ok((
            Child {
                _handle: OwnedHandle::from_raw_handle(process.hProcess),
                id: process.dwProcessId,
            },
            job,
        ))
    }
}

use super::transport::PipeIo;

pub(super) struct Session {
    job: Option<OwnedHandle>,
    pipe: pipe::Buffer<8>,
    seq: u32,
}
impl Session {
    pub(super) fn terminate(&mut self) {
        self.job.take();
    }
    fn exchange(&mut self, bytes: Option<&[u8]>, timeout: u32) -> io::Result<usize> {
        if self.pipe.pending_event().is_some() {
            return Err(io::ErrorKind::NotConnected.into());
        }
        if let Some(n) = self.pipe.start(bytes)? {
            return Ok(n);
        }
        // SAFETY: 借用本 session 嘅完成事件。逾時會取消並由 Operation 回收。
        if unsafe { WaitForSingleObject(self.pipe.event().as_raw_handle(), timeout) } != 0 {
            self.pipe.cancel()?;
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.pipe
            .complete()?
            .ok_or(io::ErrorKind::WouldBlock.into())
    }
    fn expect(&mut self, expected: [u8; 4], timeout: u32) -> io::Result<()> {
        let n = self.exchange(None, timeout)?;
        if self.pipe.data()[..n] != expected {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }
    pub(super) fn resize(&mut self, size: PtySize) -> io::Result<()> {
        self.seq = self.seq.checked_add(1).ok_or(io::ErrorKind::InvalidData)?;
        let mut msg = [0u8; 8];
        let seq = self.seq.to_le_bytes();
        msg[..4].copy_from_slice(&seq);
        msg[4..6].copy_from_slice(&size.rows.to_le_bytes());
        msg[6..].copy_from_slice(&size.columns.to_le_bytes());
        if self.exchange(Some(&msg), 250)? != msg.len() {
            return Err(io::ErrorKind::WriteZero.into());
        }
        self.expect(seq, 250)
    }
}

pub(super) fn connect(
    mut plan: Plan,
    path: &Path,
    r: &PtySpawnRequest<'_>,
) -> io::Result<(Spawned<Native>, Session)> {
    if !path.is_absolute() || !path.is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let invalid = || io::Error::from(io::ErrorKind::InvalidInput);
    let program = Path::new(r.program);
    let bin = program.parent().ok_or_else(invalid)?;
    if !bin.join("msys-2.0.dll").is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let wide = |s: &OsStr| s.encode_wide().chain([0]).collect::<Vec<_>>();
    let helper = path.as_os_str();
    if helper.encode_wide().any(|u| u == 0 || u == 34) {
        return Err(invalid());
    }
    // 只以已選定嘅 MSYS bin 作載入目錄；shell 自行 chdir 到要求嘅工作目錄。
    plan.cwd = wide(bin.as_os_str());
    plan.program = wide(helper);
    let mut line = vec![34];
    line.extend(helper.encode_wide());
    line.extend(format!("\" ptyra-1-control {} {}", r.size.rows, r.size.columns).encode_utf16());
    for arg in [r.cwd.as_os_str(), r.program]
        .into_iter()
        .chain(r.args.iter().map(OsString::as_os_str))
    {
        let text = arg.to_str().ok_or_else(invalid)?;
        if line.len() + 2 + 2 * text.len() >= MAX_COMMAND_UNITS {
            return Err(invalid());
        }
        line.extend([32, 120]);
        for &byte in text.as_bytes() {
            let digits = b"0123456789abcdef";
            line.push(digits[(byte >> 4) as usize] as u16);
            line.push(digits[(byte & 15) as usize] as u16);
        }
    }
    line.push(0);
    plan.command_line = line;
    let (stdin, input) = pipe::pair(false)?;
    let (output, stdout) = pipe::pair(true)?;
    let (host, control) = pipe::control_pair()?;
    let pipe = pipe::Buffer::new(host)?;
    let (child, job) = start(&mut plan, [stdin, stdout, control])?;
    let mut session = Session {
        job: Some(job),
        pipe,
        seq: 0,
    };
    session.expect(*b"PTY1", 4000)?;
    Ok((
        Spawned {
            tab: r.tab,
            child: Some(child),
            input: Some(input),
            output: Some(output),
            console: None,
            console_input: None,
            console_output: None,
        },
        session,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_pty_selection_rejects_wrong_protocol() {
        use std::io::Write;
        let (host, peer) = pipe::control_pair().unwrap();
        let mut session = Session {
            job: None,
            pipe: pipe::Buffer::new(host).unwrap(),
            seq: 0,
        };
        let mut file = std::fs::File::from(peer);
        file.write_all(b"PTY0").unwrap();
        assert_eq!(
            session.expect(*b"PTY1", 1000).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn msys_shutdown_job_closes_on_last_parent_handle() {
        let (cmd, _) = default_shell().unwrap();
        let mut plan = prepare(
            Request {
                tab: TabId(1),
                program: cmd.as_os_str().encode_wide().collect(),
                cwd: cmd.parent().unwrap().as_os_str().encode_wide().collect(),
                args: vec!["/d".encode_utf16().collect(), "/q".encode_utf16().collect()],
                environment: vec![],
                size: PtySize {
                    rows: 24,
                    columns: 80,
                },
            },
            |a, b| a.cmp(b),
        )
        .unwrap();
        let (input, _writer) = pipe::pair(false).unwrap();
        let (_reader, output) = pipe::pair(true).unwrap();
        let err = output.try_clone().unwrap();
        let (child, job) = start(&mut plan, [input, output, err]).unwrap();
        assert!(child.try_wait().unwrap().is_none());
        drop(job);
        // SAFETY: 只等自己擁有嘅程序 handle，設有硬限期。
        assert_eq!(
            unsafe { WaitForSingleObject(child._handle.as_raw_handle(), 3000) },
            0
        );
        assert!(child.try_wait().unwrap().is_some());
    }
}
