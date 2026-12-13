//! One thread owns the USB connection and runs jobs strictly in the order they were sent.
//! The UI thread never touches the device, and two quick clicks can't reach the mouse
//! out of order.
//!
//! In software mode the same thread also reads the mouse between jobs (button events),
//! keeps trying to connect while it's unplugged, and re-arms it after a replug.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use crate::device::{Mode, Mouse};
use crate::error::Error;
use crate::hidpp::Transport;
use crate::software::{Emit, Soft};

pub type Opener = fn() -> Result<Box<dyn Transport>, Error>;
type Job = Box<dyn FnOnce(&mut Session) + Send>;
type Connected = Mouse<Box<dyn Transport>>;

/// How long one wait for button events lasts while armed, for a connection that can't
/// wake the worker (it then polls); also the most a job waits then.
const EVENT_POLL_MS: i32 = 4;
/// Idle wait while software mode waits for the mouse to be plugged in.
const IDLE_WAIT: Duration = Duration::from_millis(500);
/// How often watching retries a mouse that is unplugged or refused the spy.
const WATCH_RETRY: Duration = Duration::from_secs(3);

/// Onboard mode (software mode off): the app only listens. The button spy reports presses
/// so the page can light up the pressed button; it changes nothing about what the buttons
/// do (that's `setButtonMap`, which is never touched here).
pub struct Watch {
    emit: Emit,
    spying: bool,
    held: u16,
    next_try: Instant,
}

/// The worker's state: an open connection (or none until needed) and software mode.
pub struct Session {
    onboard_session: u64,
    open: Opener,
    mouse: Option<Mouse<Box<dyn Transport>>>,
    pub soft: Option<Soft>,
    /// Why software mode isn't on when it should be (its settings file couldn't be read).
    /// Shown as its status until software mode is switched again.
    pub note: Option<String>,
    /// Sends the worker an empty job, to wake it when the mouse sends something.
    wake: mpsc::Sender<Job>,
    /// The connection wakes the worker itself, so it needn't poll.
    wakes: bool,
    /// Set when the app drops the `Worker`: end the loop.
    stop: bool,
    /// Listen-only button presses while software mode is off.
    watch: Option<Watch>,
}

impl Session {
    pub fn token(&self) -> u64 {
        self.soft.as_ref().map_or(self.onboard_session, |s| s.session)
    }

    pub fn check_session(&self, token: u64) -> Result<(), Error> {
        if token != self.token() {
            return Err(Error::Refused("The mode changed. Refresh before trying again.".into()));
        }
        Ok(())
    }

    /// Returns the connected mouse, connecting first if needed.
    pub fn mouse(&mut self) -> Result<&mut Mouse<Box<dyn Transport>>, Error> {
        self.connect()?;
        Ok(self.mouse.as_mut().unwrap())
    }

    /// The connected mouse (connecting if needed) and software mode, borrowed together.
    pub fn parts(&mut self) -> Result<(&mut Connected, Option<&mut Soft>), Error> {
        self.connect()?;
        Ok((self.mouse.as_mut().unwrap(), self.soft.as_mut()))
    }

    fn connect(&mut self) -> Result<(), Error> {
        if self.mouse.is_none() {
            let mut m = Mouse::new((self.open)()?);
            let tx = self.wake.clone();
            self.wakes = m.hidpp.set_waker(Box::new(move || {
                let _ = tx.send(Box::new(|_: &mut Session| {}));
            }));
            self.mouse = Some(m);
        }
        Ok(())
    }

    pub fn disconnect(&mut self) {
        self.mouse = None;
        self.wakes = false;
        if let Some(w) = self.watch.as_mut() {
            w.spying = false;
        }
        if let Some(soft) = self.soft.as_mut() {
            soft.lost();
        }
    }

    /// Retain the same software session for re-arming if launch fails.
    fn prepare_update(&mut self) -> Result<(), Error> {
        // A previous switch-off may itself have failed during handback. Only a
        // process that has never controlled the mouse can skip verification.
        if self.soft.is_none() && self.onboard_session == 0 {
            return Ok(());
        }
        let (mouse, soft) = self.parts()?;
        if let Some(soft) = soft {
            if soft.armed || (soft.ever_armed() && mouse.mode()? == Mode::Host) {
                soft.disarm(mouse)?;
            }
        }
        if mouse.mode()? != Mode::Onboard {
            return Err(Error::Refused("the mouse didn't confirm onboard mode".into()));
        }
        Ok(())
    }

