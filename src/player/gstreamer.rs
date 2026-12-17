use gst::prelude::*;
use gstreamer as gst;

use std::net::ToSocketAddrs;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[derive(Debug)]
pub enum PlayerCommand {
    Play { uri: String, station: String },
    Pause,
    Resume,
    Stop,
    Shutdown,
}

#[derive(Debug)]
pub enum PlayerEvent {
    Status { station: Option<String>, status: String },
    Error { station: Option<String>, message: String },
    StreamInfo { host: String, ip: String },
    Metadata { artist: String, title: String },
    Buffering { percent: i32 },
}

pub fn spawn_player() -> (Sender<PlayerCommand>, Receiver<PlayerEvent>, JoinHandle<()>) {
    let (command_tx, command_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();

    let worker = thread::spawn(move || player_loop(command_rx, event_tx));

    (command_tx, event_rx, worker)
}

fn player_loop(command_rx: Receiver<PlayerCommand>, event_tx: Sender<PlayerEvent>) {
    if let Err(error) = gst::init() {
        let _ = event_tx.send(PlayerEvent::Error {
            station: None,
            message: format!("GStreamer initialization failed: {error}"),
        });
        return;
    }

    let mut pipeline: Option<gst::Element> = None;
    let mut current_station: Option<String> = None;
    let mut desired_playing = false;
    let mut running = true;

    while running {
        match command_rx.recv_timeout(Duration::from_millis(50)) {
            Ok(PlayerCommand::Play { uri, station }) => {
                if let Some(old_pipeline) = pipeline.take() {
                    let _ = old_pipeline.set_state(gst::State::Null);
                }
                current_station = Some(station);
                desired_playing = true;

                let (host, ip) = resolve_stream_host(&uri);
                let _ = event_tx.send(PlayerEvent::StreamInfo { host, ip });

                match start_pipeline(&uri) {
                    Ok(new_pipeline) => {
                        pipeline = Some(new_pipeline);
                        let _ = event_tx.send(PlayerEvent::Status {
                            station: current_station.clone(),
                            status: "Connecting…".into(),
                        });
                    }
                    Err(message) => {
                        desired_playing = false;
                        let _ = event_tx.send(PlayerEvent::Error {
                            station: current_station.clone(),
                            message,
                        });
                    }
                }
            }
            Ok(PlayerCommand::Pause) => {
                desired_playing = false;
                if let Some(active_pipeline) = pipeline.as_ref() {
                    match active_pipeline.set_state(gst::State::Paused) {
                        Ok(_) => {
                            let _ = event_tx.send(PlayerEvent::Status {
                                station: current_station.clone(),
                                status: "Pausing…".into(),
                            });
                        }
                        Err(error) => {
                            let _ = event_tx.send(PlayerEvent::Error {
                                station: current_station.clone(),
                                message: format!("Could not pause playback: {error}"),
                            });
                        }
                    }
                }
            }
            Ok(PlayerCommand::Resume) => {
                desired_playing = true;
                if let Some(active_pipeline) = pipeline.as_ref() {
                    match active_pipeline.set_state(gst::State::Playing) {
                        Ok(_) => {
                            let _ = event_tx.send(PlayerEvent::Status {
                                station: current_station.clone(),
                                status: "Resuming…".into(),
                            });
                        }
                        Err(error) => {
                            let _ = event_tx.send(PlayerEvent::Error {
                                station: current_station.clone(),
                                message: format!("Could not resume playback: {error}"),
                            });
                        }
                    }
                }
            }
            Ok(PlayerCommand::Stop) => {
                desired_playing = false;
                if let Some(active_pipeline) = pipeline.take() {
                    let _ = active_pipeline.set_state(gst::State::Null);
                }
                let _ = event_tx.send(PlayerEvent::Status {
                    station: current_station.clone(),
                    status: "Stopped".into(),
                });
                let _ = event_tx.send(PlayerEvent::Buffering { percent: 0 });
            }
            Ok(PlayerCommand::Shutdown) => running = false,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => running = false,
        }

        let mut remove_pipeline = false;

        if let Some(active_pipeline) = pipeline.as_ref() {
            if let Some(bus) = active_pipeline.bus() {
                if let Some(message) = bus.timed_pop_filtered(
                    gst::ClockTime::from_mseconds(1),
                    &[
                        gst::MessageType::Error,
                        gst::MessageType::Eos,
                        gst::MessageType::StateChanged,
                        gst::MessageType::Tag,
                        gst::MessageType::Buffering,
                    ],
                ) {
                    match message.view() {
                        gst::MessageView::Error(error) => {
                            let mut details = error.error().to_string();
                            if let Some(debug) = error.debug() {
                                details.push_str(": ");
                                details.push_str(&debug);
                            }
                            let _ = active_pipeline.set_state(gst::State::Null);
                            remove_pipeline = true;
                            desired_playing = false;
                            let _ = event_tx.send(PlayerEvent::Error {
                                station: current_station.clone(),
                                message: details,
                            });
                        }
                        gst::MessageView::Eos(..) => {
                            let _ = active_pipeline.set_state(gst::State::Null);
                            remove_pipeline = true;
                            desired_playing = false;
                            let _ = event_tx.send(PlayerEvent::Status {
                                station: current_station.clone(),
                                status: "Stream ended".into(),
                            });
                        }
                        gst::MessageView::StateChanged(state) => {
                            let is_pipeline_message = message
                                .src()
                                .is_some_and(|source| source.name() == active_pipeline.name());

                            if is_pipeline_message {
                                let status = match state.current() {
                                    gst::State::Playing => Some("Playing"),
                                    gst::State::Paused => Some("Paused"),
                                    _ => None,
                                };

                                if let Some(status) = status {
                                    let _ = event_tx.send(PlayerEvent::Status {
                                        station: current_station.clone(),
                                        status: status.into(),
                                    });
                                }
                            }
                        }
                        gst::MessageView::Tag(tag) => {
                            let tags = tag.tags();
                            let artist = tags
                                .get::<gst::tags::Artist>()
                                .map(|value| value.get().to_string())
                                .unwrap_or_default();
                            let title = tags
                                .get::<gst::tags::Title>()
                                .map(|value| value.get().to_string())
                                .unwrap_or_default();

                            if !artist.is_empty() || !title.is_empty() {
                                let _ = event_tx.send(PlayerEvent::Metadata { artist, title });
                            }
                        }
                        gst::MessageView::Buffering(buffering) => {
                            let percent = buffering.percent();
                            let _ = event_tx.send(PlayerEvent::Buffering { percent });

                            if desired_playing && percent < 100 {
                                let _ = active_pipeline.set_state(gst::State::Paused);
                                let _ = event_tx.send(PlayerEvent::Status {
                                    station: current_station.clone(),
                                    status: format!("Buffering {percent}%"),
                                });
                            } else if desired_playing && percent == 100 {
                                let _ = active_pipeline.set_state(gst::State::Playing);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        if remove_pipeline {
            pipeline = None;
            let _ = event_tx.send(PlayerEvent::Buffering { percent: 0 });
        }
    }

    if let Some(active_pipeline) = pipeline {
        let _ = active_pipeline.set_state(gst::State::Null);
    }
    let _ = event_tx.send(PlayerEvent::Status {
        station: current_station,
        status: "Audio worker stopped".into(),
    });
}

fn start_pipeline(uri: &str) -> Result<gst::Element, String> {
    if !uri.starts_with("http://") && !uri.starts_with("https://") {
        return Err("Only HTTP and HTTPS streams are supported.".into());
    }

    let player = gst::ElementFactory::make("playbin")
        .build()
        .map_err(|error| format!("Could not create GStreamer playbin: {error}"))?;

    player.set_property("uri", uri);
    player
        .set_state(gst::State::Playing)
        .map_err(|error| format!("Could not start stream: {error}"))?;

    Ok(player)
}

fn resolve_stream_host(uri: &str) -> (String, String) {
    let Some((scheme, remainder)) = uri.split_once("://") else {
        return ("—".into(), "—".into());
    };

    let authority = remainder
        .split(|character| matches!(character, '/' | '?' | '#'))
        .next()
        .unwrap_or_default()
        .rsplit('@')
        .next()
        .unwrap_or_default();

    let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
        let Some((host, suffix)) = bracketed.split_once(']') else {
            return ("—".into(), "—".into());
        };
        let port = suffix
            .strip_prefix(':')
            .and_then(|value| value.parse::<u16>().ok())
            .unwrap_or(if scheme == "https" { 443 } else { 80 });
        (host.to_owned(), port)
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        if let Ok(port) = port.parse::<u16>() {
            (host.to_owned(), port)
        } else {
            (authority.to_owned(), if scheme == "https" { 443 } else { 80 })
        }
    } else {
        (authority.to_owned(), if scheme == "https" { 443 } else { 80 })
    };

    if host.is_empty() {
        return ("—".into(), "—".into());
    }

    let ip = (host.as_str(), port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut addresses| addresses.next())
        .map(|address| address.ip().to_string())
        .unwrap_or_else(|| "DNS lookup failed".into());

    (host, ip)
}
