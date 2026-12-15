//! The desktop lab's remote control: while the setting is on (`Config::remote`, `home --remote`), the service
//! listens and its calls run on the window the user watches. The homepage and the viewer poll it once per redraw
//! (`poll_home`, `poll_viewer`), lending it what they show; a call that waits for the window (a frame drawn, a
//! scene loaded) is answered on a later poll. Each agent names itself (`hello`, src/rpc/agents.rs); the agent tag
//! (src/remote/tag.rs) lists them while any is connected and lets the user disconnect one or all. Once none is
//! connected, their caption and animations end.

use super::{Event, Service};
use crate::rpc::Options;
use crate::rpc::backend::{Lab, session_error};
use crate::rpc::host::HostKind;
use crate::rpc::host::live::{Live, LiveState, Navigate};
use crate::rpc::hub::{ConnId, Hub};
use crate::viewer::App;
use crate::viewer::session::SessionError;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// How long one poll may run calls before the window draws its frame.
const BUDGET: Duration = Duration::from_millis(8);

/// The service and what its calls share between polls.
struct Remote {
    service: Service,
    events: Receiver<(ConnId, Event)>,
    hub: Hub,
    lab: Lab,
    state: LiveState,
}

/// Whether remote control is on, as last asked (`set_enabled`); None before the first ask.
static ENABLED: Mutex<Option<bool>> = Mutex::new(None);
static REMOTE: Mutex<Option<Remote>> = Mutex::new(None);
/// The agents named at the last poll, for the tag (read while a frame is drawn, without the service's lock).
static AGENTS: Mutex<Vec<(ConnId, String)>> = Mutex::new(Vec::new());
/// The tag's Disconnect all was clicked: the next poll disconnects every client.
static DISCONNECT_ALL: AtomicBool = AtomicBool::new(false);
/// The agents the tag disconnects on the next poll.
static DISCONNECT: Mutex<Vec<ConnId>> = Mutex::new(Vec::new());

fn remote() -> MutexGuard<'static, Option<Remote>> {
    REMOTE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Turns remote control on or off; nothing happens when it already is. Off, every client is let go and the
/// endpoint and its discovery file are removed; a service that cannot start is reported once and stays off.
pub fn set_enabled(on: bool) {
    let mut enabled = ENABLED.lock().unwrap_or_else(|e| e.into_inner());
    if *enabled == Some(on) {
        return;
    }
    *enabled = Some(on);
    let mut remote = remote();
    if !on {
        // Waiting calls are answered `not-open`; dropping the service then closes every connection and removes
        // the discovery file.
        if let Some(mut old) = remote.take() {
            let error = session_error(SessionError::NotOpen);
            old.hub.fail_waiting(
                &error,
                &mut Live {
                    app: None,
                    state: &mut old.state,
                },
            );
            for (conn, line) in old.hub.take_out() {
                old.service.write(conn, &line);
            }
        }
        lock(&AGENTS).clear();
        super::caption::clear(None);
        return;
    }
    let (sender, events) = mpsc::channel();
    match Service::start(HostKind::Live, None, sender) {
        Ok(service) => {
            log::info!("remote control: listening on {}", service.endpoint());
            *remote = Some(Remote {
                service,
                events,
                hub: Hub::new(),
                lab: Lab::new(&Options {
                    default_package: None,
                    listen: false,
                }),
                state: LiveState::default(),
            });
        }
        Err(e) => log::warn!("remote control is off: {e:#}"),
    }
}

/// Where agents connect, while remote control is on.
pub fn endpoint() -> Option<crate::platform::endpoint::EndpointName> {
    remote()
        .as_ref()
        .map(|remote| remote.service.endpoint().clone())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The agents connected, by name, in the order they said `hello`.
pub fn agents() -> Vec<(ConnId, String)> {
    lock(&AGENTS).clone()
}

/// Disconnects the agent `conn`, or every client when None, on the next poll.
pub fn disconnect(conn: Option<ConnId>) {
    match conn {
        Some(conn) => lock(&DISCONNECT).push(conn),
        None => DISCONNECT_ALL.store(true, Ordering::Relaxed),
    }
}

/// Runs the calls that came in on the homepage, where no viewer is open.
pub fn poll_home() {
    poll(None);
}

/// Runs the calls that came in on the viewer `app`, before it draws its frame; the buffer it is to read the frame
/// back into, when a call waits for that (then `drawn` after the redraw).
pub fn poll_viewer(app: &mut App) -> Option<wgpu::Buffer> {
    poll(Some(app))
}

fn poll(app: Option<&mut App>) -> Option<wgpu::Buffer> {
    let mut guard = remote();
    let Remote {
        service,
        events,
        hub,
        lab,
        state,
    } = guard.as_mut()?;
    if DISCONNECT_ALL.swap(false, Ordering::Relaxed) {
        service.drop_all();
    }
    for conn in std::mem::take(&mut *lock(&DISCONNECT)) {
        service.close(conn);
    }
    let mut host = Live { app, state };
    // Every line that came in since the last poll is queued; the hub runs them within the budget.
    while let Ok((conn, event)) = events.try_recv() {
        match event {
            Event::Opened => hub.open(conn),
            Event::Line(line) => hub.push_line(conn, &line),
            Event::Closed => {
                hub.close(conn, lab, &mut host);
                // With every agent gone (left, or disconnected by the tag), what they put on screen goes too.
                if hub.connections() == 0 {
                    super::caption::clear(None);
                    lab.animations.clear();
                }
            }
        }
    }
    hub.poll(lab, &mut host, Some(BUDGET));
    for (conn, line) in hub.take_out() {
        service.write(conn, &line);
    }
    // An agent refused its name leaves once its answer is written.
    for conn in hub.take_closing() {
        service.close_after_writes(conn);
    }
    *lock(&AGENTS) = lab.agents.list();
    let Live { app, state } = host;
    app.and_then(|app| state.readback(app)).cloned()
}

/// After a redraw that read the frame back: the reads waiting for it are answered.
pub fn drawn(app: &mut App) {
    let mut guard = remote();
    let Some(Remote {
        service,
        hub,
        state,
        ..
    }) = guard.as_mut()
    else {
        return;
    };
    state.drawn(app);
    hub.complete(&mut Live {
        app: Some(app),
        state,
    });
    for (conn, line) in hub.take_out() {
        service.write(conn, &line);
    }
}

/// Where an agent's `open` asked the homepage to go, once.
pub fn take_navigation() -> Option<Navigate> {
    remote().as_mut()?.state.take_navigation()
}

/// The viewer closed: the calls waiting for its frames wait for the next one's.
pub fn left_viewer() {
    if let Some(remote) = remote().as_mut() {
        remote.state.left_viewer();
    }
}
