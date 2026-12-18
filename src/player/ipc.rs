use super::gstreamer::{PlayerCommand, PlayerEvent};
use crate::daemon::socket_path;
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

pub fn connect_player() -> io::Result<(Sender<PlayerCommand>, Receiver<PlayerEvent>, JoinHandle<()>)> {
    let mut stream = UnixStream::connect(socket_path().map_err(|error| io::Error::other(error.to_string()))?)?;
    stream.write_all(b"HELLO\\n")?;
    stream.flush()?;
    let reader_stream = stream.try_clone()?;
    let writer_stream = stream;

    let (command_tx, command_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();

    let worker = thread::spawn(move || {
        let reader = thread::spawn(move || read_events(reader_stream, event_tx));
        write_commands(writer_stream, command_rx);
        let _ = reader.join();
    });

    Ok((command_tx, event_rx, worker))
}

fn write_commands(stream: UnixStream, commands: Receiver<PlayerCommand>) {
    let mut writer = BufWriter::new(stream);
    while let Ok(command) = commands.recv() {
        let line = match command {
            PlayerCommand::Play { uri, station } => format!("PLAY\t{}\t{}", clean(&station), clean(&uri)),
            PlayerCommand::Toggle { uri, station } => format!("TOGGLE\t{}\t{}", clean(&station), clean(&uri)),
            PlayerCommand::Stop => "STOP".to_owned(),
            PlayerCommand::Shutdown => break,
        };
        if writeln!(writer, "{line}").and_then(|()| writer.flush()).is_err() {
            break;
        }
    }
    let _ = writer.get_ref().shutdown(std::net::Shutdown::Both);
}

fn read_events(stream: UnixStream, events: Sender<PlayerEvent>) {
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let Ok(line) = line else { break };
        let mut fields = line.splitn(3, '\t');
        let kind = fields.next().unwrap_or_default();
        let first = fields.next().unwrap_or_default().to_owned();
        let second = fields.next().unwrap_or_default().to_owned();

        let event = match kind {
            "STATUS" => PlayerEvent::Status {
                station: if first.is_empty() { None } else { Some(first) },
                status: second,
            },
            "ERROR" => PlayerEvent::Error {
                station: if first.is_empty() { None } else { Some(first) },
                message: second,
            },
            "METADATA" => PlayerEvent::Metadata { artist: first, title: second },
            _ => continue,
        };
        if events.send(event).is_err() {
            break;
        }
    }
}

fn clean(value: &str) -> String {
    value.replace("\t", " ").replace("\n", " ").replace("\r", " ")
}
