//! Opens a file in a thread of its own, because that may take long.

use crate::launch::Launch;
use futures::channel::oneshot;
use pdplay_engine::{
    error::Error,
    ffmpeg::{Card, GiveCard},
    file::{Held, Stop},
    playback::{Player, Settings},
    subtitles::Subtitles,
};
use std::{
    sync::{
        Arc,
        mpsc::{self, Sender},
    },
    thread,
};

/// Makes a player of a file.
pub type Open = Arc<dyn Fn(&Arc<Held>, Settings, GiveCard, &Stop) -> Result<Player, Error> + Send + Sync>;

/// An open file.
pub struct Playing {
    pub player: Player,
    pub held: Arc<Held>,
    /// Those that were given for it.
    pub subtitles: Vec<Arc<Subtitles>>,
}

/// A file on its way to be open. It may start before there is a window.
pub struct Opening {
    stop: Stop,
    card: Sender<Option<Card>>,
    opened: oneshot::Receiver<Result<Playing, Error>>,
}

impl Opening {
    /// `None` when no file is given.
    pub fn start(launch: &Launch, settings: Settings, open: &Open) -> Option<Result<Self, Error>> {
        let path = launch.wd.join(launch.path.as_ref()?);
        let subtitles: Vec<_> = launch.subtitles.iter().map(|path| launch.wd.join(path)).collect();
        let (stop, (card, given), (sender, opened)) = (Stop::default(), mpsc::channel(), oneshot::channel());
        let (open, stopped) = (open.clone(), stop.clone());
        let run = move || {
            let playing = Held::new(&path).map(Arc::new).and_then(|held| {
                let subtitles = subtitles.iter().map(|path| Subtitles::read(path).map(Arc::new));
                let subtitles = subtitles.collect::<Result<_, _>>()?;
                let player = open(&held, settings, &|| given.recv().ok().flatten(), &stopped)?;
                Ok(Playing { player, held, subtitles })
            });
            // When the window has gone on to another file, nobody takes this one and it is closed.
            let _ = sender.send(playing);
        };
        let thread = thread::Builder::new().name("pdplay-open".to_owned()).spawn(run);
        Some(thread.map(|_| Self { stop, card, opened }).map_err(Error::of("thread::Builder::spawn")))
    }

    /// Tells the window's card, without which a video does not open.
    pub fn give(self, card: Option<Card>) -> (Stop, oneshot::Receiver<Result<Playing, Error>>) {
        // Many files have no use for it.
        let _ = self.card.send(card);
        (self.stop, self.opened)
    }
}
