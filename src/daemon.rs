use crate::player::gstreamer::{spawn_player, PlayerCommand, PlayerEvent};
use std::error::Error;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender, TryRecvError};
use std::thread;
use std::time::Duration;

enum ClientInput {
    Command(usize, PlayerCommand),
    Disconnected(usize),
}

pub fn run() -> Result<(), Box<dyn Error>> {
    let socket_path = socket_path()?;
    let parent = socket_path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "Socket path has no parent directory")
    })?;
    fs::create_dir_all(parent)?;
    fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;

    if socket_path.exists() {
        match UnixStream::connect(&socket_path) {
            Ok(_) => return Err(io::Error::new(io::ErrorKind::AddrInUse, "CyberRadio daemon is already running").into()),
            Err(_) => fs::remove_file(&socket_path)?,
        }
    }

    let listener = UnixListener::bind(&socket_path)?;
    fs::set_permissions(&socket_path, fs::Permissions::from_mode(0o600))?;
    listener.set_nonblocking(true)?;

    let (player_tx, player_events, player_worker) = spawn_player();
    match player_events.recv_timeout(Duration::from_secs(5)) {
        Ok(PlayerEvent::Status { station: None, .. }) => {}
        Ok(PlayerEvent::Error { message, .. }) => {
            let _ = player_worker.join();
            let _ = fs::remove_file(&socket_path);
            return Err(io::Error::other(message).into());
        }
        Ok(_) => {}
        Err(error) => {
            let _ = player_tx.send(PlayerCommand::Shutdown);
            let _ = player_worker.join();
            let _ = fs::remove_file(&socket_path);
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("Audio engine did not initialize: {error}"),
            )
            .into());
        }
    }
    let (input_tx, input_rx) = mpsc::channel();
    let mut client_writer: Option<UnixStream> = None;
    let mut client_reader_stream: Option<UnixStream> = None;
    let mut active_client_id: Option<usize> = None;
    let mut next_client_id = 1usize;
    let mut running = true;

    println!("CyberRadio daemon listening on {}", socket_path.display());

    while running {
        if player_worker.is_finished() {
            return Err(io::Error::other("Audio worker stopped unexpectedly").into());
        }

        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_read_timeout(Some(Duration::from_secs(2)))?;
                let handshake_stream = stream.try_clone()?;
                let mut handshake_reader = BufReader::new(handshake_stream);
                let mut handshake = String::new();
                let handshake_result = handshake_reader.read_line(&mut handshake);
                if handshake_result.is_err() {
                    continue;
                }
                let _ = stream.set_read_timeout(None);

                match handshake.trim_end() {
                    "HELLO" => {
                        if let Some(old_stream) = client_reader_stream.take() {
                            let _ = old_stream.shutdown(std::net::Shutdown::Both);
                        }
                        let writer = stream.try_clone()?;
                        let reader = stream.try_clone()?;
                        let client_id = next_client_id;
                        next_client_id = next_client_id.wrapping_add(1).max(1);
                        client_writer = Some(writer);
                        client_reader_stream = Some(stream);
                        active_client_id = Some(client_id);
                        spawn_client_reader(reader, input_tx.clone(), client_id);
                        println!("UI client {client_id} connected");
                    }
                    "SHUTDOWN" => {
                        let _ = input_tx.send(ClientInput::Command(0, PlayerCommand::Shutdown));
                    }
                    _ => {
                        eprintln!("Rejected connection without a valid handshake");
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            Err(error) => return Err(error.into()),
        }

        loop {
            match input_rx.try_recv() {
                Ok(ClientInput::Command(client_id, PlayerCommand::Shutdown)) if client_id == 0 || Some(client_id) == active_client_id => {
                    running = false;
                    break;
                }
                Ok(ClientInput::Command(client_id, command)) if Some(client_id) == active_client_id => {
                    if player_tx.send(command).is_err() {
                        running = false;
                        break;
                    }
                }
                Ok(ClientInput::Command(_, _)) => {}
                Ok(ClientInput::Disconnected(client_id)) if Some(client_id) == active_client_id => {
                    client_writer = None;
                    client_reader_stream = None;
                    active_client_id = None;
                    println!("UI client disconnected");
                }
                Ok(ClientInput::Disconnected(_)) => {}
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    running = false;
                    break;
                }
            }
        }

        while let Ok(event) = player_events.try_recv() {
            let write_result = client_writer
                .as_mut()
                .map(|writer| write_player_event(writer, event));
            if let Some(Err(error)) = write_result {
                eprintln!("UI client write failed: {error}");
                client_writer = None;
                client_reader_stream = None;
                active_client_id = None;
            }
        }

        thread::sleep(Duration::from_millis(20));
    }

    if let Some(stream) = client_reader_stream {
        let _ = stream.shutdown(std::net::Shutdown::Both);
    }
    let _ = player_tx.send(PlayerCommand::Shutdown);
    if player_worker.join().is_err() {
        eprintln!("Audio worker terminated unexpectedly");
    }
    drop(listener);
    let _ = fs::remove_file(&socket_path);
    println!("CyberRadio daemon stopped");
    Ok(())
}

