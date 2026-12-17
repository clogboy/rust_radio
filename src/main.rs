mod core;
mod player;

use crate::core::{find_station, Station};
use player::gstreamer::{spawn_player, PlayerCommand, PlayerEvent};

use slint::ComponentHandle;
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
    let ui = MainWindow::new()?;
    let (command_tx, event_rx, worker) = spawn_player();
    let selected_station: Rc<RefCell<Option<Station>>> = Rc::new(RefCell::new(None));

    let play_tx = command_tx.clone();
    let play_station = Rc::clone(&selected_station);
    let play_ui = ui.as_weak();
    ui.on_play_requested(move || {
        let Some(station) = *play_station.borrow() else {
            if let Some(ui) = play_ui.upgrade() {
                ui.set_connection_status("Select a station first".into());
            }
            return;
        };

        if play_tx.send(PlayerCommand::Play {
            uri: station.stream_url.to_owned(),
            station: station.name.to_owned(),
        }).is_err() {
            if let Some(ui) = play_ui.upgrade() {
                ui.set_connection_status("Audio engine is unavailable".into());
            }
        } else if let Some(ui) = play_ui.upgrade() {
            ui.set_connection_status("Connecting…".into());
        }
    });

    let pause_tx = command_tx.clone();
    let pause_ui = ui.as_weak();
    ui.on_pause_requested(move || {
        if pause_tx.send(PlayerCommand::Pause).is_err() {
            if let Some(ui) = pause_ui.upgrade() {
                ui.set_connection_status("Audio engine is unavailable".into());
            }
        }
    });


    let resume_tx = command_tx.clone();
    let resume_ui = ui.as_weak();
    ui.on_resume_requested(move || {
        if resume_tx.send(PlayerCommand::Resume).is_err() {
            if let Some(ui) = resume_ui.upgrade() {
                ui.set_connection_status("Audio engine is unavailable".into());
            }
        }
    });

    let stop_tx = command_tx.clone();
    let stop_ui = ui.as_weak();
    ui.on_stop_requested(move || {
        if stop_tx.send(PlayerCommand::Stop).is_err() {
            if let Some(ui) = stop_ui.upgrade() {
                ui.set_connection_status("Audio engine is unavailable".into());
            }
        }
    });

    let select_station = Rc::clone(&selected_station);
    let select_ui = ui.as_weak();
    ui.on_station_selected(move |station_id| {
        let station = find_station(station_id.as_str());
        *select_station.borrow_mut() = station;

        if let Some(ui) = select_ui.upgrade() {
            match station {
                Some(station) => {
                    ui.set_current_station(station.name.into());
                    ui.set_connection_status("Ready".into());
                }
                None => {
                    ui.set_current_station("Unknown station".into());
                    ui.set_connection_status("Station not configured".into());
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
            Ok(PlayerEvent::Status { status, .. }) => println!("{status}"),
            Ok(PlayerEvent::Error { message, .. }) => {
                let _ = command_tx.send(PlayerCommand::Shutdown);
                let _ = worker.join();
                return Err(io::Error::other(message).into());
            }
            Err(_) => break,
        }
    }

    let _ = command_tx.send(PlayerCommand::Shutdown);
    let _ = worker.join();
    Ok(())
}
