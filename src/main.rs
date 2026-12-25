//! Does what the command says: plays a file in a window, or prints the syntax, or prints or writes the default config.

use futures::channel::mpsc;
use gpui::{App, AppContext, TitlebarOptions, WindowOptions};
use gpui_platform_linux::{RawKey, listen_to_raw_keys};
use pdplay::{
    config::{self, Config, DEFAULT},
    files::Trash,
    launch::{self, Launch, Listener, SecondLaunch},
    opening::{Open, Opening},
    sheet::Assets,
    terminal::{self, Command, Message},
    window::{PlayerWindow, initial_settings},
};
use pdplay_engine::{
    playback::{Player, SystemOutput},
    subtitles::Subtitles,
};
use std::{
    cell::RefCell,
    env, fs,
    io::{self, Write},
    process::ExitCode,
    rc::Rc,
    sync::Arc,
};

fn main() -> ExitCode {
    terminal::report_crashes();
    let done = Command::read(env::args_os().skip(1)).and_then(run);
    let written = done.unwrap_or_else(|message| {
        // Nobody is left to tell that nobody reads it.
        let _ = message.write();
        Err(io::ErrorKind::Other.into())
    });
    if written.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// The inner result tells whether stdout still leads anywhere.
fn run(command: Command) -> Result<io::Result<()>, Message> {
    match command {
        Command::Play { config, path, subtitles } => {
            // A file may take all the memory. The system ends this program first then, and not one of the others.
            let _ = fs::write("/proc/self/oom_score_adj", "1000");
            let variable = |name: &str| env::var_os(name);
            let config = Config::load(config.as_deref(), &config::places(variable), variable)?;
            let wd = env::current_dir().unwrap_or_default();
            for path in &subtitles {
                Subtitles::read(&wd.join(path)).map_err(|error| {
                    Message::error(
                        "SUBTITLES",
                        path.to_string_lossy(),
                        format!("They cannot be read: {}", error.returned),
                    )
                })?;
            }
            play(Launch { wd, path, subtitles }, config).map(Ok)
        }
        Command::WriteConfig(path) => {
            let who = path.to_string_lossy();
            fs::write(&path, DEFAULT).map_err(|error| {
                Message::error("CONFIG", who.clone(), format!("The file cannot be written: {error}"))
            })?;
            Ok(Message::success("CONFIG", who, "The default config is written").write())
        }
        Command::Help => Ok(terminal::write_help()),
        Command::PrintConfig => Ok(io::stdout().write_all(DEFAULT.as_bytes())),
    }
}

fn play(launch: Launch, config: Config) -> Result<(), Message> {
    let sockets = launch::sockets();
    let replaces = config.second_launch == SecondLaunch::Replace;
    if replaces && sockets.as_ref().is_some_and(|sockets| launch.hand_over(sockets)) {
        return Ok(());
    }
    // The file does not wait for the window.
    let open: Open =
        Arc::new(|held, settings, card, stop| Player::open(held, settings, Arc::new(SystemOutput), card, stop));
    let opening = Opening::start(&launch, initial_settings(&config), &open);
    let (sender, launches) = mpsc::unbounded();
    let give = move |launch| {
        let _ = sender.unbounded_send(launch);
    };
    let _listener = sockets.and_then(|sockets| Listener::start(&sockets, give).ok());

    let failure = Rc::new(RefCell::new(None));
    let failed = failure.clone();
    gpui_platform::application().with_assets(Assets).run(move |cx: &mut App| {
        // Without a display GPUI would go on with a window that nobody can see.
        if cx.compositor_name() == "headless" {
            *failed.borrow_mut() = Some("There is no display".to_owned());
            // The event loop, which this stops, has not started yet.
            return cx.spawn(async move |cx| cx.update(|cx| cx.quit())).detach();
        }
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let options = WindowOptions {
            app_id: Some("pdplay".to_owned()),
            titlebar: Some(TitlebarOptions { title: Some("pdplay".into()), ..Default::default() }),
            ..Default::default()
        };
        let trash = Trash::new(|name| env::var_os(name));
        let window = cx.open_window(options, move |window, cx| {
            cx.new(|cx| {
                let player = PlayerWindow::new(launch, opening, config, trash, open, window, cx);
                player.follow(launches, window, cx);
                // They come while the platform is busy and are dealt with right after that.
                let (sender, keys) = mpsc::unbounded();
                let lost = sender.clone();
                cx.observe_window_activation(window, move |_, window, _| {
                    // The system does not tell of keys that are released later.
                    if !window.is_window_active() {
                        let _ = lost.unbounded_send(RawKey::Focused(Vec::new()));
                    }
                })
                .detach();
                listen_to_raw_keys(move |key| {
                    let _ = sender.unbounded_send(key);
                });
                player.follow_keys(keys, window, cx);
                player
            })
        });
        cx.spawn(async move |cx| {
            if let Err(error) = window.await {
                *failed.borrow_mut() = Some(error.to_string());
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
    failure.take().map_or(Ok(()), |error| {
        Err(Message::error("WINDOW", "pdplay", format!("The window cannot be opened: {error}")))
    })
}
