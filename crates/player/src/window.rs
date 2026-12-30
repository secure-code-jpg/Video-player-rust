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
    egui::{Key, Modifiers, emath::GuiRounding as _},
    egui_glow::CallbackFn,
};
use protocol::{Incoming, Message, SelectionError, Sender};
use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use rustix::{
    event::{PollFd, PollFlags, poll},
    io::Errno,
    net::{Shutdown, shutdown},
};

use crate::mpv::{
    self, Action, Decoder, Event, MediaTrack, PlaybackNotice, Selection, TrackKind, TrackList,
    Wakeup, WindowContext,
};

const CONTROLS_TIMEOUT: Duration = Duration::from_secs(3);
const NOTIFICATION_TIMEOUT: Duration = Duration::from_secs(3);
const FULLSCREEN_CURSOR_EDGE: f32 = 24.0;
const MAX_PLAYBACK_EVENTS_PER_PASS: usize = 64;
const MIN_SPEED: u16 = 10;
const MAX_SPEED: u16 = 500;
const DEFAULT_SPEED: u16 = 100;
const SPEED_STEP: u16 = 10;
const VOLUME_STEP: i8 = 5;
const SUBTITLE_STEP_MS: i32 = 200;
const SCROLL_POINTS_PER_STEP: f32 = 40.0;
const MAX_SCROLL_STEPS: i8 = 100 / VOLUME_STEP;

