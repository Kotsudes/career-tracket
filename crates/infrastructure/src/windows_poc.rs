use career_application::{AutoStartService, NotificationService, PlatformError};
use std::path::Path;

/// In-memory substitute: tests never write any Windows registry key.
#[derive(Default)]
pub struct AutoStartPreview {
    value: std::sync::Mutex<Option<String>>,
}

impl AutoStartService for AutoStartPreview {
    fn command(&self, executable: &Path) -> Result<String, PlatformError> {
        let value = executable
            .to_str()
            .ok_or_else(|| PlatformError::new("Non-Unicode executable path"))?;
        if !executable.is_absolute()
            || value.contains(['"', '\r', '\n', '\0'])
            || executable
                .extension()
                .is_none_or(|ext| !ext.eq_ignore_ascii_case("exe"))
        {
            return Err(PlatformError::new(
                "Expected an absolute .exe path without quotes or control characters",
            ));
        }
        Ok(format!("\"{value}\" --background"))
    }

    fn current(&self) -> Result<Option<String>, PlatformError> {
        Ok(self
            .value
            .lock()
            .map_err(|error| PlatformError::new(error.to_string()))?
            .clone())
    }

    fn enable(&self, executable: &Path) -> Result<(), PlatformError> {
        let command = self.command(executable)?;
        *self
            .value
            .lock()
            .map_err(|error| PlatformError::new(error.to_string()))? = Some(command);
        Ok(())
    }

    fn disable(&self) -> Result<(), PlatformError> {
        *self
            .value
            .lock()
            .map_err(|error| PlatformError::new(error.to_string()))? = None;
        Ok(())
    }
}

/// Explicit opt-in only. This adapter can touch exactly one HKCU Run value.
#[cfg(windows)]
pub struct WindowsAutoStart;

#[cfg(windows)]
impl AutoStartService for WindowsAutoStart {
    fn command(&self, executable: &Path) -> Result<String, PlatformError> {
        AutoStartPreview::default().command(executable)
    }

    fn current(&self) -> Result<Option<String>, PlatformError> {
        let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
            .map_err(|error| PlatformError::new(error.to_string()))?;
        match key.get_value("CareerTracker") {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(PlatformError::new(error.to_string())),
        }
    }

    fn enable(&self, executable: &Path) -> Result<(), PlatformError> {
        let command = self.command(executable)?;
        let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey_with_flags(
                r"Software\Microsoft\Windows\CurrentVersion\Run",
                winreg::enums::KEY_SET_VALUE,
            )
            .map_err(|error| PlatformError::new(error.to_string()))?;
        key.set_value("CareerTracker", &command)
            .map_err(|error| PlatformError::new(error.to_string()))
    }

    fn disable(&self) -> Result<(), PlatformError> {
        let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey_with_flags(
                r"Software\Microsoft\Windows\CurrentVersion\Run",
                winreg::enums::KEY_SET_VALUE,
            )
            .map_err(|error| PlatformError::new(error.to_string()))?;
        match key.delete_value("CareerTracker") {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(PlatformError::new(error.to_string())),
        }
    }
}

/// Requires an installed shortcut registering this exact AUMID, validated manually.
pub struct WindowsNotification;

impl NotificationService for WindowsNotification {
    fn show(&self, title: &str, body: &str) -> Result<(), PlatformError> {
        #[cfg(windows)]
        {
            notify_rust::Notification::new()
                .app_id("CareerTracker.Phase0")
                .summary(title)
                .body(body)
                .show()
                .map_err(|error| PlatformError::new(error.to_string()))?;
            Ok(())
        }
        #[cfg(not(windows))]
        {
            let _ = (title, body);
            Err(PlatformError::new("Windows only"))
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn quotes_autostart_without_touching_registry() -> Result<(), PlatformError> {
        let preview = AutoStartPreview::default();
        assert_eq!(
            preview.command(Path::new(
                r"C:\Program Files\Career Tracker\career-tracker.exe"
            ))?,
            r#""C:\Program Files\Career Tracker\career-tracker.exe" --background"#
        );
        for invalid in [
            "relative.exe",
            r#"C:\bad"path.exe"#,
            "C:\\bad\n.exe",
            r"C:\script.cmd",
        ] {
            assert!(preview.command(Path::new(invalid)).is_err());
        }
        let path = Path::new(r"C:\Program Files\Career Tracker\career-tracker.exe");
        assert_eq!(preview.current()?, None);
        preview.enable(path)?;
        assert_eq!(preview.current()?, Some(preview.command(path)?));
        assert!(preview.enable(Path::new("relative.exe")).is_err());
        assert_eq!(preview.current()?, Some(preview.command(path)?));
        preview.disable()?;
        preview.disable()?;
        assert_eq!(preview.current()?, None);
        Ok(())
    }
}