    /// Takes software mode out of the session, giving the mouse back first.
    pub fn stop_software(&mut self) -> Result<(), Error> {
        let Some(mut soft) = self.soft.take() else {
            self.end_watch();
            return Ok(());
        };
        self.onboard_session = crate::software::next_session(false);
        // Disarming stops the spy: watching starts it again on its next tick.
        if let Some(w) = self.watch.as_mut() {
            w.spying = false;
            w.next_try = Instant::now();
        }
        let mut result = match self.mouse.as_mut() {
            Some(m) if soft.armed => soft.disarm(m),
            _ => Ok(()),
        };
        let dropped = matches!(&result, Err(e) if e.drops_connection());
        if dropped {
            self.mouse = None;
        }
        // The connection dropped after taking control (or just now): the mouse may still be
        // in host mode with its buttons diverted. Reopen it and hand it back if so.
        if soft.ever_armed() && self.mouse.is_none() {
            match (self.open)() {
                Ok(t) => {
                    let mut m = Mouse::new(t);
                    let _ = m.hidpp.drain();
                    match m.mode() {
                        Ok(Mode::Host) => result = soft.disarm(&mut m),
                        Ok(Mode::Onboard) => result = Ok(()),
                        Ok(_) => result = Err(Error::Refused("the mouse reported an unknown mode".into())),
                        // Can't tell whether it's still diverted: not a confirmed handback.
                        Err(e) => result = Err(e),
                    }
                    self.mouse = Some(m);
                    self.wakes = false;
                }
                // Unplugged: plugging it in again starts it on its own profiles, so
                // nothing is left diverted.
                Err(Error::NotFound(_)) => {
                    if dropped {
                        result = Ok(());
                    }
                }
                // Plugged in but can't be opened: it may still be diverted.
                Err(e) => result = Err(e),
            }
        }
        result
    }

    /// Stops watching's button spy (app quitting). Software mode, if on, owns the spy.
    pub fn end_watch(&mut self) {
        if let (Some(w), Some(m), None) = (self.watch.as_mut(), self.mouse.as_mut(), self.soft.as_ref()) {
            if w.spying {
                let _ = m.stop_spy();
                w.spying = false;
            }
        }
        self.watch = None;
    }

