//! Native Wayland window and launcher shutdown handling.
#![forbid(unsafe_code)]

use std::{io, os::fd::AsFd, thread};

use eframe::egui;
use protocol::{Incoming, Message, Sender};
use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use rustix::{
    event::{PollFd, PollFlags, poll},
    io::Errno,
    net::{Shutdown, shutdown},
};

use crate::mpv::{Mpv, WindowContext};

pub(crate) fn run(control: &impl AsFd) -> io::Result<()> {
    thread::scope(|scope| {
        let mut listener = None;
        let options = eframe::NativeOptions {
            renderer: eframe::Renderer::Glow,
            viewport: egui::ViewportBuilder::default().with_inner_size([800.0, 450.0]),
            ..Default::default()
        };
        let result = eframe::run_native(
            "Video Player",
            options,
            Box::new(|creation| {
                let RawDisplayHandle::Wayland(display) = creation.display_handle()?.as_raw() else {
                    return Err(io::Error::other("A native Wayland display is required.").into());
                };
                let resolver = creation
                    .get_proc_address
                    .as_deref()
                    .filter(|_| creation.gl.is_some())
                    .ok_or_else(|| io::Error::other("An OpenGL context is required."))?;
                let render = Mpv::open_window_context(display.display, resolver)?;

                let endpoint = control.as_fd().try_clone_to_owned()?;
                let context = creation.egui_ctx.clone();
                listener = Some(thread::Builder::new().spawn_scoped(scope, move || {
                    let result = wait_for_shutdown(endpoint);
                    context.send_viewport_cmd(egui::ViewportCommand::Close);
                    result
                })?);
                protocol::send_control(control, Message::Ready, None)?;
                Ok(Box::new(PlayerWindow {
                    render: Some(render),
                }))
            }),
        );

        if let Some(listener) = listener {
            // Wakes the listener when the window was closed locally.
            let _ = shutdown(control, Shutdown::Read);
            let listener_result = listener
                .join()
                .map_err(|_| io::Error::other("The window control thread failed."))?;
            listener_result?;
        }

        result.map_err(|error| io::Error::other(error.to_string()))
    })
}

fn wait_for_shutdown(control: impl AsFd) -> io::Result<()> {
    let mut descriptors = [PollFd::new(&control, PollFlags::IN)];
    loop {
        match poll(&mut descriptors, None) {
            Err(Errno::INTR) => continue,
            Err(error) => return Err(error.into()),
            Ok(_) => break,
        }
    }

    match protocol::receive_control(control, Sender::Launcher)? {
        None | Some(Incoming::Control(Message::Shutdown)) => Ok(()),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Unexpected launcher message in the empty player.",
        )),
    }
}

struct PlayerWindow {
    render: Option<WindowContext>,
}

impl eframe::App for PlayerWindow {
    fn ui(&mut self, _ui: &mut egui::Ui, _frame: &mut eframe::Frame) {}

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        drop(self.render.take());
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 1.0]
    }
}
