mod core;
mod player;

use crate::core::{
    create_station_id, find_station, load_stations, save_stations, Station,
};
use player::gstreamer::{spawn_player, PlayerCommand, PlayerEvent};

use slint::{ComponentHandle, ModelRc};
use std::cell::RefCell;
use std::env;
use std::error::Error;
use std::io;
use std::rc::Rc;
use std::time::Duration;

slint::include_modules!();

fn main() {
    if let Err(error) = run() {
        eprintln!("CyberRadio error: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();

    match args.as_slice() {
        [] => print_help(),
        [command] if command == "ui" => run_ui()?,
        [command] if command == "daemon" => {
            return Err(io::Error::other("Daemon IPC is not implemented yet.").into());
        }
        [command, uri] if command == "play-url" => play_url(uri)?,
        [uri] if uri.starts_with("http://") || uri.starts_with("https://") => play_url(uri)?,
        _ => print_help(),
    }

    Ok(())
}

fn print_help() {
    println!("CyberRadio");
    println!();
    println!("Usage:");
    println!("  cyberradio ui");
    println!("  cyberradio play-url <stream-url>");
    println!("  cyberradio daemon");
}

fn run_ui() -> Result<(), Box<dyn Error>> {
    let station_list = Rc::new(RefCell::new(load_stations()?));
    let ui = MainWindow::new()?;
    let (command_tx, event_rx, worker) = spawn_player();
    let selected_station: Rc<RefCell<Option<Station>>> = Rc::new(RefCell::new(None));
    let editing_station_id: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

    ui.set_stations(station_model(&station_list.borrow()));

    let play_tx = command_tx.clone();
    let play_station = Rc::clone(&selected_station);
    let play_station_list = Rc::clone(&station_list);
    let play_ui = ui.as_weak();
    ui.on_play_requested(move || {
        let Some(station) = play_station.borrow().clone() else {
            if let Some(ui) = play_ui.upgrade() {
                ui.set_connection_status("Select a preset first".into());
            }
            return;
        };

        let station_number = play_station_list
            .borrow()
            .iter()
            .position(|item| item.id == station.id)
            .map(|index| index + 1)
            .unwrap_or_default();

        if play_tx
            .send(PlayerCommand::Play {
                uri: station.stream_url,
                station: station.name,
            })
            .is_err()
        {
            if let Some(ui) = play_ui.upgrade() {
                ui.set_connection_status("Audio engine unavailable".into());
            }
        } else if let Some(ui) = play_ui.upgrade() {
            ui.set_station_number(format!("{station_number:02}").into());
            ui.set_connection_status("Connecting…".into());
            ui.set_track_artist("—".into());
            ui.set_track_title("Waiting for stream metadata".into());
            ui.set_stream_host("Resolving…".into());
            ui.set_stream_ip("Resolving…".into());
            ui.set_buffer_status("—".into());
            ui.set_server_location("Not available".into());
        }
    });

    let pause_tx = command_tx.clone();
    let pause_ui = ui.as_weak();
    ui.on_pause_requested(move || {
        if pause_tx.send(PlayerCommand::Pause).is_err() {
            if let Some(ui) = pause_ui.upgrade() {
                ui.set_connection_status("Audio engine unavailable".into());
            }
        }
    });

    let resume_tx = command_tx.clone();
    let resume_ui = ui.as_weak();
    ui.on_resume_requested(move || {
        if resume_tx.send(PlayerCommand::Resume).is_err() {
            if let Some(ui) = resume_ui.upgrade() {
                ui.set_connection_status("Audio engine unavailable".into());
            }
        }
    });

    let stop_tx = command_tx.clone();
    let stop_ui = ui.as_weak();
    ui.on_stop_requested(move || {
        if stop_tx.send(PlayerCommand::Stop).is_err() {
            if let Some(ui) = stop_ui.upgrade() {
                ui.set_connection_status("Audio engine unavailable".into());
            }
        }
    });

    let select_station_list = Rc::clone(&station_list);
    let select_station = Rc::clone(&selected_station);
    let select_ui = ui.as_weak();
    ui.on_station_selected(move |station_id| {
        let station = find_station(&select_station_list.borrow(), station_id.as_str());
        *select_station.borrow_mut() = station.clone();

        if let Some(ui) = select_ui.upgrade() {
            match station {
                Some(station) => {
                    let number = select_station_list
                        .borrow()
                        .iter()
                        .position(|item| item.id == station.id)
                        .map(|index| index + 1)
                        .unwrap_or_default();
                    ui.set_connection_status(
                        format!("Preset {number:02} selected · press PLAY").into(),
                    );
                }
                None => ui.set_connection_status("Station not found".into()),
            }
        }
    });

    let manage_ui = ui.as_weak();
    ui.on_manage_requested(move || {
        if let Some(ui) = manage_ui.upgrade() {
            ui.set_manage_mode(true);
            ui.set_management_status("Edit your station presets".into());
        }
    });

    let back_ui = ui.as_weak();
    ui.on_back_requested(move || {
        if let Some(ui) = back_ui.upgrade() {
            ui.set_manage_mode(false);
        }
    });

    let new_edit_id = Rc::clone(&editing_station_id);
    let new_ui = ui.as_weak();
    ui.on_new_station_requested(move || {
        *new_edit_id.borrow_mut() = None;
        if let Some(ui) = new_ui.upgrade() {
            ui.set_edit_name("".into());
            ui.set_edit_url("".into());
            ui.set_management_status("New station · enter name and stream URL".into());
        }
    });

    let edit_station_list = Rc::clone(&station_list);
    let edit_id = Rc::clone(&editing_station_id);
    let edit_ui = ui.as_weak();
    ui.on_edit_station_requested(move |station_id| {
        let station = find_station(&edit_station_list.borrow(), station_id.as_str());
        if let Some(station) = station {
            *edit_id.borrow_mut() = Some(station.id);
            if let Some(ui) = edit_ui.upgrade() {
                ui.set_edit_name(station.name.into());
                ui.set_edit_url(station.stream_url.into());
                ui.set_management_status("Editing station".into());
            }
        }
    });

    let save_list = Rc::clone(&station_list);
    let save_id = Rc::clone(&editing_station_id);
    let save_selected = Rc::clone(&selected_station);
    let save_ui = ui.as_weak();
    ui.on_save_station_requested(move |name, stream_url| {
        let name = name.trim().to_owned();
        let stream_url = stream_url.trim().to_owned();

        if name.is_empty() {
            if let Some(ui) = save_ui.upgrade() {
                ui.set_management_status("Station name is required".into());
            }
            return;
        }
        if !(stream_url.starts_with("http://") || stream_url.starts_with("https://")) {
            if let Some(ui) = save_ui.upgrade() {
                ui.set_management_status("Use an HTTP or HTTPS stream URL".into());
            }
            return;
        }

        let mut stations = save_list.borrow_mut();
        if let Some(id) = save_id.borrow().clone() {
            if let Some(station) = stations.iter_mut().find(|station| station.id == id) {
                station.name = name;
                station.stream_url = stream_url;
            }
        } else {
            let id = create_station_id(&name, &stations);
            stations.push(Station {
                id,
                name,
                stream_url,
            });
        }

        match save_stations(&stations) {
            Ok(()) => {
                if let Some(selected) = save_selected.borrow_mut().as_mut() {
                    if let Some(updated) = stations.iter().find(|station| station.id == selected.id)
                    {
                        *selected = updated.clone();
                    }
                }
                let selected_number = save_selected
                    .borrow()
                    .as_ref()
                    .and_then(|selected| {
                        stations
                            .iter()
                            .position(|station| station.id == selected.id)
                            .map(|index| index + 1)
                    });
                if let Some(ui) = save_ui.upgrade() {
                    ui.set_stations(station_model(&stations));
                    if let Some(number) = selected_number {
                        if let Some(selected) = save_selected.borrow().as_ref() {
                            ui.set_current_station(selected.name.clone().into());
                        }
                        ui.set_station_number(format!("{number:02}").into());
                    }
                    ui.set_management_status("Station saved".into());
                }
            }
            Err(error) => {
                if let Some(ui) = save_ui.upgrade() {
                    ui.set_management_status(format!("Could not save stations: {error}").into());
                }
            }
        }
    });

    let delete_list = Rc::clone(&station_list);
    let delete_id = Rc::clone(&selected_station);
    let delete_tx = command_tx.clone();
    let delete_ui = ui.as_weak();
    ui.on_delete_station_requested(move |station_id| {
        let mut stations = delete_list.borrow_mut();
        stations.retain(|station| station.id != station_id.as_str());

        match save_stations(&stations) {
            Ok(()) => {
                if delete_id
                    .borrow()
                    .as_ref()
                    .is_some_and(|station| station.id == station_id.as_str())
                {
                    *delete_id.borrow_mut() = None;
                    let _ = delete_tx.send(PlayerCommand::Stop);
                }
                let selected_number = delete_id.borrow().as_ref().and_then(|selected| {
                    stations
                        .iter()
                        .position(|station| station.id == selected.id)
                        .map(|index| index + 1)
                });
                if let Some(ui) = delete_ui.upgrade() {
                    ui.set_stations(station_model(&stations));
                    ui.set_management_status("Station deleted".into());
                    if let Some(number) = selected_number {
                        ui.set_station_number(format!("{number:02}").into());
                    } else {
                        ui.set_current_station("No station selected".into());
                        ui.set_station_number("--".into());
                    }
                }
            }
            Err(error) => {
                if let Some(ui) = delete_ui.upgrade() {
                    ui.set_management_status(format!("Could not save station list: {error}").into());
                }
            }
        }
    });

    let status_ui = ui.as_weak();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(100),
        move || {
            while let Ok(event) = event_rx.try_recv() {
                if let Some(ui) = status_ui.upgrade() {
                    match event {
                        PlayerEvent::Status { station, status } => {
                            if let Some(station) = station {
                                ui.set_current_station(station.into());
                            }
                            ui.set_connection_status(status.into());
                        }
                        PlayerEvent::Error { station, message } => {
                            if let Some(station) = station {
                                ui.set_current_station(station.into());
                            }
                            ui.set_connection_status(format!("Playback error: {message}").into());
                        }
                        PlayerEvent::StreamInfo { host, ip } => {
                            ui.set_stream_host(host.into());
                            ui.set_stream_ip(ip.into());
                        }
                        PlayerEvent::Metadata { artist, title } => {
                            ui.set_track_artist(if artist.is_empty() {
                                "—".into()
                            } else {
                                artist.into()
                            });
                            ui.set_track_title(if title.is_empty() {
                                "—".into()
                            } else {
                                title.into()
                            });
                        }
                        PlayerEvent::Buffering { percent } => {
                            ui.set_buffer_status(if percent == 0 {
                                "—".into()
                            } else {
                                format!("{percent}%").into()
                            });
                        }
                    }
                }
            }
        },
    );

    let result = ui.run();
    let _ = command_tx.send(PlayerCommand::Shutdown);
    if worker.join().is_err() {
        eprintln!("Audio worker terminated unexpectedly.");
    }

    result?;
    Ok(())
}

fn station_model(stations: &[Station]) -> ModelRc<StationItem> {
    let items = station_items(stations);
    ModelRc::from(items.as_slice())
}

fn station_items(stations: &[Station]) -> Vec<StationItem> {
    stations
        .iter()
        .enumerate()
        .map(|(index, station)| StationItem {
            id: station.id.clone().into(),
            name: station.name.clone().into(),
            number: format!("{:02}", index + 1).into(),
        })
        .collect()
}

fn play_url(uri: &str) -> Result<(), Box<dyn Error>> {
    if !uri.starts_with("http://") && !uri.starts_with("https://") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Only HTTP and HTTPS streams are supported.",
        )
        .into());
    }

    let (command_tx, event_rx, worker) = spawn_player();
    command_tx.send(PlayerCommand::Play {
        uri: uri.to_owned(),
        station: uri.to_owned(),
    })?;

    loop {
        match event_rx.recv() {
            Ok(PlayerEvent::Status { status, .. }) => {
                println!("{status}");
                if status == "Stream ended" {
                    break;
                }
            }
            Ok(PlayerEvent::Error { message, .. }) => {
                let _ = command_tx.send(PlayerCommand::Shutdown);
                let _ = worker.join();
                return Err(io::Error::other(message).into());
            }
            Ok(PlayerEvent::StreamInfo { host, ip }) => println!("Stream: {host} ({ip})"),
            Ok(PlayerEvent::Metadata { artist, title }) => println!("{artist} — {title}"),
            Ok(PlayerEvent::Buffering { percent }) => println!("Buffering: {percent}%"),
            Err(_) => break,
        }
    }

    let _ = command_tx.send(PlayerCommand::Shutdown);
    let _ = worker.join();
    Ok(())
}
