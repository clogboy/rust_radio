
use gstreamer as gst;
use gst::prelude::*;

use std::env;
use std::error::Error;
use std::io;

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

        [command] if command == "ui" => {
            run_ui()?;
        }

        [command] if command == "daemon" => {
            return Err(io::Error::other(
                "Daemon IPC is not implemented yet."
            ).into());
        }

        [command, uri] if command == "play-url" => {
            play_url(uri)?;
        }

        // Backwards compatibility with the original CLI.
        [uri] if uri.starts_with("http://")
            || uri.starts_with("https://") =>
        {
            play_url(uri)?;
        }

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

    ui.on_play_requested(|| {
        println!("Play requested");
    });

    ui.on_pause_requested(|| {
        println!("Pause requested");
    });

    ui.on_stop_requested(|| {
        println!("Stop requested");
    });

    ui.on_station_selected(|station_id| {
        println!("Station selected: {station_id}");
    });

    ui.on_volume_step(|step| {
        println!("Volume change requested: {step}");
    });

    ui.run()?;

    Ok(())
}

fn play_url(uri: &str) -> Result<(), Box<dyn Error>> {
    if !uri.starts_with("http://")
        && !uri.starts_with("https://")
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Only HTTP and HTTPS streams are supported."
        ).into());
    }

    gst::init()?;

    let player = gst::ElementFactory::make("playbin")
        .build()?;

    player.set_property("uri", uri);

    player.set_state(gst::State::Playing)?;

    println!("CyberRadio started");
    println!("Stream: {uri}");

    let bus = player.bus()
        .expect("No GStreamer bus available");

    loop {
        let message = bus.timed_pop_filtered(
            gst::ClockTime::NONE,
            &[
                gst::MessageType::Error,
                gst::MessageType::Eos,
            ],
        );

        match message {
            Some(msg) => match msg.view() {
                gst::MessageView::Error(err) => {
                    eprintln!("Playback error: {}", err.error());

                    if let Some(debug) = err.debug() {
                        eprintln!("Debug: {debug}");
                    }

                    break;
                }

                gst::MessageView::Eos(..) => {
                    println!("Stream ended.");
                    break;
                }

                _ => {}
            },

            None => continue,
        }
    }

    player.set_state(gst::State::Null)?;

    Ok(())
}