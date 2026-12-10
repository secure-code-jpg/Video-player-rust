//! Native Wayland window, launcher messages and frame presentation.
#![forbid(unsafe_code)]

use std::{
    cell::RefCell,
    fs::File,
    io,
    os::fd::{AsFd, BorrowedFd},
    sync::{
        Arc, OnceLock,
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
};

use eframe::{
    egui,
    egui::{Key, Modifiers},
    egui_glow::CallbackFn,
};
use protocol::{Incoming, Message, SelectionError, Sender};
use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use rustix::{
    event::{PollFd, PollFlags, poll},
    io::Errno,
    net::{Shutdown, shutdown},
};

use crate::mpv::{self, Action, Event, WindowContext};

pub(crate) fn run(control: &impl AsFd) -> io::Result<()> {
    thread::scope(|scope| {
        let cancel_listener = CancelListener(control.as_fd());
        let mut listener = None;
        let playback_error = RefCell::new(None);
        let options = eframe::NativeOptions {
            renderer: eframe::Renderer::Glow,
            viewport: egui::ViewportBuilder::default().with_inner_size([800.0, 450.0]),
            ..Default::default()
        };
        let playback_error_ref = &playback_error;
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
                let render = mpv::open_window_context(display.display, resolver)?;
                let has_video = false;

                let endpoint = control.as_fd().try_clone_to_owned()?;
                let wakeup = render.wakeup().as_fd().try_clone_to_owned()?;
                let context = creation.egui_ctx.clone();
                let (selections, responses) = mpsc::sync_channel(1);
                listener = Some(thread::Builder::new().spawn_scoped(scope, move || {
                    let result = monitor(endpoint, wakeup, &context, &selections);
                    context.send_viewport_cmd(egui::ViewportCommand::Close);
                    result
                })?);
                protocol::send_control(control, Message::Ready, None)?;
                Ok(Box::new(PlayerWindow {
                    render: Some(render),
                    has_video,
                    controls_hidden: false,
                    control: control.as_fd(),
                    responses,
                    selecting: false,
                    loading: false,
                    status: None,
                    software_decoding: false,
                    speed: 100,
                    position: None,
                    duration: None,
                    scrub: None,
                    paused: false,
                    playback_error: playback_error_ref,
                    paint_error: Arc::new(OnceLock::new()),
                }))
            }),
        );

        drop(cancel_listener);
        if let Some(listener) = listener {
            listener
                .join()
                .map_err(|_| io::Error::other("The window control thread failed."))??;
        }

        if let Some(error) = playback_error.into_inner() {
            return Err(error);
        }
        result.map_err(|error| io::Error::other(error.to_string()))
    })
}

enum PlayerResponse {
    Selection(Option<SelectionError>),
    Video(File),
}

struct CancelListener<'a>(BorrowedFd<'a>);

impl Drop for CancelListener<'_> {
    fn drop(&mut self) {
        // Wakes the listener when the window was closed locally.
        let _ = shutdown(self.0, Shutdown::Read);
    }
}

fn monitor(
    control: impl AsFd,
    wakeup: impl AsFd,
    context: &egui::Context,
    selections: &SyncSender<PlayerResponse>,
) -> io::Result<()> {
    loop {
        let mut descriptors = [
            PollFd::new(&control, PollFlags::IN),
            PollFd::new(&wakeup, PollFlags::IN),
        ];
        match poll(&mut descriptors, None) {
            Err(Errno::INTR) => continue,
            Err(error) => return Err(error.into()),
            Ok(_) => {}
        }
        let control_events = descriptors[0].revents();
        let render_events = descriptors[1].revents();
        if control_events.intersects(PollFlags::ERR | PollFlags::NVAL)
            || render_events.intersects(PollFlags::ERR | PollFlags::HUP | PollFlags::NVAL)
        {
            return Err(io::Error::other("The window event source failed."));
        }
        if control_events.intersects(PollFlags::IN | PollFlags::HUP) {
            let response = match protocol::receive_control(&control, Sender::Launcher)? {
                None | Some(Incoming::Control(Message::Shutdown)) => return Ok(()),
                Some(Incoming::Control(Message::SelectionCancelled)) => {
                    PlayerResponse::Selection(None)
                }
                Some(Incoming::Control(Message::SelectionFailed(error))) => {
                    PlayerResponse::Selection(Some(error))
                }
                Some(Incoming::Video(descriptor)) => {
                    PlayerResponse::Video(File::from(descriptor))
                }
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Unexpected launcher message.",
                    ));
                }
            };
            let _ = selections.try_send(response);
            context.request_repaint();
        }
        if render_events.contains(PollFlags::IN) {
            let mut counter = [0; size_of::<u64>()];
            match rustix::io::read(&wakeup, &mut counter) {
                Ok(_) | Err(Errno::AGAIN | Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
            context.request_repaint();
        }
    }
}

