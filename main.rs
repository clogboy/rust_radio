
use gstreamer as gst;
use gst::prelude::*;
use std::env;
use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    // Lees URL uit command line
    let args: Vec<String> = env::args().collect();

    if args.len() != 2 {
        eprintln!("Gebruik: cyberradio <stream-url>");
        std::process::exit(1);
    }

    let uri = &args[1];

    if !uri.starts_with("http://") && !uri.starts_with("https://") {
        eprintln!("Alleen HTTP en HTTPS streams worden ondersteund.");
        std::process::exit(1);
    }

    // Initialiseer GStreamer
    gst::init()?;

    // Maak de playback pipeline
    let player = gst::ElementFactory::make("playbin")
        .build()?;

    // Stel de stream URL in
    player.set_property("uri", uri);

    // Start playback
    player.set_state(gst::State::Playing)?;

    println!("CyberRadio gestart");
    println!("Stream: {}", uri);
    println!("Druk Ctrl+C om te stoppen.");

    // Luister naar gebeurtenissen
    let bus = player.bus().expect("Geen GStreamer bus");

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
                    eprintln!("Playback fout: {}", err.error());

                    if let Some(debug) = err.debug() {
                        eprintln!("Debug: {}", debug);
                    }

                    break;
                }

                gst::MessageView::Eos(..) => {
                    println!("Stream beëindigd.");
                    break;
                }

                _ => {}
            },

            None => continue,
        }
    }

    // Stop de pipeline netjes
    player.set_state(gst::State::Null)?;

    Ok(())
}