fn request_playback_pass(context: &egui::Context) {
    // A zero delay also schedules a second pass. Targeting the only viewport
    // directly saves a separate egui lock to look up its ID on every frame.
    context.request_repaint_after_for(Duration::from_micros(1), egui::ViewportId::ROOT);
}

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
            "plain video",
            options,
            Box::new(|creation| {
                let RawDisplayHandle::Wayland(display) = creation.display_handle()?.as_raw() else {
                    return Err(io::Error::other("A native Wayland display is required.").into());
                };
                let resolver = creation
                    .get_proc_address
                    .as_ref()
                    .filter(|_| creation.gl.is_some())
                    .cloned()
                    .ok_or_else(|| io::Error::other("An OpenGL context is required."))?;
                let render = mpv::open_window_context(display.display, resolver)?;

                let endpoint = control.as_fd();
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
                            request_playback_pass(&context);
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
                    fullscreen: false,
                    controls_hidden: false,
                    controls_deadline: None,
                    control: control.as_fd(),
                    responses,
                    selecting: false,
                    loading_video: false,
                    adding_track: false,
                    subtitle_delay_ms: 0,
                    failure: None,
                    notification: None,
                    decoder: None,
                    speed: DEFAULT_SPEED,
                    volume_scroll: 0.0,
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
    ExternalTrack(TrackKind, File),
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
                    PlayerResponse::ExternalTrack(TrackKind::Subtitle, File::from(descriptor))
                }
                Some(Incoming::Audio(descriptor)) => {
                    PlayerResponse::ExternalTrack(TrackKind::Audio, File::from(descriptor))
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
            request_playback_pass(context);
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

struct Notification {
    message: String,
    expires: Instant,
}

struct PlayerWindow<'a> {
    render: Option<WindowContext>,
    playback: PlaybackState,
    paused: bool,
    fullscreen: bool,
    controls_hidden: bool,
    controls_deadline: Option<Instant>,
    control: BorrowedFd<'a>,
    responses: Receiver<PlayerResponse>,
    selecting: bool,
    loading_video: bool,
    adding_track: bool,
    subtitle_delay_ms: i32,
    failure: Option<String>,
    notification: Option<Notification>,
    decoder: Option<Decoder>,
    speed: u16,
    volume_scroll: f32,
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
            && !self.adding_track
            && self.playback != PlaybackState::Loading
    }

    fn choose(&mut self, context: &egui::Context, request: Message) {
        if !self.can_choose() {
            return;
        }
        match protocol::send_control(self.control, request, None) {
            Ok(()) => {
                self.selecting = true;
                self.notification = None;
            }
            Err(error) => self.fail(context, error),
        }
    }

    fn track_menu(&mut self, ui: &mut egui::Ui, kind: TrackKind) {
        let Some(render) = &mut self.render else {
            return;
        };
        if self.loading_video {
            return;
        }
        if self.adding_track {
            ui.label("Adding track…");
            return;
        }
        let list = render.tracks(kind);
        let off = kind == TrackKind::Subtitle && {
            let selected = matches!(
                &list,
                TrackList::Available {
                    selection: Selection::Off,
                    ..
                }
            );
            ui.selectable_label(selected, "Off").clicked()
        };
        let result = if off {
            render.select_subtitle(None)
        } else {
            let TrackList::Available {
                tracks,
                complete,
                selection,
            } = list
            else {
                if ui.button("Retry loading tracks").clicked() {
                    render.retry_tracks();
                }
                return;
            };
            if !complete {
                ui.label("Loading tracks…");
                if tracks.is_empty() {
                    return;
                }
            } else if let Selection::Track(id) = selection
                && !tracks.iter().any(|track| track.id == id)
            {
                ui.label(format!("Selected track {id}"));
            } else if tracks.is_empty() && kind == TrackKind::Audio {
                ui.label("No supported audio tracks");
                return;
            }
            let Some(id) = track_list(ui, tracks, selection) else {
                return;
            };
            match kind {
                TrackKind::Audio => render.select_audio(id),
                TrackKind::Subtitle => render.select_subtitle(Some(id)),
            }
        };
        if let Err(error) = result {
            self.notify(error.to_string());
        }
        ui.close();
    }

    fn audio_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Audio", |ui| {
            self.track_menu(ui, TrackKind::Audio);
            if ui
                .add_enabled(self.can_choose(), egui::Button::new("Open audio track…"))
                .clicked()
            {
                self.choose(ui.ctx(), Message::RequestOpenAudio);
                ui.close();
            }
        });
    }

    fn subtitle_menu(&mut self, ui: &mut egui::Ui) {
        let config = egui::containers::menu::MenuConfig::new()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        egui::containers::menu::MenuButton::new("Subtitles")
            .config(config)
            .ui(ui, |ui| {
                self.track_menu(ui, TrackKind::Subtitle);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Earlier (Y)").clicked() {
                        self.playback_action(Action::ShiftSubtitles(-SUBTITLE_STEP_MS));
                    }
                    ui.label(format!("{:+} ms", self.subtitle_delay_ms));
                    if ui.button("Later (U)").clicked() {
                        self.playback_action(Action::ShiftSubtitles(SUBTITLE_STEP_MS));
                    }
                });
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
        if !self.playback.can_control() || self.loading_video {
            return;
        }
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
                Err(error) => self.notify(error.to_string()),
            }
        }
    }

    fn show_notice(&mut self, notice: PlaybackNotice) {
        if self.playback.can_control()
            && !self.loading_video
            && let Some(render) = &mut self.render
            && let Err(error) = render.show_notice(notice)
        {
            self.notify(error.to_string());
        }
    }

    fn fullscreen(context: &egui::Context, toggle: bool) {
        let fullscreen = context.input(|input| input.viewport().fullscreen.unwrap_or(false));
        context.send_viewport_cmd(egui::ViewportCommand::Fullscreen(toggle && !fullscreen));
    }

    fn keyboard(&mut self, context: &egui::Context, automatically_hidden: bool, popup_open: bool) {
        if context.input_mut(|input| input.consume_key(Modifiers::CTRL, Key::O)) {
            self.open(context);
        }
        if context.input_mut(|input| input.consume_key(Modifiers::CTRL, Key::Q)) {
            context.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.playback.can_control() {
            let shift = context.input_mut(|input| {
                let earlier = input.count_and_consume_key(Modifiers::NONE, Key::Y);
                let later = input.count_and_consume_key(Modifiers::NONE, Key::U);
                let earlier = i32::try_from(earlier).unwrap_or(i32::MAX);
                let later = i32::try_from(later).unwrap_or(i32::MAX);
                (later - earlier).saturating_mul(SUBTITLE_STEP_MS)
            });
            if shift != 0 {
                self.playback_action(Action::ShiftSubtitles(shift));
            }
        }
        if popup_open {
            return;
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
            self.notification = None;
            self.controls_hidden = !(self.controls_hidden || automatically_hidden);
            self.scrub = None;
            self.show_notice(PlaybackNotice::ControlsHidden(self.controls_hidden));
        }
        for (key, action) in [
            (Key::Space, Action::TogglePause),
            (Key::ArrowLeft, Action::SeekBack),
            (Key::ArrowRight, Action::SeekForward),
            (Key::ArrowDown, Action::ChangeVolume(-VOLUME_STEP)),
            (Key::ArrowUp, Action::ChangeVolume(VOLUME_STEP)),
            (Key::M, Action::ToggleMute),
        ] {
            if context.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
                self.playback_action(action);
            }
        }
        for (key, speed) in speed_shortcuts(self.speed) {
            if context.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
                self.playback_action(Action::Speed(speed));
            }
        }
    }

    fn volume_wheel(&mut self, ui: &egui::Ui, over_controls: bool) {
        if over_controls
            || self.selecting
            || self.loading_video
            || egui::Popup::is_any_open(ui.ctx())
            || !ui.rect_contains_pointer(ui.clip_rect())
        {
            self.volume_scroll = 0.0;
            return;
        }
        let change =
            ui.input_mut(|input| wheel_volume_change(&mut input.events, &mut self.volume_scroll));
        if change != 0 {
            self.playback_action(Action::ChangeVolume(change));
        }
    }

    fn update_video_cursor(&self, ui: &egui::Ui, over_controls: bool) {
        if !self.fullscreen || over_controls || self.selecting {
            return;
        }
        if ui.input(|input| {
            input.pointer.hover_pos().is_some_and(|position| {
                let screen = input.content_rect().round_ui();
                screen.contains(position)
                    && !screen.shrink(FULLSCREEN_CURSOR_EDGE).contains(position)
            })
        }) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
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

    fn notify(&mut self, message: String) {
        self.notification = Some(Notification {
            message,
            expires: Instant::now() + NOTIFICATION_TIMEOUT,
        });
    }

    fn show_notification(&mut self, ui: &mut egui::Ui, now: Instant) {
        let Some(notice) = &self.notification else {
            return;
        };
        if now >= notice.expires {
            self.notification = None;
            return;
        }
        let dismissed = ui
            .horizontal_wrapped(|ui| {
                let clicked = ui.small_button("Dismiss").clicked();
                ui.label(&notice.message);
                clicked
            })
            .inner;
        if dismissed {
            self.notification = None;
        } else {
            // Reuse the same absolute deadline across playback frames.
            ui.ctx()
                .request_repaint_after_for(notice.expires - now, egui::ViewportId::ROOT);
        }
    }

    fn reset_playback(&mut self, playback: PlaybackState) {
        self.notification = None;
        self.failure = None;
        self.playback = playback;
        self.controls_hidden = false;
        self.controls_deadline = None;
        self.decoder = None;
        self.subtitle_delay_ms = 0;
        self.volume_scroll = 0.0;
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
                    if let Some(error) = error {
                        self.notify(error.to_string());
                    }
                }
                PlayerResponse::ExternalTrack(kind, file) => {
                    if self.playback.can_control()
                        && let Some(render) = &mut self.render
                    {
                        match render.add_external_track(kind, file) {
                            Ok(()) => self.adding_track = true,
                            Err(error) => self.notify(error.to_string()),
                        }
                    }
                }
                PlayerResponse::Video(media) => {
                    match self
                        .render
                        .as_mut()
                        .map(|render| render.load(media, self.playback == PlaybackState::Paused))
                    {
                        Some(Ok(())) => self.loading_video = true,
                        Some(Err(error)) => self.notify(error.to_string()),
                        None => {
                            self.reset_playback(PlaybackState::Error);
                            self.failure = Some("The video renderer is unavailable.".to_owned());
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
            match event {
                Ok(Event::Empty) => break,
                Ok(Event::Other | Event::TracksChanged | Event::ExternalPolicySet(_)) => {}
                Ok(Event::VideoLoadReply(result)) => {
                    self.loading_video = false;
                    match result {
                        Ok(()) => {
                            self.reset_playback(PlaybackState::Loading);
                        }
                        Err(error) => {
                            self.notify(format!("Could not open the video: {error}"));
                        }
                    }
                }
                Ok(Event::Idle) => {
                    if matches!(self.playback, PlaybackState::Ended | PlaybackState::Error)
                        && let Some(render) = &self.render
                    {
                        render.request_idle_cleanup();
                    }
                }
                Ok(Event::FileLoaded { paused }) => {
                    self.paused = paused;
                    self.playback = PlaybackState::Playing.with_pause(paused);
                }
                Ok(Event::AudioSelected) => {
                    self.show_notice(PlaybackNotice::AudioSelection);
                }
                Ok(Event::SubtitleSelected) => {
                    self.show_notice(PlaybackNotice::SubtitleSelection);
                }
                Ok(Event::SubtitleDelay(delay_ms)) => self.subtitle_delay_ms = delay_ms,
                Ok(Event::ExternalTrackAdded(kind, result)) => {
                    self.adding_track = false;
                    if self.playback.can_control() {
                        let (description, notice) = match kind {
                            TrackKind::Audio => ("audio track", PlaybackNotice::AudioSelection),
                            TrackKind::Subtitle => ("subtitle", PlaybackNotice::SubtitleSelection),
                        };
                        match result {
                            Ok(()) => self.show_notice(notice),
                            Err(error) => {
                                self.notify(format!("Could not open the {description}: {error}"));
                            }
                        }
                    }
                }
                Ok(Event::Decoder(decoder)) => self.decoder = decoder,
                Ok(Event::Position(position)) => self.position = position,
                Ok(Event::Duration(duration)) => self.duration = duration,
                Ok(Event::Paused(paused)) => {
                    let changed = self.paused != paused;
                    self.paused = paused;
                    self.playback = self.playback.with_pause(paused);
                    if changed {
                        self.show_notice(PlaybackNotice::Pause(paused));
                    }
                }
                Ok(Event::CommandFailed(error)) => {
                    self.notify(format!("Playback command failed: {error}"));
                }
                Ok(Event::PlaybackError(error)) => {
                    self.reset_playback(PlaybackState::Error);
                    self.failure = Some(format!("Playback failed: {error}"));
                }
                Ok(Event::FileEnded) => {
                    self.reset_playback(PlaybackState::Ended);
                }
                Ok(Event::Shutdown) => {
                    context.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                Err(error) => {
                    self.fail(context, error);
                    return;
                }
            }
            remaining -= 1;
        }
        if remaining == 0 {
            request_playback_pass(context);
        }
        if context.input(|input| input.viewport().visible() == Some(false)) {
            self.observe_position(context, false);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let (fullscreen, input_active, key_pressed, scrolled) = ui.input(|input| {
            let mut active = input.pointer.any_down();
            let mut key_pressed = false;
            let mut scrolled = false;
            for event in &input.events {
                match event {
                    egui::Event::MouseWheel { .. } => scrolled = true,
                    egui::Event::Key { pressed: true, .. } => key_pressed = true,
                    egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. } => {
                        active = true
                    }
                    _ => {}
                }
            }
            (
                input.viewport().fullscreen,
                active || key_pressed || scrolled,
                key_pressed,
                scrolled,
            )
        });
        if let Some(fullscreen) = fullscreen
            && self.fullscreen != fullscreen
        {
            self.fullscreen = fullscreen;
            self.show_notice(PlaybackNotice::Fullscreen(fullscreen));
        }
        // libmpv needs the render callback to present its first paused frame
        // while the video check is pending. Controls stay disabled until then.
        if self.playback.can_control()
            || self.playback == PlaybackState::Loading
            || self
                .render
                .as_ref()
                .is_some_and(|render| render.replacing_video() || render.idle_cleanup_pending())
        {
            ui.painter().add(egui::PaintCallback {
                rect: ui.clip_rect(),
                callback: self.video_paint.clone(),
            });
        }

        let now = Instant::now();
        let popup_open = egui::Popup::is_any_open(ui.ctx());
        if key_pressed {
            let automatically_hidden = self
                .controls_deadline
                .is_some_and(|deadline| now >= deadline);
            self.keyboard(ui.ctx(), automatically_hidden, popup_open);
        }

        let auto_hide = self.playback == PlaybackState::Playing
            && !self.controls_hidden
            && !self.selecting
            && !self.loading_video
            && !self.adding_track
            && !popup_open;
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
            ui.ctx()
                .request_repaint_after_for(remaining, egui::ViewportId::ROOT);
        }
        let hide_playback_controls = (self.controls_hidden || automatically_hidden)
            && !self.selecting
            && !self.loading_video;
        let playback_active = self.playback.can_control();
        self.observe_position(ui.ctx(), playback_active && !hide_playback_controls);
        if playback_active && hide_playback_controls {
            self.show_notification(ui, now);
            self.update_video_cursor(ui, popup_open || self.notification.is_some());
            if scrolled {
                self.volume_wheel(ui, popup_open);
            }
            return;
        }

        ui.add_space(8.0);
        let open_row = ui.horizontal(|ui| {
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
            if let Some(failure) = &self.failure {
                ui.label(failure);
            }
        });
        self.show_notification(ui, now);
        if self.playback.can_control() {
            let controls = ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                egui::Frame::popup(ui.style())
                    .show(ui, |ui| {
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
                                ("Volume −", Action::ChangeVolume(-VOLUME_STEP)),
                                ("Volume +", Action::ChangeVolume(VOLUME_STEP)),
                                ("Mute", Action::ToggleMute),
                            ] {
                                if ui.button(label).clicked() {
                                    self.playback_action(action);
                                }
                            }
                            if ui.button("Fullscreen").clicked() {
                                Self::fullscreen(ui.ctx(), true);
                            }
                            self.audio_menu(ui);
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
                    })
                    .response
            });
            if self.fullscreen || scrolled {
                let over_controls = popup_open
                    || egui::Popup::is_any_open(ui.ctx())
                    || ui.rect_contains_pointer(open_row.response.rect)
                    || ui.rect_contains_pointer(controls.inner.rect);
                self.update_video_cursor(ui, over_controls);
                if scrolled {
                    self.volume_wheel(ui, over_controls);
                }
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let report = self
            .playback_error
            .borrow()
            .as_ref()
            .or_else(|| self.paint_error.get())
            .map_or(Message::Closing, |error| {
                Message::WorkerError(error.to_string())
            });
        // Start the launcher's shutdown deadline before native teardown.
        let _ = protocol::send_control(self.control, report, None);
        drop(self.render.take());
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 1.0]
    }
}

