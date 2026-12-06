//! What the running fish is told from outside: stop, serve one more profile,
//! no longer serve a profile.
//!
//! Until 21 November 2026 stopping lived in the Discord door. It belongs to
//! the program: a fish with two doors is stopped once, not once per door.
//! Since the same day one fish serves several profiles; the window tells it
//! over the same line which ones.

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// One line of standard input, understood.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// `stop`: stop the whole fish.
    StopAll,
    /// `start NAME`: serve one more profile.
    Start(String),
    /// `stop NAME`: no longer serve this profile.
    Stop(String),
    /// `restart NAME`: load this profile anew, for example after it was
    /// changed. Unlike `stop` and `start` one after the other, this does not
    /// stop the fish even if it is its only profile.
    Restart(String),
}

/// Listens to what the fish is told: lines on standard input (this is how
/// the window talks to it) and the system's signal to stop, which counts
/// like `stop`: Ctrl+C in the terminal, on Linux also SIGTERM.
///
/// The mere end of standard input does not stop it, and the channel stays
/// open. As a service without a terminal the fish has no input at all, and
/// it should run all the same.
pub fn listen() -> UnboundedReceiver<Input> {
    let (said, heard) = unbounded_channel();
    // A thread of its own, because reading the input blocks. It may simply be
    // left behind when the program ends.
    let lines = said.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            if let Some(input) = parse(&line)
                && lines.send(input).is_err()
            {
                break;
            }
        }
    });
    on_signal(said);
    heard
}

/// Says `stop` as soon as the system wants to stop the fish.
fn on_signal(said: UnboundedSender<Input>) {
    // Registered here already, not only in the task below: a signal that comes
    // right after the start should not still kill the fish hard.
    let asked = asked_to_stop();
    tokio::spawn(async move {
        if asked.await {
            let _ = said.send(Input::StopAll);
        }
        // This sender stays alive until the program ends. If the input ends, or
        // if the signal cannot be caught, the receiver therefore sees no end of
        // the channel that would look like a signal.
        std::future::pending::<()>().await;
        drop(said);
    });
}

/// Waits for the signal to stop. Returns `false` if none can be caught.
///
/// On Unix there are two: SIGINT (Ctrl+C in the terminal) and SIGTERM. With
/// SIGTERM a service manager such as systemd stops a service, and so does a
/// plain `kill`. Until 24 November 2026 the fish caught only Ctrl+C: SIGTERM
/// ended it on the spot, without the line about switching off at the tables.
///
/// Named limits:
/// - Only the first signal counts. A second one, while the fish is stopping,
///   speeds nothing up; as before with Ctrl+C.
/// - SIGHUP (the terminal is closed) stays as the system handles it: it ends
///   the fish at once. If the fish caught it, it would no longer keep
///   running under `nohup` either.
#[cfg(unix)]
fn asked_to_stop() -> impl Future<Output = bool> {
    use tokio::signal::unix::{SignalKind, signal};
    let mut interrupt = signal(SignalKind::interrupt()).ok();
    let mut terminate = signal(SignalKind::terminate()).ok();
    async move {
        match (&mut interrupt, &mut terminate) {
            (Some(interrupt), Some(terminate)) => tokio::select! {
                got = interrupt.recv() => got.is_some(),
                got = terminate.recv() => got.is_some(),
            },
            (Some(only), None) | (None, Some(only)) => only.recv().await.is_some(),
            (None, None) => false,
        }
    }
}

/// Outside Unix there is only Ctrl+C.
#[cfg(not(unix))]
fn asked_to_stop() -> impl Future<Output = bool> {
    async { tokio::signal::ctrl_c().await.is_ok() }
}

/// Understands one line of the input. Upper and lower case does not matter
/// for the command, but it does for the name of the profile.
///
/// Some programs, PowerShell for example, put an invisible character (BOM)
/// before the first thing they write into an input. Measured on
/// 20 November 2026: without stripping it, "stop" had no effect.
pub fn parse(line: &str) -> Option<Input> {
    let line = line.trim().trim_start_matches('\u{feff}').trim();
    let mut words = line.split_whitespace();
    let command = words.next()?.to_ascii_lowercase();
    let name = words.next();
    // A third word belongs to no command. Better to do nothing than to guess.
    if words.next().is_some() {
        return None;
    }
    match (command.as_str(), name) {
        ("stop", None) => Some(Input::StopAll),
        ("stop", Some(name)) => Some(Input::Stop(name.to_owned())),
        ("start", Some(name)) => Some(Input::Start(name.to_owned())),
        ("restart", Some(name)) => Some(Input::Restart(name.to_owned())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Input, parse};

    #[test]
    fn the_word_stop_asks_to_stop_however_it_is_written() {
        assert_eq!(parse("stop"), Some(Input::StopAll));
        assert_eq!(parse("  STOP \r"), Some(Input::StopAll));
        assert_eq!(parse("\u{feff}stop"), Some(Input::StopAll), "PowerShell puts a BOM first");
        assert_eq!(parse(" \u{feff} stop "), Some(Input::StopAll));
    }

    #[test]
    fn a_profile_can_be_added_and_taken_away_by_name() {
        assert_eq!(parse("start tea-time"), Some(Input::Start("tea-time".to_owned())));
        assert_eq!(parse("  Start   probe \r"), Some(Input::Start("probe".to_owned())));
        assert_eq!(parse("stop probe"), Some(Input::Stop("probe".to_owned())));
        // The name stays as it is written.
        assert_eq!(parse("stop Probe"), Some(Input::Stop("Probe".to_owned())));
        // A changed profile is loaded anew without stopping the fish.
        assert_eq!(parse("restart probe"), Some(Input::Restart("probe".to_owned())));
    }

    #[test]
    fn anything_else_does_nothing() {
        assert_eq!(parse(""), None);
        assert_eq!(parse("start"), None, "start needs a name");
        assert_eq!(parse("stop it now"), None);
        assert_eq!(parse("nonstop"), None);
        assert_eq!(parse("restart"), None, "restart needs a name");
        assert_eq!(parse("reload probe"), None);
    }

    /// This is how systemd stops a service. The signal goes to this test run
    /// itself; because the fish catches it, the test run survives it.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_signal_of_a_service_manager_asks_to_stop() {
        use std::time::Duration;
        let (said, mut heard) = tokio::sync::mpsc::unbounded_channel();
        super::on_signal(said);
        let sent = std::process::Command::new("sh")
            .args(["-c", &format!("kill -TERM {}", std::process::id())])
            .status()
            .expect("sh runs");
        assert!(sent.success(), "the signal was not sent");
        let input = tokio::time::timeout(Duration::from_secs(5), heard.recv()).await;
        assert_eq!(input.expect("the signal was not heard"), Some(Input::StopAll));
        // The channel stays open afterwards: no end that would look like a
        // second signal.
        let more = tokio::time::timeout(Duration::from_millis(100), heard.recv()).await;
        assert!(more.is_err(), "the channel closed or spoke again: {more:?}");
    }
}