struct PlayerWindow<'a> {
    render: Option<WindowContext>,
    has_video: bool,
    controls_hidden: bool,
    control: BorrowedFd<'a>,
    responses: Receiver<PlayerResponse>,
    selecting: bool,
    loading: bool,
    status: Option<String>,
    software_decoding: bool,
    speed: u16,
    position: Option<f64>,
    duration: Option<f64>,
    scrub: Option<f64>,
    paused: bool,
    playback_error: &'a RefCell<Option<io::Error>>,
    paint_error: Arc<OnceLock<io::Error>>,
}

impl PlayerWindow<'_> {
    fn open(&mut self, context: &egui::Context) {
        if self.selecting || self.loading {
            return;
        }
        match protocol::send_control(self.control, Message::RequestOpenVideo, None) {
            Ok(()) => {
                self.selecting = true;
                self.status = None;
            }
            Err(error) => self.fail(context, error),
        }
    }

    fn playback_action(&mut self, action: Action) {
        let speed = match action {
            Action::Speed(percent) => Some(percent),
            _ => None,
        };
        if let Some(render) = &mut self.render {
            match render.act(action) {
                Ok(()) => {
                    if let Some(speed) = speed {
                        self.speed = speed;
                    }
                }
                Err(error) => self.status = Some(error.to_string()),
            }
        }
    }

    fn fullscreen(context: &egui::Context, toggle: bool) {
        let fullscreen = context.input(|input| input.viewport().fullscreen.unwrap_or(false));
        context.send_viewport_cmd(egui::ViewportCommand::Fullscreen(toggle && !fullscreen));
    }

    fn keyboard(&mut self, context: &egui::Context) {
        if context.input_mut(|input| input.consume_key(Modifiers::CTRL, Key::O)) {
            self.open(context);
        }
        if context.input_mut(|input| input.consume_key(Modifiers::CTRL, Key::Q)) {
            context.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if context.input_mut(|input| input.consume_key(Modifiers::NONE, Key::F)) {
            Self::fullscreen(context, true);
        }
        if context.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            Self::fullscreen(context, false);
            self.controls_hidden = false;
        }
        if !self.has_video {
            return;
        }
        // A held H key must not repeatedly toggle the controls.
        if context.input_mut(|input| {
            let pressed = input.events.iter().any(is_hide_controls_press);
            if pressed {
                let _ = input.consume_key(Modifiers::NONE, Key::H);
            }
            pressed
        }) {
            self.controls_hidden = !self.controls_hidden;
            self.scrub = None;
        }
        for (key, action) in [
            (Key::Space, Action::TogglePause),
            (Key::ArrowLeft, Action::SeekBack),
            (Key::ArrowRight, Action::SeekForward),
            (Key::ArrowDown, Action::VolumeDown),
            (Key::ArrowUp, Action::VolumeUp),
            (Key::M, Action::ToggleMute),
        ] {
            if context.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
                self.playback_action(action);
            }
        }
        for (key, speed) in [
            (Key::OpenBracket, self.speed.saturating_sub(10).max(10)),
            (Key::CloseBracket, self.speed.saturating_add(10).min(300)),
            (Key::Backspace, 100),
        ] {
            if context.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
                self.playback_action(Action::Speed(speed));
            }
        }
    }

    fn timeline(&mut self, ui: &mut egui::Ui) {
        let Some(duration) = self.duration.filter(|duration| *duration > 0.0) else {
            return;
        };
        let mut position = self
            .scrub
            .or(self.position)
            .unwrap_or_default()
            .clamp(0.0, duration);
        ui.horizontal(|ui| {
            ui.label(format_time(position));
            let slider = ui.add(egui::Slider::new(&mut position, 0.0..=duration).show_value(false));
            if slider.drag_started() || slider.dragged() {
                self.scrub = Some(position);
            }
            if slider.drag_stopped() || (slider.changed() && self.scrub.is_none()) {
                self.scrub = None;
                self.position = Some(position);
                self.playback_action(Action::SeekTo(position));
            }
            ui.label(format_time(duration));
        });
    }

    fn fail(&self, context: &egui::Context, error: io::Error) {
        self.playback_error.replace(Some(error));
        context.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

impl eframe::App for PlayerWindow<'_> {
    fn logic(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        if let Ok(response) = self.responses.try_recv() {
            self.selecting = false;
            match response {
                PlayerResponse::Selection(error) => {
                    self.status = error.map(|error| error.to_string());
                }
                PlayerResponse::Video(media) => {
                    self.loading = true;
                    match self.render.as_mut().map(|render| render.load(media)) {
                        Some(Ok(())) => {
                            self.has_video = true;
                            self.status = None;
                        }
                        Some(Err(error)) => {
                            self.loading = false;
                            self.status = Some(error.to_string());
                        }
                        None => {
                            self.loading = false;
                            self.status = Some("The video renderer is unavailable.".to_owned());
                        }
                    }
                }
            }
        }
        if let Some(error) = self.paint_error.get() {
            self.fail(context, io::Error::other(error.to_string()));
            return;
        }
        if let Some(render) = &mut self.render {
            loop {
                match render.next_event() {
                    Ok(Event::Empty) => break,
                    Ok(Event::Other | Event::FileEnded) => {}
                    Ok(Event::FileLoaded) => self.loading = false,
                    Ok(Event::SoftwareDecoding(active)) => self.software_decoding = active,
                    Ok(Event::Position(position)) => self.position = position,
                    Ok(Event::Duration(duration)) => self.duration = duration,
                    Ok(Event::Paused(paused)) => self.paused = paused,
                    Ok(Event::CommandFailed(error)) => {
                        self.status = Some(format!("Playback command failed: {error}"));
                    }
                    Ok(Event::PlaybackError(error)) => {
                        self.loading = false;
                        self.status = Some(format!("Playback failed: {error}"));
                    }
                    Ok(Event::Shutdown | Event::EndOfFile) => {
                        context.send_viewport_cmd(egui::ViewportCommand::Close);
                        break;
                    }
                    Err(error) => {
                        self.fail(context, error);
                        break;
                    }
                }
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.has_video
            && let Some(render) = &self.render
        {
            let target = render.target();
            let error = self.paint_error.clone();
            let context = ui.ctx().clone();
            ui.painter().add(egui::PaintCallback {
                rect: ui.clip_rect(),
                callback: Arc::new(CallbackFn::new(move |info, painter| {
                    let [width, height] = info.screen_size_px;
                    if painter.intermediate_fbo().is_some() {
                        let _ = error.set(io::Error::other(
                            "Glow did not provide the default framebuffer.",
                        ));
                        context.request_repaint();
                        return;
                    }
                    let (Ok(width), Ok(height)) = (i32::try_from(width), i32::try_from(height))
                    else {
                        return;
                    };
                    if let Err(failure) = target.paint(width, height) {
                        let _ = error.set(failure);
                        context.request_repaint();
                    }
                })),
            });
        }

        self.keyboard(ui.ctx());
        if self.has_video && self.controls_hidden {
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
            return;
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            if ui
                .add_enabled(!self.selecting && !self.loading, egui::Button::new("Open"))
                .clicked()
            {
                self.open(ui.ctx());
            }
            if let Some(status) = &self.status {
                ui.label(status);
            }
        });
        if self.has_video {
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (label, action) in [
                            ("−5 s", Action::SeekBack),
                            (
                                if self.paused { "Play" } else { "Pause" },
                                Action::TogglePause,
                            ),
                            ("+5 s", Action::SeekForward),
                            ("Volume −", Action::VolumeDown),
                            ("Volume +", Action::VolumeUp),
                            ("Mute", Action::ToggleMute),
                        ] {
                            if ui.button(label).clicked() {
                                self.playback_action(action);
                            }
                        }
                        if ui.button("Fullscreen").clicked() {
                            Self::fullscreen(ui.ctx(), true);
                        }
                        ui.label(format!("{}%", self.speed));
                        if self.software_decoding {
                            ui.label("Software decoding");
                        }
                    });
                    self.timeline(ui);
                });
            });
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        drop(self.render.take());
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 1.0]
    }
}

fn is_hide_controls_press(event: &egui::Event) -> bool {
    matches!(
        event,
        egui::Event::Key {
            key: Key::H,
            pressed: true,
            repeat: false,
            modifiers,
            ..
        } if *modifiers == Modifiers::NONE
    )
}

fn format_time(seconds: f64) -> String {
    let seconds = seconds as u64;
    let hours = seconds / 3600;
    let minutes = seconds / 60 % 60;
    let seconds = seconds % 60;
    if hours == 0 {
        format!("{minutes}:{seconds:02}")
    } else {
        format!("{hours}:{minutes:02}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hide_controls_shortcut_accepts_only_initial_unmodified_h_press() {
        for (key, pressed, repeat, modifiers, expected) in [
            (Key::H, true, false, Modifiers::NONE, true),
            (Key::H, true, true, Modifiers::NONE, false),
            (Key::H, false, false, Modifiers::NONE, false),
            (Key::H, true, false, Modifiers::CTRL, false),
            (Key::F, true, false, Modifiers::NONE, false),
        ] {
            let event = egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat,
                modifiers,
            };
            assert_eq!(is_hide_controls_press(&event), expected);
        }
    }
}