fn track_list(ui: &mut egui::Ui, tracks: &[MediaTrack], active: Selection) -> Option<i64> {
    let height = (ui.ctx().content_rect().height() - 112.0).clamp(36.0, 160.0);
    let row_height = ui.spacing().interact_size.y;
    let mut selection = None;
    egui::ScrollArea::vertical().max_height(height).show_rows(
        ui,
        row_height,
        tracks.len(),
        |ui, rows| {
            for track in &tracks[rows] {
                let kind = if track.external { "External" } else { "Track" };
                let label = match &track.language {
                    Some(language) => format!("{kind} {} · {language}", track.id),
                    None => format!("{kind} {}", track.id),
                };
                let button = egui::Button::selectable(active == Selection::Track(track.id), label);
                if ui.add(button.truncate()).clicked() {
                    selection = Some(track.id);
                }
            }
        },
    );
    selection
}

fn speed_shortcuts(speed: u16) -> [(Key, u16); 3] {
    [
        (
            Key::OpenBracket,
            speed.saturating_sub(SPEED_STEP).max(MIN_SPEED),
        ),
        (
            Key::CloseBracket,
            speed.saturating_add(SPEED_STEP).min(MAX_SPEED),
        ),
        (Key::Backspace, DEFAULT_SPEED),
    ]
}