    /// Onboard mode: start the spy if needed, then pass each newly pressed button to the page.
    fn tick_watch(&mut self) {
        let Some(w) = self.watch.as_mut() else { return };
        if !w.spying {
            if Instant::now() < w.next_try {
                return;
            }
            w.next_try = Instant::now() + WATCH_RETRY;
            if self.mouse.is_none() && crate::hidpp::transport::g502_plugged_in() == Some(false) {
                return;
            }
            let started = (|| {
                self.connect()?;
                let m = self.mouse.as_mut().unwrap();
                m.hidpp.drain()?;
                m.start_spy()
            })();
            let w = self.watch.as_mut().unwrap();
            match started {
                Ok(()) => {
                    w.spying = true;
                    w.held = 0;
                }
                Err(e) if e.drops_connection() => self.disconnect(),
                Err(_) => {}
            }
            return;
        }
        let (Some(w), Some(m)) = (self.watch.as_mut(), self.mouse.as_mut()) else { return };
        let poll = if self.wakes { 0 } else { EVENT_POLL_MS };
        let mut wait = poll;
        loop {
            match m.hidpp.next_event(wait) {
                Ok(Some(r)) => {
                    wait = 0;
                    if let Some(held) = m.spy_event(&r) {
                        let pressed = held & !w.held;
                        w.held = held;
                        for slot in (0..16).filter(|b| pressed & (1 << b) != 0) {
                            (w.emit)("mouse-button-pressed", serde_json::json!({ "slot": slot }));
                        }
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    if e.drops_connection() {
                        self.disconnect();
                    }
                    break;
                }
            }
        }
    }

    fn wait(&self) -> Option<Duration> {
        match &self.soft {
            // Watching: woken by the mouse, or polled/retried.
            None => match &self.watch {
                None => None,
                Some(w) if w.spying && self.mouse.is_some() && self.wakes => None,
                Some(w) if w.spying && self.mouse.is_some() => Some(Duration::ZERO),
                Some(w) => Some(w.next_try.saturating_duration_since(Instant::now()).max(Duration::from_millis(50))),
            },
            // Woken by the mouse: sleep until a held button's repeat or the next check.
            Some(s) if s.armed && self.mouse.is_some() && self.wakes => Some(s.until_next_timer()),
            Some(s) if s.armed && self.mouse.is_some() => Some(Duration::ZERO),
            Some(_) => Some(IDLE_WAIT),
        }
    }

    /// Software mode: connects (if needed) and takes control of the mouse. Problems are
    /// recorded in software mode's status.
    fn arm_software(&mut self) {
        let result = (|| {
            let (m, soft) = self.parts()?;
            let soft = soft.expect("software mode is on");
            m.hidpp.drain()?;
            let armed = soft.arm(m);
            if armed.is_ok() {
                // Read the fixed facts now, in the background, so opening the page later
                // needs no USB round trips.
                let _ = m.fixed_info();
            }
            // Half-armed (say, a feature refused): give the mouse back to its onboard
            // profiles rather than leave its DPI buttons dead. Retried later.
            if matches!(&armed, Err(e) if !e.drops_connection()) {
                let _ = soft.disarm(m);
                soft.gave_up = true;
            }
            armed
        })();
        if let Err(e) = result {
            let drop = e.drops_connection() || matches!(e, Error::NotFound(_));
            if let Some(soft) = self.soft.as_mut() {
                soft.fail(&e);
            }
            if drop {
                self.disconnect();
            }
        }
    }

    /// True when software mode is on but not controlling the mouse, and may try again.
    fn needs_arming(&self) -> bool {
        matches!(&self.soft, Some(s) if !s.gave_up && !(s.armed && self.mouse.is_some()))
    }

    /// Software mode's background work: connect and arm, or read button events.
    fn tick(&mut self) {
        let Some(soft) = self.soft.as_mut() else {
            self.tick_watch();
            return;
        };
        // Software mode owns the spy while it's on.
        if let Some(w) = self.watch.as_mut() {
            w.spying = false;
        }
        if !(soft.armed && self.mouse.is_some()) {
            if soft.due() {
                self.arm_software();
            }
            return;
        }
        let m = self.mouse.as_mut().expect("checked above");
        let poll = if self.wakes { 0 } else { EVENT_POLL_MS };
        if let Err(e) = soft.tick(m, poll) {
            soft.fail(&e);
            if e.drops_connection() {
                self.disconnect();
            }
        }
    }
}

/// Runs `f` with a connected mouse, reconnecting once if the old handle went stale. In
/// software mode an unarmed mouse is armed first, so a Refresh after a replug sees it.
fn with_mouse<R>(
    session: &mut Session,
    f: impl FnOnce(&mut Connected, Option<&mut Soft>) -> Result<R, Error>,
) -> Result<R, Error> {
    let had_session = session.mouse.is_some();
    let drained = session.mouse().and_then(|m| m.hidpp.drain());
    let ready = match drained {
        Err(e) if had_session && e.drops_connection() => {
            session.disconnect();
            session.mouse().and_then(|m| m.hidpp.drain())
        }
        other => other,
    };
    if ready.is_ok() && session.needs_arming() {
        session.arm_software();
    }
    let result = ready.and_then(|()| session.parts().and_then(|(m, soft)| f(m, soft)));
    if matches!(&result, Err(e) if e.drops_connection()) {
        session.disconnect();
    }
    result
}

pub struct Worker {
    jobs: mpsc::Sender<Job>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        // The connection holds a sender too (to wake the worker), so the channel stays
        // open: ask the loop to end instead.
        let _ = self.jobs.send(Box::new(|s: &mut Session| s.stop = true));
    }
}

impl Worker {
    /// `watch`: with software mode off, light up pressed buttons on the page through it.
    pub fn spawn(open: Opener, soft: Option<Soft>, note: Option<String>, watch: Option<Emit>) -> Worker {
        let (jobs, inbox) = mpsc::channel::<Job>();
        let wake = jobs.clone();
        thread::Builder::new()
            .name("g502-usb".into())
            .spawn(move || {
                let watch = watch.map(|emit| Watch { emit, spying: false, held: 0, next_try: Instant::now() });
                let mut session = Session { onboard_session: 0, open, mouse: None, soft, note, wake, wakes: false, stop: false, watch };
                // Arm straight away, so the page's first questions see software mode.
                if catch_unwind(AssertUnwindSafe(|| session.tick())).is_err() {
                    session.disconnect();
                }
                loop {
                    let job = match session.wait() {
                        None => match inbox.recv() {
                            Ok(j) => Some(j),
                            Err(_) => break,
                        },
                        Some(d) => match inbox.recv_timeout(d) {
                            Ok(j) => Some(j),
                            Err(RecvTimeoutError::Timeout) => None,
                            Err(RecvTimeoutError::Disconnected) => break,
                        },
                    };
                    // A bug in one job must not kill the worker; start the next job fresh.
                    if let Some(job) = job {
                        if catch_unwind(AssertUnwindSafe(|| job(&mut session))).is_err() {
                            session.disconnect();
                        }
                    }
                    if session.stop {
                        break;
                    }
                    if catch_unwind(AssertUnwindSafe(|| session.tick())).is_err() {
                        session.disconnect();
                    }
                }
                let _ = session.stop_software();
                session.end_watch();
            })
            .expect("failed to start the USB worker thread");
        Worker { jobs }
    }

