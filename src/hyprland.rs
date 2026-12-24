use std::env;
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

use serde::Deserialize;
use serde::de::DeserializeOwned;

#[derive(Deserialize)]
struct Monitor {
    name: String,
    #[serde(rename = "activeWorkspace")]
    active_workspace: WorkspaceId,
}

#[derive(Deserialize)]
struct WorkspaceId {
    id: i64,
}

#[derive(Deserialize)]
struct Workspace {
    id: i64,
    monitor: Option<String>,
}

#[derive(Default)]
pub struct Workspaces {
    monitors: Vec<Monitor>,
    workspaces: Vec<Workspace>,
}

impl Workspaces {
    pub fn label(&self, output: &str) -> String {
        let Some(monitor) = self.monitors.iter().find(|monitor| monitor.name == output) else {
            return String::new();
        };
        let active = monitor.active_workspace.id;
        let mut ids: Vec<i64> = self
            .workspaces
            .iter()
            .filter(|workspace| workspace.monitor.as_deref() == Some(output))
            .map(|workspace| workspace.id)
            .filter(|id| *id > 0)
            .chain([active])
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids.iter()
            .map(|id| {
                if *id == active {
                    format!("[{id}]")
                } else {
                    id.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

pub struct Hyprland {
    directory: PathBuf,
}

impl Hyprland {
    pub fn from_env() -> Option<Self> {
        let runtime = env::var_os("XDG_RUNTIME_DIR")?;
        let signature = env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
        Some(Self {
            directory: PathBuf::from(runtime).join("hypr").join(signature),
        })
    }

    pub fn workspaces(&self) -> io::Result<Workspaces> {
        Ok(Workspaces {
            monitors: self.request("j/monitors")?,
            workspaces: self.request("j/workspaces")?,
        })
    }

    pub fn subscribe(&self) -> io::Result<Events> {
        let stream = UnixStream::connect(self.directory.join(".socket2.sock"))?;
        stream.set_nonblocking(true)?;
        Ok(Events(stream))
    }

    fn request<T: DeserializeOwned>(&self, command: &str) -> io::Result<T> {
        let mut stream = UnixStream::connect(self.directory.join(".socket.sock"))?;
        stream.write_all(command.as_bytes())?;
        let mut reply = Vec::new();
        stream.read_to_end(&mut reply)?;
        Ok(serde_json::from_slice(&reply)?)
    }
}

pub struct Events(UnixStream);

impl Events {
    pub fn drain(&mut self) -> io::Result<bool> {
        let mut received = false;
        let mut chunk = [0; 4096];
        loop {
            match self.0.read(&mut chunk) {
                Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
                Ok(_) => received = true,
                Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(received),
                Err(error) => return Err(error),
            }
        }
    }
}

impl AsFd for Events {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

#[cfg(test)]
mod tests {
    use super::Workspaces;

    fn workspaces() -> Workspaces {
        Workspaces {
            monitors: serde_json::from_str(
                r#"[{"name":"DP-1","activeWorkspace":{"id":2,"name":"2"}},
                    {"name":"HDMI-A-1","activeWorkspace":{"id":7,"name":"7"}}]"#,
            )
            .unwrap(),
            workspaces: serde_json::from_str(
                r#"[{"id":4,"monitor":"DP-1"},{"id":2,"monitor":"DP-1"},
                    {"id":-98,"monitor":"DP-1"},{"id":9,"monitor":null}]"#,
            )
            .unwrap(),
        }
    }

    #[test]
    fn labels_sorted_workspaces_of_the_output() {
        assert_eq!(workspaces().label("DP-1"), "[2] 4");
    }

    #[test]
    fn always_shows_the_active_workspace() {
        assert_eq!(workspaces().label("HDMI-A-1"), "[7]");
    }

    #[test]
    fn unknown_output_has_no_label() {
        assert_eq!(workspaces().label("DP-2"), "");
    }
}