pub fn stop() -> Result<(), Box<dyn Error>> {
    let socket_path = socket_path()?;
    let mut stream = UnixStream::connect(socket_path)?;
    stream.write_all(b"SHUTDOWN\n")?;
    stream.flush()?;
    Ok(())
}

fn spawn_client_reader(stream: UnixStream, sender: Sender<ClientInput>, client_id: usize) {
    thread::spawn(move || {
        let reader = BufReader::new(stream);
        for line in reader.lines() {
            match line {
                Ok(line) => match parse_command(&line) {
                    Ok(command) => {
                        if sender.send(ClientInput::Command(client_id, command)).is_err() {
                            return;
                        }
                    }
                    Err(error) => eprintln!("Ignoring invalid UI command: {error}"),
                },
                Err(error) => {
                    eprintln!("UI socket read failed: {error}");
                    break;
                }
            }
        }
        let _ = sender.send(ClientInput::Disconnected(client_id));
    });
}

fn parse_command(line: &str) -> io::Result<PlayerCommand> {
    if line == "STOP" {
        return Ok(PlayerCommand::Stop);
    }
    if line == "SHUTDOWN" {
        return Ok(PlayerCommand::Shutdown);
    }

    let mut fields = line.splitn(3, '\t');
    let command = fields.next().unwrap_or_default();
    let station = fields.next().unwrap_or_default().to_owned();
    let uri = fields.next().unwrap_or_default().to_owned();

    if station.is_empty() || !(uri.starts_with("http://") || uri.starts_with("https://")) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Expected command, station and HTTP(S) URL"));
    }

    match command {
        "PLAY" => Ok(PlayerCommand::Play { uri, station }),
        "TOGGLE" => Ok(PlayerCommand::Toggle { uri, station }),
        _ => Err(io::Error::new(io::ErrorKind::InvalidData, "Unknown command")),
    }
}

fn write_player_event(stream: &mut UnixStream, event: PlayerEvent) -> io::Result<()> {
    let line = match event {
        PlayerEvent::Status { station, status } => {
            format!("STATUS\t{}\t{}", clean(station.as_deref().unwrap_or_default()), clean(&status))
        }
        PlayerEvent::Error { station, message } => {
            format!("ERROR\t{}\t{}", clean(station.as_deref().unwrap_or_default()), clean(&message))
        }
        PlayerEvent::Metadata { artist, title } => {
            format!("METADATA\t{}\t{}", clean(&artist), clean(&title))
        }
    };
    stream.write_all(line.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()
}

fn clean(value: &str) -> String {
    value.replace("\t", " ").replace("\n", " ").replace("\r", " ")
}

pub(crate) fn socket_path() -> Result<PathBuf, Box<dyn Error>> {
    if let Some(path) = std::env::var_os("CYBERRADIO_SOCKET") {
        return Ok(PathBuf::from(path));
    }
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR").ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, "XDG_RUNTIME_DIR is not set")
    })?;
    Ok(PathBuf::from(runtime_dir).join("cyberradio").join("cyberradio.sock"))
}
