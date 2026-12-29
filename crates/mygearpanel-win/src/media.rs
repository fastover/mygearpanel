//! Event-driven watcher for the currently playing media track on Windows.
//!
//! Uses Windows Global System Media Transport Controls (GSMTC) so the worker
//! wakes only when the active media session, track metadata or playback state
//! changes. Zero polling; stops and unregisters all handlers when dropped.
//!
//! Track titles and artist names are private: [`NowPlaying`]'s `Debug`
//! implementation omits them so they never reach logs.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use mygearpanel_core::WaitHandle;
use windows::Foundation::{AsyncOperationCompletedHandler, IAsyncOperation, TypedEventHandler};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows_core::RuntimeType;

use crate::Error;
use crate::screenshot::ComApartment;
use crate::wake::{WakeEvent, wait_for_any};

/// Maximum time to wait for a single `WinRT` media async operation before
/// cancelling it so a stalled player cannot block the watcher or `Drop`.
const ASYNC_TIMEOUT: Duration = Duration::from_secs(2);

/// Whether a Windows media session is currently playing or paused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    /// Media is actively playing.
    Playing,
    /// Media is paused.
    Paused,
}

/// Track metadata reported by Windows media controls.
///
/// `Debug` omits `title` and `artist` so track names never reach logs.
#[derive(Clone, PartialEq, Eq)]
pub struct NowPlaying {
    /// Track title, trimmed of surrounding whitespace.
    pub title: String,
    /// Artist name, trimmed of surrounding whitespace.
    pub artist: String,
    /// Current playback state.
    pub state: PlaybackState,
}

