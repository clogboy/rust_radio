#[derive(Clone, Copy, Debug)]
pub struct Station {
    pub id: &'static str,
    pub name: &'static str,
    pub stream_url: &'static str,
}

const STATIONS: &[Station] = &[
    Station {
        id: "radio-paradise",
        name: "Radio Paradise",
        stream_url: "https://stream.radioparadise.com/mp3-128",
    },
    Station {
        id: "soma-groove",
        name: "SomaFM Groove Salad",
        stream_url: "https://ice.somafm.com/groovesalad",
    },
    Station {
        id: "bbc-6",
        name: "BBC Radio 6 Music",
        stream_url: "https://stream.live.vc.bbcmedia.co.uk/bbc_6music",
    },
];

pub fn find_station(id: &str) -> Option<Station> {
    STATIONS.iter().find(|station| station.id == id).copied()
}
