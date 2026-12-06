//! Windows instance guard and same-user, local-only named pipe.
//! Unsafe is confined to token/SDDL/kernel handles. Every allocation and handle
//! has one owner; buffers remain aligned and live for the duration of API calls.
use std::{io, ptr};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LocalFree},
    Security::{
        Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        },
        GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
    },
    System::Threading::{CreateMutexW, GetCurrentProcess, OpenProcessToken},
};

struct OwnedHandle(HANDLE);
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns a valid kernel handle and closes it once.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

struct LocalAllocation(*mut core::ffi::c_void);
impl Drop for LocalAllocation {
    fn drop(&mut self) {
        // SAFETY: pointer was allocated by a successful SID/SDDL conversion.
        unsafe {
            LocalFree(self.0);
        }
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

fn current_sid() -> io::Result<String> {
    // SAFETY: out pointers and aligned TOKEN_USER buffer remain valid throughout
    // each call. ConvertSidToStringSidW returns a null-terminated allocation.
    unsafe {
        let mut token = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = OwnedHandle(token);
        let mut length = 0;
        GetTokenInformation(token.0, TokenUser, ptr::null_mut(), 0, &mut length);
        if length == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buffer = vec![0u64; (length as usize).div_ceil(8)];
        if GetTokenInformation(
            token.0,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            length,
            &mut length,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let mut text = ptr::null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut text) == 0 {
            return Err(io::Error::last_os_error());
        }
        let _allocation = LocalAllocation(text.cast());
        let mut count = 0;
        while *text.add(count) != 0 {
            count += 1;
        }
        String::from_utf16(std::slice::from_raw_parts(text, count)).map_err(io::Error::other)
    }
}

/// Kept on the creating thread until process exit. Dropping recovers after crash.
pub struct WindowsInstance {
    _mutex: OwnedHandle,
    pipe: String,
    primary: bool,
    sid: String,
}

impl WindowsInstance {
    pub fn acquire() -> io::Result<Self> {
        Self::named("CareerTracker.Phase0")
    }

    fn named(namespace: &str) -> io::Result<Self> {
        let sid = current_sid()?;
        let descriptor_text = wide(&format!("D:P(A;;GA;;;{sid})"));
        let mut descriptor = ptr::null_mut();
        // SAFETY: valid null-terminated SDDL input and live output pointer.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                descriptor_text.as_ptr(),
                1,
                &mut descriptor,
                ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let _allocation = LocalAllocation(descriptor);
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        // Global gives the specified per-user scope across Windows sessions;
        // the SID DACL still excludes other users. Mutexes need no global-map privilege.
        let name = wide(&format!("Global\\{namespace}.{sid}"));
        // SAFETY: the name and descriptor live through this call; handle is owned.
        let mutex = unsafe { CreateMutexW(&attributes, 0, name.as_ptr()) };
        if mutex.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: read immediately following successful CreateMutexW as required.
        let primary = unsafe { GetLastError() } != ERROR_ALREADY_EXISTS;
        Ok(Self {
            _mutex: OwnedHandle(mutex),
            pipe: format!(r"\\.\pipe\{namespace}.{sid}"),
            primary,
            sid,
        })
    }

    pub fn is_primary(&self) -> bool {
        self.primary
    }
    pub fn pipe_name(&self) -> &str {
        &self.pipe
    }

    /// Call while entered in a Tokio runtime, before accepting second launches.
    pub fn server(&self, first: bool) -> io::Result<NamedPipeServer> {
        let text = wide(&format!("D:P(A;;GA;;;{})", self.sid));
        let mut descriptor = ptr::null_mut();
        // SAFETY: SDDL and output pointer are valid; allocation freed below.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                1,
                &mut descriptor,
                ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let _allocation = LocalAllocation(descriptor);
        let mut attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        // SAFETY: Tokio passes attributes synchronously to CreateNamedPipeW;
        // the descriptor outlives that call. Only this SID gets access.
        unsafe {
            ServerOptions::new()
                .first_pipe_instance(first)
                .reject_remote_clients(true)
                .create_with_security_attributes_raw(
                    &self.pipe,
                    (&mut attributes as *mut SECURITY_ATTRIBUTES).cast(),
                )
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstanceCommand {
    Show,
    NewApplication,
}

impl InstanceCommand {
    fn byte(self) -> u8 {
        match self {
            Self::Show => 1,
            Self::NewApplication => 2,
        }
    }
    fn parse(value: u8) -> io::Result<Self> {
        match value {
            1 => Ok(Self::Show),
            2 => Ok(Self::NewApplication),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Unknown IPC command",
            )),
        }
    }
}

pub async fn receive(server: &mut NamedPipeServer) -> io::Result<InstanceCommand> {
    server.connect().await?;
    let mut buffer = [0u8; 1];
    // A client cannot hold the only server indefinitely.
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        server.read_exact(&mut buffer).await?;
        InstanceCommand::parse(buffer[0])
    })
    .await
    .map_err(|error| io::Error::new(io::ErrorKind::TimedOut, error))?
}

pub async fn forward(pipe: &str, command: InstanceCommand) -> io::Result<()> {
    let mut last_error = io::Error::new(io::ErrorKind::TimedOut, "Primary instance unavailable");
    for _ in 0..40 {
        match ClientOptions::new().open(pipe) {
            Ok(mut client) => {
                client.write_all(&[command.byte()]).await?;
                return Ok(());
            }
            Err(error) => last_error = error,
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    Err(last_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn exclusive_recovery_and_validated_ipc() -> io::Result<()> {
        let namespace = format!("CareerTracker.Test.{}", std::process::id());
        let first = WindowsInstance::named(&namespace)?;
        assert!(first.is_primary());
        let second = WindowsInstance::named(&namespace)?;
        assert!(!second.is_primary());
        let mut server = first.server(true)?;
        let (sent, received) = tokio::join!(
            forward(first.pipe_name(), InstanceCommand::NewApplication),
            receive(&mut server)
        );
        sent?;
        assert_eq!(received?, InstanceCommand::NewApplication);
        assert!(InstanceCommand::parse(0).is_err());
        assert!(InstanceCommand::parse(255).is_err());
        drop(server);
        drop(second);
        drop(first);
        assert!(WindowsInstance::named(&namespace)?.is_primary());
        Ok(())
    }

    #[tokio::test]
    async fn malformed_and_silent_clients_cannot_block_following_commands() -> io::Result<()> {
        let namespace = format!("CareerTracker.InvalidClient.{}", std::process::id());
        let instance = WindowsInstance::named(&namespace)?;
        let mut server = instance.server(true)?;
        let mut client = ClientOptions::new().open(instance.pipe_name())?;
        client.write_all(&[255]).await?;
        assert_eq!(
            receive(&mut server)
                .await
                .expect_err("Invalid byte accepted")
                .kind(),
            io::ErrorKind::InvalidInput
        );
        drop(client);
        drop(server);
        let mut server = instance.server(false)?;
        let silent = ClientOptions::new().open(instance.pipe_name())?;
        assert_eq!(
            receive(&mut server)
                .await
                .expect_err("Silent client accepted")
                .kind(),
            io::ErrorKind::TimedOut
        );
        drop(silent);
        drop(server);
        let mut server = instance.server(false)?;
        let (sent, received) = tokio::join!(
            forward(instance.pipe_name(), InstanceCommand::Show),
            receive(&mut server)
        );
        sent?;
        assert_eq!(received?, InstanceCommand::Show);
        Ok(())
    }
}
