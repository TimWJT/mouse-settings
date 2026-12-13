//! One thread owns the USB connection and runs jobs strictly in the order they were sent.
//! The UI thread never touches the device, and two quick clicks can't reach the mouse
//! out of order.
//!
//! In software mode the same thread also reads the mouse between jobs (button events),
//! keeps trying to connect while it's unplugged, and re-arms it after a replug.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use crate::device::{Mode, Mouse};
use crate::error::Error;
use crate::hidpp::Transport;
use crate::software::Soft;

pub type Opener = fn() -> Result<Box<dyn Transport>, Error>;
type Job = Box<dyn FnOnce(&mut Session) + Send>;
type Connected = Mouse<Box<dyn Transport>>;

/// How long one wait for button events lasts while armed, for a connection that can't
/// wake the worker (it then polls); also the most a job waits then.
const EVENT_POLL_MS: i32 = 4;
/// Idle wait while software mode waits for the mouse to be plugged in.
const IDLE_WAIT: Duration = Duration::from_millis(500);

/// The worker's state: an open connection (or none until needed) and software mode.
pub struct Session {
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
}

impl Session {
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
        if let Some(soft) = self.soft.as_mut() {
            soft.lost();
        }
    }

    /// Takes software mode out of the session, giving the mouse back first.
    pub fn stop_software(&mut self) -> Result<(), Error> {
        let Some(mut soft) = self.soft.take() else { return Ok(()) };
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
            if let Ok(t) = (self.open)() {
                let mut m = Mouse::new(t);
                let _ = m.hidpp.drain();
                if matches!(m.mode(), Ok(Mode::Host)) {
                    result = soft.disarm(&mut m);
                } else if dropped {
                    result = Ok(());
                }
                self.mouse = Some(m);
                self.wakes = false;
            }
        }
        result
    }

    fn wait(&self) -> Option<Duration> {
        match &self.soft {
            None => None,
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
        let Some(soft) = self.soft.as_mut() else { return };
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
    pub fn spawn(open: Opener, soft: Option<Soft>, note: Option<String>) -> Worker {
        let (jobs, inbox) = mpsc::channel::<Job>();
        let wake = jobs.clone();
        thread::Builder::new()
            .name("g502-usb".into())
            .spawn(move || {
                let mut session = Session { open, mouse: None, soft, note, wake, wakes: false, stop: false };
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

    /// Software mode on: runs `soft_f` on the app's own settings, with the mouse only if
    /// it's already connected (so edits work while it's unplugged). Off: `mouse_f` with a
    /// connected mouse.
    pub async fn soft_or_mouse<R, S, M>(&self, soft_f: S, mouse_f: M) -> Result<R, Error>
    where
        R: Send + 'static,
        S: FnOnce(&mut Soft, Option<&mut Connected>) -> Result<R, Error> + Send + 'static,
        M: FnOnce(&mut Connected) -> Result<R, Error> + Send + 'static,
    {
        let (reply, answer) = tokio::sync::oneshot::channel();
        self.send(Box::new(move |session| {
            let result = match session.soft.as_mut() {
                Some(soft) => soft_f(soft, session.mouse.as_mut()),
                None => with_mouse(session, |m, _| mouse_f(m)),
            };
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