    fn send(&self, job: Job) -> Result<(), Error> {
        self.jobs.send(job).map_err(|_| Error::Connection("the USB worker stopped".into()))
    }

    /// Runs `f` on the worker with a connected mouse (and software mode, if on) and waits
    /// for its result.
    pub async fn run_with<R, F>(&self, f: F) -> Result<R, Error>
    where
        R: Send + 'static,
        F: FnOnce(&mut Mouse<Box<dyn Transport>>, Option<&mut Soft>) -> Result<R, Error> + Send + 'static,
    {
        let (reply, answer) = tokio::sync::oneshot::channel();
        self.send(Box::new(move |session| {
            let _ = reply.send(with_mouse(session, f));
        }))?;
        answer
            .await
            .map_err(|_| Error::Connection("the USB worker stopped mid-job".into()))?
    }

    /// Check the page's destination inside the same worker job as the operation.
    pub async fn soft_or_mouse_in<R, S, M>(&self, session: u64, soft_f: S, mouse_f: M) -> Result<R, Error>
    where
        R: Send + 'static,
        S: FnOnce(&mut Soft, Option<&mut Connected>) -> Result<R, Error> + Send + 'static,
        M: FnOnce(&mut Connected) -> Result<R, Error> + Send + 'static,
    {
        let (reply, answer) = tokio::sync::oneshot::channel();
        self.send(Box::new(move |s| {
            let result = s.check_session(session).and_then(|()| match s.soft.as_mut() {
                Some(soft) => soft_f(soft, s.mouse.as_mut()),
                None => with_mouse(s, |m, _| mouse_f(m)),
            });
            let _ = reply.send(result);
        }))?;
        answer
            .await
            .map_err(|_| Error::Connection("the USB worker stopped mid-job".into()))?
    }

    /// Runs `f` on the worker with the whole session (no connection is made for it).
    pub async fn session<R, F>(&self, f: F) -> Result<R, Error>
    where
        R: Send + 'static,
        F: FnOnce(&mut Session) -> Result<R, Error> + Send + 'static,
    {
        let (reply, answer) = tokio::sync::oneshot::channel();
        self.send(Box::new(move |session| {
            let _ = reply.send(f(session));
        }))?;
        answer
            .await
            .map_err(|_| Error::Connection("the USB worker stopped mid-job".into()))?
    }

    /// A zero-capacity channel requires the caller to still be waiting at handback.
    /// A timed-out job can never run the installer later.
    pub fn install_after_handback(
        &self,
        timeout: Duration,
        launch: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) -> Result<(), String> {
        let (ready, wait) = mpsc::sync_channel(0);
        let (done, result) = mpsc::channel();
        let deadline = Instant::now() + timeout;
        self.send(Box::new(move |s| {
            if Instant::now() >= deadline {
                return;
            }
            if let Err(e) = s.prepare_update() {
                if e.drops_connection() {
                    s.disconnect();
                }
                let _ = ready.send(Err(e.to_string()));
                return;
            }
            if ready.send(Ok(())).is_err() {
                return;
            }
            let launched = launch();
            if launched.is_ok() {
                s.stop = true;
            }
            let _ = done.send(launched);
        })).map_err(|e| e.to_string())?;
        wait.recv_timeout(timeout)
            .unwrap_or_else(|_| Err("the mouse didn't answer in time".into()))
            .map_err(|e| format!("Couldn't confirm onboard control ({e}). The update was cancelled. Reconnect the mouse and try again."))?;
        result.recv().map_err(|_| "The update worker stopped.".to_string())?
    }

    /// Like `session`, but blocking, for shutdown. Gives up after `timeout`.
    pub fn session_blocking<R, F>(&self, timeout: Duration, f: F) -> Option<R>
    where
        R: Send + 'static,
        F: FnOnce(&mut Session) -> R + Send + 'static,
    {
        let (reply, answer) = mpsc::channel();
        self.send(Box::new(move |session| {
            let _ = reply.send(f(session));
        }))
        .ok()?;
        answer.recv_timeout(timeout).ok()
    }
}
