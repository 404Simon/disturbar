use std::fs::File;
use std::io::{ErrorKind, Write};
use std::os::fd::{AsFd, BorrowedFd};

use anyhow::Context;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::{MemfdFlags, memfd_create};
use rustix::io::retry_on_intr;
use wayland_client::backend::WaylandError;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_output, wl_region, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, delegate_noop};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

use crate::canvas::{Canvas, Frame};
use crate::status::Status;
use crate::view::ViewReceiver;

const HEIGHT: u32 = 24;
const MARGIN_TOP: i32 = 16;
const MARGIN_SIDE: i32 = 20;
const BYTES_PER_PIXEL: u32 = 4;

pub fn run() -> anyhow::Result<()> {
    let views = ViewReceiver::bind().context("bind view socket")?;
    let connection = Connection::connect_to_env().context("connect to wayland")?;
    let (globals, mut queue) = registry_queue_init::<Bar>(&connection)?;
    let handle = queue.handle();

    let mut bar = Bar {
        compositor: globals.bind(&handle, 4..=6, ())?,
        shm: globals.bind(&handle, 1..=1, ())?,
        layer_shell: globals.bind(&handle, 1..=4, ())?,
        handle,
        monitors: Vec::new(),
    };
    for global in globals.contents().clone_list() {
        if global.interface == wl_output::WlOutput::interface().name {
            bar.add_monitor(globals.registry(), global.name, global.version);
        }
    }

    let mut status = Status::new();
    loop {
        queue.dispatch_pending(&mut bar)?;
        if let Some(view) = views.latest()? {
            status.set_view(view);
        }
        status.update()?;
        bar.draw(&status)?;
        connection.flush()?;

        let Some(events) = queue.prepare_read() else {
            continue;
        };
        wait(&[events.connection_fd(), views.as_fd()], &status)?;
        match events.read() {
            Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {}
            result => drop(result?),
        }
    }
}

