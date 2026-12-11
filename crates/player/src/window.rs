//! Native Wayland window, launcher messages and frame presentation.
#![forbid(unsafe_code)]

use std::{
    cell::RefCell,
    fs::File,
    io,
    os::fd::{AsFd, BorrowedFd},
    sync::{
        Arc, OnceLock,
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant},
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

use crate::mpv::{self, Action, Decoder, Event, SubtitleTrack, Wakeup, WindowContext};

const CONTROLS_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_PLAYBACK_EVENTS_PER_PASS: usize = 64;
// In the pinned egui, a zero-delay request also schedules a second pass.
const PLAYBACK_PASS_DELAY: Duration = Duration::from_micros(1);

pub(crate) fn run(control: &impl AsFd) -> io::Result<()> {
    thread::scope(|scope| {
        let cancel_listener = CancelListener(control.as_fd());
        let mut listener = None;
        let playback_error = RefCell::new(None);
        let options = eframe::NativeOptions {
            renderer: eframe::Renderer::Glow,
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([800.0, 450.0])
                .with_min_inner_size([280.0, 180.0])
                .with_decorations(true),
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

                let endpoint = control.as_fd().try_clone_to_owned()?;
                let wakeup = render.wakeup();
                let context = creation.egui_ctx.clone();
                let paint_error = Arc::new(OnceLock::new());
                let video_paint = {
                    let target = render.target();
                    let error = Arc::clone(&paint_error);
                    let context = context.clone();
                    Arc::new(CallbackFn::new(move |info, painter| {
                        let [width, height] = info.screen_size_px;
                        let (Ok(width), Ok(height)) = (i32::try_from(width), i32::try_from(height))
                        else {
                            return;
                        };
                        let result = if painter.intermediate_fbo().is_some() {
                            Err(io::Error::other(
                                "Glow did not provide the default framebuffer.",
                            ))
                        } else {
                            target.paint(painter.gl(), width, height)
                        };
                        if let Err(failure) = result
                            && error.set(failure).is_ok()
                        {
                            context.request_repaint_after(PLAYBACK_PASS_DELAY);
                        }
                    }))
                };
                let (selections, responses) = mpsc::sync_channel(1);
                listener = Some(thread::Builder::new().spawn_scoped(scope, move || {
                    let result = monitor(endpoint, &wakeup, &context, &selections);
                    context.send_viewport_cmd(egui::ViewportCommand::Close);
                    result
                })?);
                protocol::send_control(control, Message::Ready, None)?;
                Ok(Box::new(PlayerWindow {
                    render: Some(render),
                    playback: PlaybackState::Empty,
                    paused: false,
                    controls_hidden: false,
                    controls_deadline: None,
                    control: control.as_fd(),
                    responses,
                    selecting: false,
                    loading_video: false,
                    adding_subtitle: false,
                    subtitles: Vec::new(),
                    subtitles_dirty: false,
                    idle_cleanup_pending: false,
                    status: None,
                    decoder: None,
                    speed: 100,
                    position: None,
                    duration: None,
                    scrub: None,
                    playback_error: playback_error_ref,
                    paint_error,
                    video_paint,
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
    Subtitle(File),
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
    wakeup: &Wakeup,
    context: &egui::Context,
    selections: &SyncSender<PlayerResponse>,
) -> io::Result<()> {
    loop {
        let mut descriptors = [
            PollFd::new(&control, PollFlags::IN),
            PollFd::new(wakeup, PollFlags::IN),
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
        let mut repaint = false;
        if control_events.intersects(PollFlags::IN | PollFlags::HUP) {
            let response = match protocol::receive_control(&control, Sender::Launcher)? {
                None | Some(Incoming::Control(Message::Shutdown)) => return Ok(()),
                Some(Incoming::Control(Message::SelectionCancelled)) => {
                    PlayerResponse::Selection(None)
                }
                Some(Incoming::Control(Message::SelectionFailed(error))) => {
                    PlayerResponse::Selection(Some(error))
                }
                Some(Incoming::Video(descriptor)) => PlayerResponse::Video(File::from(descriptor)),
                Some(Incoming::Subtitle(descriptor)) => {
                    PlayerResponse::Subtitle(File::from(descriptor))
                }
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Unexpected launcher message.",
                    ));
                }
            };
            match selections.try_send(response) {
                Ok(()) => repaint = true,
                Err(TrySendError::Disconnected(_)) => return Ok(()),
                Err(TrySendError::Full(_)) => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Unexpected second file selection response.",
                    ));
                }
            }
        }
        if render_events.contains(PollFlags::IN) {
            repaint |= wakeup.acknowledge()?;
        }
        if repaint {
            context.request_repaint_after(PLAYBACK_PASS_DELAY);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlaybackState {
    Empty,
    Loading,
    Playing,
    Paused,
    Ended,
    Error,
}

impl PlaybackState {
    fn can_control(self) -> bool {
        matches!(self, Self::Playing | Self::Paused)
    }

    fn with_pause(self, paused: bool) -> Self {
        match (self.can_control(), paused) {
            (true, true) => Self::Paused,
            (true, false) => Self::Playing,
            (false, _) => self,
        }
    }
}

struct PlayerWindow<'a> {
    render: Option<WindowContext>,
    playback: PlaybackState,
    paused: bool,
    controls_hidden: bool,
    controls_deadline: Option<Instant>,
    control: BorrowedFd<'a>,
    responses: Receiver<PlayerResponse>,
    selecting: bool,
    loading_video: bool,
    adding_subtitle: bool,
    subtitles: Vec<SubtitleTrack>,
    subtitles_dirty: bool,
    idle_cleanup_pending: bool,
    status: Option<String>,
    decoder: Option<Decoder>,
    speed: u16,
    position: Option<f64>,
    duration: Option<f64>,
    scrub: Option<f64>,
    playback_error: &'a RefCell<Option<io::Error>>,
    paint_error: Arc<OnceLock<io::Error>>,
    video_paint: Arc<CallbackFn>,
}

impl PlayerWindow<'_> {
    fn open(&mut self, context: &egui::Context) {
        self.choose(context, Message::RequestOpenVideo);
    }

    fn can_choose(&self) -> bool {
        !self.selecting
            && !self.loading_video
            && !self.adding_subtitle
            && self.playback != PlaybackState::Loading
    }

    fn choose(&mut self, context: &egui::Context, request: Message) {
        if !self.can_choose() {
            return;
        }
        match protocol::send_control(self.control, request, None) {
            Ok(()) => {
                self.selecting = true;
                self.status = None;
            }
            Err(error) => self.fail(context, error),
        }
    }

    fn subtitle_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Subtitles", |ui| {
            if std::mem::take(&mut self.subtitles_dirty)
                && let Some(render) = &self.render
            {
                self.subtitles = render.subtitle_tracks();
            }
            let mut selection = None;
            if ui
                .selectable_label(!self.subtitles.iter().any(|track| track.selected), "Off")
                .clicked()
            {
                selection = Some(None);
            }
            egui::ScrollArea::vertical()
                .max_height(160.0)
                .show(ui, |ui| {
                    for track in &self.subtitles {
                        let kind = if track.external { "External" } else { "Track" };
                        let mut label = format!("{kind} {}", track.id);
                        if let Some(language) = &track.language {
                            label.push_str(" · ");
                            label.push_str(language);
                        }
                        if ui.selectable_label(track.selected, label).clicked() {
                            selection = Some(Some(track.id));
                        }
                    }
                });
            if let Some(selection) = selection {
                if let Some(render) = &mut self.render
                    && let Err(error) = render.select_subtitle(selection)
                {
                    self.status = Some(error.to_string());
                }
                ui.close();
            }
            if ui
                .add_enabled(self.can_choose(), egui::Button::new("Open subtitle…"))
                .clicked()
            {
                self.choose(ui.ctx(), Message::RequestOpenSubtitle);
                ui.close();
            }
        });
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

    fn keyboard(&mut self, context: &egui::Context, automatically_hidden: bool) {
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
        if !self.playback.can_control() {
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
            self.controls_hidden = !(self.controls_hidden || automatically_hidden);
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
        let Some(position) = self.scrub.or(self.position) else {
            return;
        };
        let mut position = position.clamp(0.0, duration);
        ui.horizontal_wrapped(|ui| {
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

    fn reset_playback(&mut self, playback: PlaybackState) {
        self.playback = playback;
        self.controls_hidden = false;
        self.controls_deadline = None;
        self.decoder = None;
        self.subtitles.clear();
        self.subtitles_dirty = false;
        self.idle_cleanup_pending = false;
        self.position = None;
        self.duration = None;
        self.scrub = None;
    }

    fn observe_position(&mut self, context: &egui::Context, enabled: bool) {
        if !enabled {
            self.position = None;
            self.scrub = None;
        }
        if let Some(render) = &mut self.render
            && let Err(error) = render.observe_position(enabled)
        {
            self.fail(context, error);
        }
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
                PlayerResponse::Subtitle(file) => {
                    if self.playback.can_control()
                        && let Some(render) = &mut self.render
                    {
                        match render.add_subtitle(file) {
                            Ok(()) => self.adding_subtitle = true,
                            Err(error) => self.status = Some(error.to_string()),
                        }
                    }
                }
                PlayerResponse::Video(media) => {
                    match self.render.as_mut().map(|render| render.load(media)) {
                        Some(Ok(())) => self.loading_video = true,
                        Some(Err(error)) => self.status = Some(error.to_string()),
                        None => {
                            self.reset_playback(PlaybackState::Error);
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
        let mut remaining = MAX_PLAYBACK_EVENTS_PER_PASS;
        while remaining > 0
            && let Some(event) = self.render.as_mut().map(WindowContext::next_event)
        {
            remaining -= 1;
            match event {
                Ok(Event::Empty) => break,
                Ok(Event::Other | Event::FileReplaced) => {}
                Ok(Event::VideoLoadReply(result)) => {
                    self.loading_video = false;
                    match result {
                        Ok(()) => {
                            self.reset_playback(PlaybackState::Loading);
                            self.status = None;
                        }
                        Err(error) => {
                            self.status = Some(format!("Could not open the video: {error}"));
                        }
                    }
                }
                Ok(Event::Idle) => {
                    self.idle_cleanup_pending =
                        matches!(self.playback, PlaybackState::Ended | PlaybackState::Error);
                }
                Ok(Event::FileLoaded) => {
                    self.playback = PlaybackState::Playing.with_pause(self.paused);
                    self.subtitles_dirty = true;
                }
                Ok(Event::SubtitleTracksChanged) => self.subtitles_dirty = true,
                Ok(Event::SubtitleAdded(result)) => {
                    self.adding_subtitle = false;
                    if self.playback.can_control() {
                        if let Err(error) = result {
                            self.status = Some(format!("Could not open the subtitle: {error}"));
                        }
                        self.subtitles_dirty = true;
                    }
                }
                Ok(Event::Decoder(decoder)) => self.decoder = decoder,
                Ok(Event::Position(position)) => self.position = position,
                Ok(Event::Duration(duration)) => self.duration = duration,
                Ok(Event::Paused(paused)) => {
                    self.paused = paused;
                    self.playback = self.playback.with_pause(paused);
                }
                Ok(Event::CommandFailed(error)) => {
                    self.status = Some(format!("Playback command failed: {error}"));
                }
                Ok(Event::PlaybackError(error)) => {
                    self.reset_playback(PlaybackState::Error);
                    self.status = Some(format!("Playback failed: {error}"));
                }
                Ok(Event::EndOfFile | Event::FileEnded) => {
                    self.reset_playback(PlaybackState::Ended);
                    self.status = None;
                }
                Ok(Event::Shutdown) => {
                    context.send_viewport_cmd(egui::ViewportCommand::Close);
                    break;
                }
                Err(error) => {
                    self.fail(context, error);
                    break;
                }
            }
        }
        if remaining == 0 {
            context.request_repaint_after(PLAYBACK_PASS_DELAY);
        }
        if self.idle_cleanup_pending
            && let Some(render) = &self.render
        {
            match render.release_idle_video() {
                Ok(released) => self.idle_cleanup_pending = !released,
                Err(error) => {
                    self.idle_cleanup_pending = false;
                    self.fail(context, error);
                }
            }
        }
        if context.input(|input| input.viewport().visible() == Some(false)) {
            self.observe_position(context, false);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.playback.can_control()
            || self
                .render
                .as_ref()
                .is_some_and(WindowContext::replacing_video)
        {
            ui.painter().add(egui::PaintCallback {
                rect: ui.clip_rect(),
                callback: self.video_paint.clone(),
            });
        }

        let now = Instant::now();
        let input_active = ui.input(|input| {
            input.pointer.any_down()
                || input.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::PointerMoved(_)
                            | egui::Event::PointerButton { .. }
                            | egui::Event::MouseWheel { .. }
                            | egui::Event::Key { pressed: true, .. }
                    )
                })
        });
        let automatically_hidden = self
            .controls_deadline
            .is_some_and(|deadline| now >= deadline);
        self.keyboard(ui.ctx(), automatically_hidden);

        let auto_hide = self.playback == PlaybackState::Playing
            && !self.controls_hidden
            && !self.selecting
            && !self.loading_video
            && !self.adding_subtitle
            && !egui::Popup::is_any_open(ui.ctx())
            && self.status.is_none();
        self.controls_deadline =
            controls_deadline(self.controls_deadline, now, auto_hide, input_active);
        let automatically_hidden = self
            .controls_deadline
            .is_some_and(|deadline| now >= deadline);
        if let Some(remaining) = self
            .controls_deadline
            .and_then(|deadline| deadline.checked_duration_since(now))
            && !remaining.is_zero()
        {
            ui.ctx().request_repaint_after(remaining);
        }
        let hide_playback_controls = (self.controls_hidden || automatically_hidden)
            && !self.selecting
            && !self.loading_video
            && self.status.is_none();
        let playback_active = self.playback.can_control();
        self.observe_position(ui.ctx(), playback_active && !hide_playback_controls);
        if playback_active && hide_playback_controls {
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
            return;
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            if ui
                .add_enabled(self.can_choose(), egui::Button::new("Open"))
                .clicked()
            {
                self.open(ui.ctx());
            }
            if self.loading_video || self.playback == PlaybackState::Loading {
                ui.label("Loading video…");
            }
            if let Some(status) = &self.status {
                ui.label(status);
            }
        });
        if self.playback.can_control() {
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (label, action) in [
                            ("−5 s", Action::SeekBack),
                            (
                                if self.playback == PlaybackState::Paused {
                                    "Play"
                                } else {
                                    "Pause"
                                },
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
                        self.subtitle_menu(ui);
                        ui.label(format!("{}%", self.speed));
                        if let Some(decoder) = self.decoder {
                            ui.label(match decoder {
                                Decoder::Software => "Software decoding",
                                Decoder::Vaapi => "VA-API decoding",
                                Decoder::OtherHardware => "Hardware decoding",
                            });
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

fn controls_deadline(
    previous: Option<Instant>,
    now: Instant,
    auto_hide: bool,
    input_active: bool,
) -> Option<Instant> {
    match (auto_hide, input_active, previous) {
        (false, _, _) => None,
        (true, false, Some(deadline)) => Some(deadline),
        (true, _, _) => Some(now + CONTROLS_TIMEOUT),
    }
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
    fn controls_timeout_is_retained_across_frames_and_restarts_on_input() {
        let start = Instant::now();
        let deadline = controls_deadline(None, start, true, false);
        let later = start + CONTROLS_TIMEOUT;
        assert_eq!(deadline, Some(later));
        assert_eq!(controls_deadline(deadline, later, true, false), deadline);
        assert_eq!(
            controls_deadline(deadline, later, true, true),
            Some(later + CONTROLS_TIMEOUT),
        );
        assert_eq!(controls_deadline(deadline, later, false, false), None);
    }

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
    #[test]
    fn idle_and_loading_states_ignore_pause_notifications() {
        for state in [
            PlaybackState::Empty,
            PlaybackState::Loading,
            PlaybackState::Ended,
            PlaybackState::Error,
        ] {
            assert!(!state.can_control());
            assert_eq!(state.with_pause(true), state);
            assert_eq!(state.with_pause(false), state);
        }
    }

    #[test]
    fn playing_and_paused_states_allow_controls() {
        assert!(PlaybackState::Playing.can_control());
        assert!(PlaybackState::Paused.can_control());
        assert_eq!(
            PlaybackState::Playing.with_pause(true),
            PlaybackState::Paused
        );
        assert_eq!(
            PlaybackState::Paused.with_pause(false),
            PlaybackState::Playing
        );
    }

    #[test]
    fn timeline_formats_minutes_and_hours() {
        assert_eq!(format_time(0.0), "0:00");
        assert_eq!(format_time(61.9), "1:01");
        assert_eq!(format_time(3600.0), "1:00:00");
    }
}
