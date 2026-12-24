use std::io::{self, ErrorKind, Read};
use std::os::fd::{AsFd, BorrowedFd};
use std::process::{Child, ChildStdout, Command, Stdio};

use rustix::io::ioctl_fionbio;

struct Running {
    child: Child,
    stdout: ChildStdout,
    output: Vec<u8>,
}

pub struct Probe {
    command: Command,
    running: Option<Running>,
}

impl Probe {
    pub fn new(program: &str, args: &[&str]) -> Self {
        let mut command = Command::new(program);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        Self {
            command,
            running: None,
        }
    }

    pub fn start(&mut self) {
        if self.running.is_some() {
            return;
        }
        match self.spawn() {
            Ok(running) => self.running = Some(running),
            Err(error) => eprintln!("disturbar: run {:?}: {error}", self.command.get_program()),
        }
    }

    fn spawn(&mut self) -> io::Result<Running> {
        let mut child = self.command.spawn()?;
        let stdout = child.stdout.take().ok_or(ErrorKind::BrokenPipe)?;
        ioctl_fionbio(&stdout, true)?;
        Ok(Running {
            child,
            stdout,
            output: Vec::new(),
        })
    }

    pub fn finish(&mut self) -> io::Result<Option<String>> {
        let Some(running) = &mut self.running else {
            return Ok(None);
        };
        match running.stdout.read_to_end(&mut running.output) {
            Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(None),
            result => result?,
        };
        running.child.wait()?;
        let output = String::from_utf8_lossy(&running.output).into_owned();
        self.running = None;
        Ok(Some(output))
    }

    pub fn fd(&self) -> Option<BorrowedFd<'_>> {
        self.running.as_ref().map(|running| running.stdout.as_fd())
    }
}

#[cfg(test)]
mod tests {
    use rustix::event::{PollFd, PollFlags, poll};

    use super::Probe;

    fn output_of(probe: &mut Probe) -> String {
        probe.start();
        loop {
            if let Some(output) = probe.finish().unwrap() {
                return output;
            }
            let fd = probe.fd().unwrap();
            poll(&mut [PollFd::from_borrowed_fd(fd, PollFlags::IN)], None).unwrap();
        }
    }

    #[test]
    fn collects_output_across_partial_reads_and_restarts() {
        let mut probe = Probe::new("sh", &["-c", "printf one; sleep 0.05; printf two"]);
        assert_eq!(output_of(&mut probe), "onetwo");
        assert_eq!(output_of(&mut probe), "onetwo");
    }

    #[test]
    fn missing_program_leaves_probe_idle() {
        let mut probe = Probe::new("disturbar-missing-program", &[]);
        probe.start();
        assert!(probe.fd().is_none());
        assert_eq!(probe.finish().unwrap(), None);
    }
}