fn wheel_volume_change(events: &mut Vec<egui::Event>, remainder: &mut f32) -> i8 {
    let limit = f32::from(MAX_SCROLL_STEPS);
    let mut distance = 0.0;
    events.retain(|event| {
        let egui::Event::MouseWheel {
            unit,
            delta,
            modifiers,
            ..
        } = event
        else {
            return true;
        };
        if *modifiers != Modifiers::NONE
            || !delta.x.is_finite()
            || !delta.y.is_finite()
            || delta.y == 0.0
            || delta.x.abs() > delta.y.abs()
        {
            return true;
        }
        let steps = match unit {
            egui::MouseWheelUnit::Point => delta.y / SCROLL_POINTS_PER_STEP,
            egui::MouseWheelUnit::Line => delta.y,
            egui::MouseWheelUnit::Page => delta.y.signum(),
        };
        distance = (distance + steps.clamp(-limit, limit)).clamp(-limit, limit);
        false
    });
    if distance == 0.0 {
        return 0;
    }
    if remainder.is_sign_negative() != distance.is_sign_negative() {
        *remainder = 0.0;
    }
    let total = (distance + *remainder).clamp(-limit, limit);
    let steps = total.trunc() as i8;
    *remainder = total - f32::from(steps);
    steps * VOLUME_STEP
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
    fn speed_shortcuts_step_through_three_times_and_stop_at_five_times() {
        for (current, slower, faster) in [
            (10, 10, 20),
            (100, 90, 110),
            (300, 290, 310),
            (490, 480, 500),
            (500, 490, 500),
        ] {
            assert_eq!(
                speed_shortcuts(current),
                [
                    (Key::OpenBracket, slower),
                    (Key::CloseBracket, faster),
                    (Key::Backspace, 100),
                ]
            );
        }
    }

    #[test]
    fn wheel_volume_counts_detents_and_caps_a_large_scroll() {
        let mut remainder = 0.0;
        for (vertical, expected) in [(1.0, 5), (2.0, 10), (-1.0, -5), (1000.0, 100)] {
            let mut events = vec![wheel_event(
                egui::MouseWheelUnit::Line,
                0.0,
                vertical,
                Modifiers::NONE,
            )];
            assert_eq!(wheel_volume_change(&mut events, &mut remainder), expected);
            assert!(events.is_empty());
        }
    }

    #[test]
    fn wheel_volume_accumulates_pixel_scroll_and_keeps_other_gestures() {
        let mut remainder = 0.0;
        let mut events = vec![
            wheel_event(egui::MouseWheelUnit::Point, 0.0, 20.0, Modifiers::NONE),
            wheel_event(egui::MouseWheelUnit::Line, 2.0, 1.0, Modifiers::NONE),
            wheel_event(egui::MouseWheelUnit::Line, 0.0, 1.0, Modifiers::CTRL),
        ];
        assert_eq!(wheel_volume_change(&mut events, &mut remainder), 0);
        assert_eq!(events.len(), 2);
        events.push(wheel_event(
            egui::MouseWheelUnit::Point,
            0.0,
            20.0,
            Modifiers::NONE,
        ));
        assert_eq!(
            wheel_volume_change(&mut events, &mut remainder),
            VOLUME_STEP
        );
        assert_eq!(events.len(), 2);
    }

    fn wheel_event(
        unit: egui::MouseWheelUnit,
        x: f32,
        y: f32,
        modifiers: Modifiers,
    ) -> egui::Event {
        egui::Event::MouseWheel {
            unit,
            delta: egui::vec2(x, y),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers,
        }
    }

    #[test]
    fn failed_selection_does_not_pin_controls_or_replace_playback_failure() -> io::Result<()> {
        use eframe::App;

        let (control, _peer) = protocol::control_socket_pair()?;
        let (sender, responses) = mpsc::sync_channel(1);
        let mut window = PlayerWindow {
            render: None,
            playback: PlaybackState::Playing,
            paused: false,
            fullscreen: false,
            controls_hidden: false,
            controls_deadline: None,
            control: control.as_fd(),
            responses,
            selecting: true,
            loading_video: false,
            adding_track: false,
            subtitle_delay_ms: 0,
            failure: None,
            notification: None,
            decoder: None,
            speed: DEFAULT_SPEED,
            volume_scroll: 0.0,
            position: None,
            duration: None,
            scrub: None,
            playback_error: &RefCell::new(None),
            paint_error: Arc::new(OnceLock::new()),
            video_paint: Arc::new(CallbackFn::new(|_, _| {})),
        };
        let context = egui::Context::default();
        let mut frame = eframe::Frame::_new_kittest();
        let mut draw = |window: &mut PlayerWindow<'_>, events| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            context
                .run_ui(input, |ui| {
                    window.logic(ui.ctx(), &mut frame);
                    window.ui(ui, &mut frame);
                })
                .drop_without_applying_deltas();
        };

        sender
            .send(PlayerResponse::Selection(Some(
                SelectionError::FileUnavailable,
            )))
            .map_err(io::Error::other)?;
        draw(&mut window, vec![]);
        assert!(window.notification.is_some() && window.controls_deadline.is_some());

        window.position = Some(1.0);
        draw(
            &mut window,
            vec![egui::Event::Key {
                key: Key::H,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(window.controls_hidden && window.notification.is_none());
        assert!(window.position.is_none());

        window.reset_playback(PlaybackState::Error);
        window.failure = Some("Playback failed".into());
        window.notification = Some(Notification {
            message: "Selection failed".into(),
            expires: Instant::now(),
        });
        draw(&mut window, vec![]);
        assert!(window.notification.is_none());
        assert_eq!(window.failure.as_deref(), Some("Playback failed"));
        Ok(())
    }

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
