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

#[cfg(test)]
mod tests {
    use super::*;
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
