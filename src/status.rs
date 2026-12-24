use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::time::{Duration, Instant};

use chrono::Local;

use crate::battery::{self, Battery};
use crate::canvas::{BarText, Frame};
use crate::hyprland::{Events, Hyprland, Workspaces};
use crate::probe::Probe;
use crate::view::View;
use crate::volume::{self, Volume};
use crate::{memory, song};

const REFRESH_INTERVAL: Duration = Duration::from_millis(300);
const DEFAULT_SINK: &str = "@DEFAULT_AUDIO_SINK@";

pub struct Status {
    view: View,
    next_refresh: Instant,
    hyprland: Option<Hyprland>,
    events: Option<Events>,
    workspaces: Workspaces,
    used_memory_gib: Option<f64>,
    battery: Option<Battery>,
    volume_probe: Probe,
    volume: Option<Volume>,
    sink_probe: Probe,
    sink: Option<String>,
    song_probe: Probe,
    song: Option<String>,
}

impl Status {
    pub fn new() -> Self {
        Self {
            view: View::Hidden,
            next_refresh: Instant::now(),
            hyprland: Hyprland::from_env(),
            events: None,
            workspaces: Workspaces::default(),
            used_memory_gib: None,
            battery: None,
            volume_probe: Probe::new("wpctl", &["get-volume", DEFAULT_SINK]),
            volume: None,
            sink_probe: Probe::new("wpctl", &["inspect", DEFAULT_SINK]),
            sink: None,
            song_probe: Probe::new("mukke", &["status", "--json"]),
            song: None,
        }
    }

    pub fn set_view(&mut self, view: View) {
        self.view = view;
        self.next_refresh = Instant::now();
        if view == View::Hidden {
            self.events = None;
        }
    }

    pub fn update(&mut self) -> io::Result<()> {
        if let Some(output) = self.volume_probe.finish()? {
            self.volume = Volume::parse(&output);
        }
        if let Some(output) = self.sink_probe.finish()? {
            self.sink = volume::parse_sink(&output);
        }
        if let Some(output) = self.song_probe.finish()? {
            self.song = song::parse(&output);
        }
        if self.view == View::Hidden {
            return Ok(());
        }

        let refresh_due = Instant::now() >= self.next_refresh;
        if refresh_due {
            self.refresh();
        }
        if let Err(error) = self.update_workspaces(refresh_due) {
            eprintln!("disturbar: hyprland: {error}");
            self.events = None;
        }
        Ok(())
    }

    pub fn timeout(&self) -> Option<Duration> {
        (self.view != View::Hidden)
            .then(|| self.next_refresh.saturating_duration_since(Instant::now()))
    }

    pub fn fds(&self) -> impl Iterator<Item = BorrowedFd<'_>> {
        [&self.volume_probe, &self.sink_probe, &self.song_probe]
            .into_iter()
            .filter_map(Probe::fd)
            .chain(self.events.as_ref().map(Events::as_fd))
    }

    pub fn frame(&self, output: &str) -> Frame {
        let detail = match self.view {
            View::Hidden => return Frame::Hidden,
            View::Summary => false,
            View::Detail => true,
        };
        Frame::Bar(BarText {
            left: self.workspaces.label(output),
            center: self.song.clone().unwrap_or_default(),
            right: [
                memory::label(self.used_memory_gib),
                battery::label(self.battery.as_ref(), detail),
                volume::label(self.volume.as_ref(), self.sink.as_deref(), detail),
                Local::now()
                    .format("%a %d %b %H:%M")
                    .to_string()
                    .to_uppercase(),
            ]
            .join("  "),
        })
    }

    fn refresh(&mut self) {
        self.next_refresh = Instant::now() + REFRESH_INTERVAL;
        self.used_memory_gib = memory::read_used_gib();
        self.battery = Battery::read();
        self.volume_probe.start();
        self.song_probe.start();
        if self.view == View::Detail {
            self.sink_probe.start();
        }
    }

    fn update_workspaces(&mut self, refresh_due: bool) -> io::Result<()> {
        let Some(hyprland) = &self.hyprland else {
            return Ok(());
        };
        let changed = match &mut self.events {
            Some(events) => events.drain()?,
            None if refresh_due => {
                self.events = Some(hyprland.subscribe()?);
                true
            }
            None => false,
        };
        if changed {
            self.workspaces = hyprland.workspaces()?;
        }
        Ok(())
    }
}