impl fmt::Debug for NowPlaying {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NowPlaying")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

/// Watches Windows media controls on a dedicated thread until dropped.
///
/// Notifies the listener only when the current track or playback state
/// changes. Dropping the watcher unregisters all `WinRT` event handlers and
/// joins the thread.
pub struct MediaWatcher {
    stop: Arc<StopSignal>,
    thread: Option<JoinHandle<()>>,
}

impl MediaWatcher {
    /// Starts watching Windows media controls and calls `listener` whenever
    /// the playing track or playback state changes.
    ///
    /// Dropping the returned watcher waits for any in-progress `listener` call
    /// to return, so `listener` must not block on the thread that drops it.
    ///
    /// # Errors
    ///
    /// Returns an error if the wake events or watcher thread cannot be created.
    pub fn start(listener: impl FnMut(Option<NowPlaying>) + Send + 'static) -> Result<Self, Error> {
        let stop = Arc::new(StopSignal::new()?);
        let session_changed = Arc::new(WakeEvent::new()?);
        let info_changed = Arc::new(WakeEvent::new()?);
        let thread_stop = Arc::clone(&stop);
        let thread = thread::Builder::new()
            .name("media-watch".to_owned())
            .spawn(move || {
                let Ok(_com) = ComApartment::enter_multithreaded() else {
                    return;
                };
                // All WinRT objects live inside `watch_loop` and drop before
                // `_com` uninitializes the COM apartment.
                watch_loop(&thread_stop, &session_changed, &info_changed, listener);
            })?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl fmt::Debug for MediaWatcher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MediaWatcher").finish_non_exhaustive()
    }
}

impl Drop for MediaWatcher {
    fn drop(&mut self) {
        self.stop.signal();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Latching stop signal backed by an [`AtomicBool`] and a [`WakeEvent`].
///
/// Checking [`is_stopped`](Self::is_stopped) never consumes the underlying
/// auto-reset [`WakeEvent`], so a wait that runs afterwards still wakes at once.
struct StopSignal {
    stopped: AtomicBool,
    event: WakeEvent,
}

impl StopSignal {
    fn new() -> Result<Self, Error> {
        Ok(Self {
            stopped: AtomicBool::new(false),
            event: WakeEvent::new()?,
        })
    }

    fn signal(&self) {
        self.stopped.store(true, Ordering::Release);
        self.event.set();
    }

    fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    fn handle(&self) -> WaitHandle {
        self.event.handle()
    }
}

/// Result of reading a GSMTC session's current state.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ReadOutcome {
    /// A track is playing or paused.
    Track(NowPlaying),
    /// No active track (stopped, closed, opened or empty metadata).
    Idle,
    /// Brief transition between two tracks: keep the previous track visible.
    Changing,
}

/// Active GSMTC session together with its registered event handler tokens.
struct WatchedSession {
    session: GlobalSystemMediaTransportControlsSession,
    media_token: Option<i64>,
    playback_token: Option<i64>,
}

impl Drop for WatchedSession {
    fn drop(&mut self) {
        if let Some(token) = self.media_token {
            let _ = self.session.RemoveMediaPropertiesChanged(token);
        }
        if let Some(token) = self.playback_token {
            let _ = self.session.RemovePlaybackInfoChanged(token);
        }
    }
}

/// Subscribes to GSMTC events and forwards changes until `stop` is signalled.
fn watch_loop(
    stop: &Arc<StopSignal>,
    session_changed: &Arc<WakeEvent>,
    info_changed: &Arc<WakeEvent>,
    mut listener: impl FnMut(Option<NowPlaying>),
) {
    let Ok(request) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else {
        return;
    };
    let Some(manager) = await_operation(&request, stop) else {
        return;
    };
    if stop.is_stopped() {
        return;
    }

    let on_session = {
        let signal = Arc::clone(session_changed);
        TypedEventHandler::new(move |_, _| {
            signal.set();
            Ok(())
        })
    };
    let manager_token = manager.CurrentSessionChanged(&on_session).ok();

    let mut watched = attach_current(&manager, info_changed);
    let mut last_sent: Option<NowPlaying> = None;
    let initial = watched.as_ref().map_or(ReadOutcome::Idle, |active| {
        read_now_playing(&active.session, stop)
    });
    if !stop.is_stopped() {
        apply_outcome(initial, &mut last_sent, &mut listener);
    }

    let handles = [
        stop.handle(),
        session_changed.handle(),
        info_changed.handle(),
    ];
    while !stop.is_stopped() {
        let Ok(Some(index)) = wait_for_any(&handles, None) else {
            break;
        };
        match index {
            0 => break,
            1 => {
                drop(watched.take());
                watched = attach_current(&manager, info_changed);
            }
            2 => {}
            _ => continue,
        }
        if stop.is_stopped() {
            break;
        }
        let outcome = watched.as_ref().map_or(ReadOutcome::Idle, |active| {
            read_now_playing(&active.session, stop)
        });
        if stop.is_stopped() {
            break;
        }
        apply_outcome(outcome, &mut last_sent, &mut listener);
    }

    drop(watched);
    if let Some(token) = manager_token {
        let _ = manager.RemoveCurrentSessionChanged(token);
    }
}

/// Applies `outcome` to `last_sent` and notifies `listener` only on a real
/// change, preserving `last_sent` across brief `Changing` transitions.
fn apply_outcome(
    outcome: ReadOutcome,
    last_sent: &mut Option<NowPlaying>,
    listener: &mut impl FnMut(Option<NowPlaying>),
) {
    let current = match outcome {
        ReadOutcome::Track(track) => Some(track),
        ReadOutcome::Idle => None,
        ReadOutcome::Changing => return,
    };
    if current != *last_sent {
        last_sent.clone_from(&current);
        listener(current);
    }
}

/// Waits for `operation` to complete, cancelling it and returning `None` if
/// `stop` is signalled or [`ASYNC_TIMEOUT`] elapses.
fn await_operation<T: RuntimeType + 'static>(
    operation: &IAsyncOperation<T>,
    stop: &StopSignal,
) -> Option<T> {
    if stop.is_stopped() {
        let _ = operation.Cancel();
        return None;
    }
    let done = Arc::new(WakeEvent::new().ok()?);
    let signal = Arc::clone(&done);
    let on_complete = AsyncOperationCompletedHandler::new(move |_, _| {
        signal.set();
        Ok(())
    });
    operation.SetCompleted(&on_complete).ok()?;
    if stop.is_stopped() {
        let _ = operation.Cancel();
        return None;
    }
    let handles = [stop.handle(), done.handle()];
    match wait_for_any(&handles, Some(ASYNC_TIMEOUT)) {
        Ok(Some(1)) if !stop.is_stopped() => operation.GetResults().ok(),
        _ => {
            let _ = operation.Cancel();
            None
        }
    }
}

/// Attaches property and playback-state handlers to the manager's current session.
fn attach_current(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    info_changed: &Arc<WakeEvent>,
) -> Option<WatchedSession> {
    let session = manager.GetCurrentSession().ok()?;
    let on_media = {
        let signal = Arc::clone(info_changed);
        TypedEventHandler::new(move |_, _| {
            signal.set();
            Ok(())
        })
    };
    let on_playback = {
        let signal = Arc::clone(info_changed);
        TypedEventHandler::new(move |_, _| {
            signal.set();
            Ok(())
        })
    };
    let media_token = session.MediaPropertiesChanged(&on_media).ok();
    let playback_token = session.PlaybackInfoChanged(&on_playback).ok();
    Some(WatchedSession {
        session,
        media_token,
        playback_token,
    })
}

/// Reads the track title, artist and playback state of `session`, preserving
/// the previous track during `Changing` transitions.
fn read_now_playing(
    session: &GlobalSystemMediaTransportControlsSession,
    stop: &StopSignal,
) -> ReadOutcome {
    let Ok(info) = session.GetPlaybackInfo() else {
        return ReadOutcome::Idle;
    };
    let Ok(status) = info.PlaybackStatus() else {
        return ReadOutcome::Idle;
    };
    let state = match status {
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing => PlaybackState::Playing,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused => PlaybackState::Paused,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Changing => {
            return ReadOutcome::Changing;
        }
        _ => return ReadOutcome::Idle,
    };
    let Ok(request) = session.TryGetMediaPropertiesAsync() else {
        return ReadOutcome::Idle;
    };
    let Some(properties) = await_operation(&request, stop) else {
        return ReadOutcome::Idle;
    };
    let title = properties
        .Title()
        .map_or_default(|text| text.to_string_lossy().trim().to_owned());
    let artist = properties
        .Artist()
        .map_or_default(|text| text.to_string_lossy().trim().to_owned());
    if title.is_empty() && artist.is_empty() {
        return ReadOutcome::Idle;
    }
    ReadOutcome::Track(NowPlaying {
        title,
        artist,
        state,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn now_playing_debug_omits_title_and_artist() {
        let track = NowPlaying {
            title: "Secret Track Title".to_owned(),
            artist: "Private Artist".to_owned(),
            state: PlaybackState::Playing,
        };

        let formatted = format!("{track:?}");

        assert!(!formatted.contains("Secret"));
        assert!(!formatted.contains("Private"));
        assert!(formatted.contains("Playing"));
    }

    #[test]
    fn stop_signal_stays_latched_and_still_wakes_subsequent_wait() {
        let stop = StopSignal::new().unwrap();
        stop.signal();

        // Repeated checks must not consume the underlying WakeEvent.
        assert!(stop.is_stopped());
        assert!(stop.is_stopped());
        assert_eq!(
            wait_for_any(&[stop.handle()], Some(Duration::ZERO)).unwrap(),
            Some(0)
        );
    }

    #[test]
    fn changing_outcome_keeps_last_track_without_notifying_listener() {
        let track = NowPlaying {
            title: "First".to_owned(),
            artist: "Artist".to_owned(),
            state: PlaybackState::Playing,
        };
        let mut last = None;
        let mut calls = Vec::new();

        apply_outcome(ReadOutcome::Track(track.clone()), &mut last, &mut |value| {
            calls.push(value);
        });
        apply_outcome(ReadOutcome::Changing, &mut last, &mut |value| {
            calls.push(value);
        });
        apply_outcome(ReadOutcome::Idle, &mut last, &mut |value| {
            calls.push(value);
        });

        assert_eq!(calls, vec![Some(track), None]);
    }

    #[test]
    fn media_watcher_starts_and_stops_cleanly() {
        let watcher = MediaWatcher::start(|_| {}).unwrap();

        drop(watcher);
    }
}
