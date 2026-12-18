use std::error::Error;
use std::fs;
use std::io;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Station {
    pub id: String,
    pub name: String,
    pub stream_url: String,
}

pub fn default_stations() -> Vec<Station> {
    vec![
        Station {
            id: "radio-paradise".into(),
            name: "Radio Paradise".into(),
            stream_url: "https://stream.radioparadise.com/mp3-128".into(),
        },
        Station {
            id: "soma-groove".into(),
            name: "SomaFM Groove Salad".into(),
            stream_url: "https://ice.somafm.com/groovesalad".into(),
        },
        Station {
            id: "bbc-6".into(),
            name: "BBC Radio 6 Music".into(),
            stream_url: "https://stream.live.vc.bbcmedia.co.uk/bbc_6music".into(),
        },
    ]
}

pub fn find_station(stations: &[Station], id: &str) -> Option<Station> {
    stations.iter().find(|station| station.id == id).cloned()
}

pub fn create_station_id(name: &str, stations: &[Station]) -> String {
    let slug = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");

    let base = if slug.is_empty() { "station" } else { &slug };
    let mut candidate = base.to_owned();
    let mut suffix = 2;

    while stations.iter().any(|station| station.id == candidate) {
        candidate = format!("{base}-{suffix}");
        suffix += 1;
    }

    candidate
}

pub fn load_stations() -> Result<Vec<Station>, Box<dyn Error>> {
    let path = station_file_path()?;

    match fs::read_to_string(&path) {
        Ok(contents) => parse_stations(&contents),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let stations = default_stations();
            save_stations(&stations)?;
            Ok(stations)
        }
        Err(error) => Err(error.into()),
    }
}

pub fn save_stations(stations: &[Station]) -> Result<(), Box<dyn Error>> {
    let path = station_file_path()?;
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "Station config path has no parent")
    })?;
    fs::create_dir_all(parent)?;

    let mut contents = String::from("# CyberRadio station list v1\n");
    for station in stations {
        if [station.id.as_str(), station.name.as_str(), station.stream_url.as_str()]
            .iter()
            .any(|value| value.chars().any(|character| matches!(character, '\t' | '\n' | '\r')))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Station fields cannot contain tabs or newlines",
            )
            .into());
        }

        contents.push_str(&station.id);
        contents.push('\t');
        contents.push_str(&station.name);
        contents.push('\t');
        contents.push_str(&station.stream_url);
        contents.push('\n');
    }

    let temporary_path = path.with_extension("tmp");
    fs::write(&temporary_path, contents)?;
    fs::rename(temporary_path, path)?;
    Ok(())
}

fn parse_stations(contents: &str) -> Result<Vec<Station>, Box<dyn Error>> {
    let mut stations = Vec::new();

    for (line_number, line) in contents.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let mut fields = line.splitn(3, '\t');
        let id = fields.next().unwrap_or_default();
        let name = fields.next().unwrap_or_default();
        let stream_url = fields.next().unwrap_or_default();

        if id.is_empty() || name.trim().is_empty() || stream_url.trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Invalid station entry on line {}", line_number + 1),
            )
            .into());
        }

        if stations.iter().any(|station: &Station| station.id == id) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Duplicate station ID on line {}", line_number + 1),
            )
            .into());
        }

        stations.push(Station {
            id: id.to_owned(),
            name: name.to_owned(),
            stream_url: stream_url.to_owned(),
        });
    }

    Ok(stations)
}

fn station_file_path() -> Result<PathBuf, Box<dyn Error>> {
    let config_root = if let Some(path) = std::env::var_os("XDG_CONFIG_HOME") {
        PathBuf::from(path)
    } else if let Some(home) = std::env::var_os("HOME") {
        PathBuf::from(home).join(".config")
    } else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Neither XDG_CONFIG_HOME nor HOME is set",
        )
        .into());
    };

    Ok(config_root.join("cyberradio").join("stations.tsv"))
}