fn wait(fds: &[BorrowedFd<'_>], status: &Status) -> anyhow::Result<()> {
    let mut fds: Vec<PollFd<'_>> = fds
        .iter()
        .copied()
        .chain(status.fds())
        .map(|fd| PollFd::from_borrowed_fd(fd, PollFlags::IN))
        .collect();
    let timeout = status.timeout().map(Timespec::try_from).transpose()?;
    retry_on_intr(|| poll(&mut fds, timeout.as_ref()))?;
    Ok(())
}

struct Bar {
    compositor: wl_compositor::WlCompositor,
    shm: wl_shm::WlShm,
    layer_shell: zwlr_layer_shell_v1::ZwlrLayerShellV1,
    handle: QueueHandle<Self>,
    monitors: Vec<Monitor>,
}

struct Monitor {
    global_name: u32,
    output: wl_output::WlOutput,
    output_name: String,
    surface: wl_surface::WlSurface,
    layer_surface: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    size: Option<(u32, u32)>,
    drawn: Option<Frame>,
}

impl Bar {
    fn add_monitor(&mut self, registry: &wl_registry::WlRegistry, global_name: u32, version: u32) {
        let output: wl_output::WlOutput =
            registry.bind(global_name, version.min(4), &self.handle, global_name);
        let surface = self.compositor.create_surface(&self.handle, ());
        let layer_surface = self.layer_shell.get_layer_surface(
            &surface,
            Some(&output),
            zwlr_layer_shell_v1::Layer::Overlay,
            "disturbar".to_owned(),
            &self.handle,
            global_name,
        );
        layer_surface.set_anchor(
            zwlr_layer_surface_v1::Anchor::Top
                | zwlr_layer_surface_v1::Anchor::Left
                | zwlr_layer_surface_v1::Anchor::Right,
        );
        layer_surface.set_margin(MARGIN_TOP, MARGIN_SIDE, 0, MARGIN_SIDE);
        layer_surface.set_size(0, HEIGHT);

        let click_through = self.compositor.create_region(&self.handle, ());
        surface.set_input_region(Some(&click_through));
        click_through.destroy();
        surface.commit();

        self.monitors.push(Monitor {
            global_name,
            output,
            output_name: String::new(),
            surface,
            layer_surface,
            size: None,
            drawn: None,
        });
    }

    fn remove_monitor(&mut self, global_name: u32) {
        self.monitors
            .extract_if(.., |monitor| monitor.global_name == global_name)
            .for_each(Monitor::destroy);
    }

    fn monitor_mut(&mut self, global_name: u32) -> Option<&mut Monitor> {
        self.monitors
            .iter_mut()
            .find(|monitor| monitor.global_name == global_name)
    }

    fn draw(&mut self, status: &Status) -> anyhow::Result<()> {
        for monitor in &mut self.monitors {
            let Some((width, height)) = monitor.size else {
                continue;
            };
            let frame = status.frame(&monitor.output_name);
            if monitor.drawn.as_ref() == Some(&frame) {
                continue;
            }
            let canvas = Canvas::render(width as usize, height as usize, &frame);
            let buffer = create_buffer(&self.shm, &self.handle, width, height, &canvas)
                .context("create shm buffer")?;
            monitor.surface.attach(Some(&buffer), 0, 0);
            monitor
                .surface
                .damage_buffer(0, 0, width.cast_signed(), height.cast_signed());
            monitor.surface.commit();
            monitor.drawn = Some(frame);
        }
        Ok(())
    }
}

impl Monitor {
    fn destroy(self) {
        self.layer_surface.destroy();
        self.surface.destroy();
        if self.output.version() >= wl_output::REQ_RELEASE_SINCE {
            self.output.release();
        }
    }
}

fn create_buffer(
    shm: &wl_shm::WlShm,
    handle: &QueueHandle<Bar>,
    width: u32,
    height: u32,
    canvas: &Canvas,
) -> anyhow::Result<wl_buffer::WlBuffer> {
    let bytes = canvas.as_bytes();
    let mut file = File::from(memfd_create("disturbar-bar", MemfdFlags::CLOEXEC)?);
    file.write_all(bytes)?;
    let pool = shm.create_pool(file.as_fd(), bytes.len().try_into()?, handle, ());
    let buffer = pool.create_buffer(
        0,
        width.cast_signed(),
        height.cast_signed(),
        (width * BYTES_PER_PIXEL).cast_signed(),
        wl_shm::Format::Argb8888,
        handle,
        (),
    );
    pool.destroy();
    Ok(buffer)
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Bar {
    fn event(
        bar: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == wl_output::WlOutput::interface().name => {
                bar.add_monitor(registry, name, version);
            }
            wl_registry::Event::GlobalRemove { name } => bar.remove_monitor(name),
            _ => {}
        }
    }
}

impl Dispatch<wl_output::WlOutput, u32> for Bar {
    fn event(
        bar: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        global_name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event
            && let Some(monitor) = bar.monitor_mut(*global_name)
        {
            monitor.output_name = name;
        }
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, u32> for Bar {
    fn event(
        bar: &mut Self,
        layer_surface: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        global_name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                layer_surface.ack_configure(serial);
                if let Some(monitor) = bar.monitor_mut(*global_name) {
                    monitor.size = (width > 0 && height > 0).then_some((width, height));
                    monitor.drawn = None;
                }
            }
            zwlr_layer_surface_v1::Event::Closed => bar.remove_monitor(*global_name),
            _ => {}
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for Bar {
    fn event(
        _: &mut Self,
        buffer: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            buffer.destroy();
        }
    }
}

delegate_noop!(Bar: wl_compositor::WlCompositor);
delegate_noop!(Bar: wl_region::WlRegion);
delegate_noop!(Bar: ignore wl_shm::WlShm);
delegate_noop!(Bar: wl_shm_pool::WlShmPool);
delegate_noop!(Bar: ignore wl_surface::WlSurface);
delegate_noop!(Bar: zwlr_layer_shell_v1::ZwlrLayerShellV1);
