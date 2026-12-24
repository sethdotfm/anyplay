//! The transport of the synthetic file: the speed rules of SPEC 4.3 on a clock, with no player.

pub const FPS: f64 = 25.0;
/// Seconds.
pub const DURATION: f64 = 60.0;
const FRAMES: u64 = (DURATION * FPS) as u64;
const STEPS: [f32; 4] = [1.0, 2.0, 4.0, 8.0];
/// The range of the speed button.
const SET_SPEED: (f32, f32) = (0.25, 4.0);
/// Sound, and so the meters, run only for forward play up to this speed.
const MAX_AUDIO_SPEED: f32 = 2.0;
/// Float noise on a frame boundary, in frames.
const LEAD: f64 = 1e-3;

/// The names match `crates/app/src/transport.rs`, because the key table of the app sends them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    Toggle,
    Play,
    ShuttleForward,
    PlayBackward,
    /// The PAUSE button: a press while paused goes to the first frame, or to IN of a loop.
    Stop,
    Pause,
    StepForward,
    StepBack,
    GoToStart,
    GoToEnd,
    Restart,
    SeekTo(f64),
    SetSpeed(f32),
}

#[derive(Debug)]
pub struct Transport {
    /// Seconds, between frames while it plays.
    at: f64,
    /// 0 is stopped, 1 is forward, -1 is backward.
    direction: i8,
    /// Magnitude of the play, or of the next one after the speed button set it.
    speed: f32,
    loop_range: Option<(f64, f64)>,
    /// The playhead jumped, so the meters must drop what they hold of the old place.
    jumped: bool,
}

impl Default for Transport {
    fn default() -> Self {
        Self {
            at: 0.0,
            direction: 0,
            speed: 1.0,
            loop_range: None,
            jumped: false,
        }
    }
}

pub fn frame_at(seconds: f64) -> u64 {
    ((seconds.max(0.0) * FPS + LEAD) as u64).min(FRAMES - 1)
}

impl Transport {
    pub fn playing(&self) -> bool {
        self.direction != 0
    }

    /// Negative is backward.
    pub fn speed(&self) -> f32 {
        if self.direction < 0 {
            -self.speed
        } else {
            self.speed
        }
    }

    pub fn audio_on(&self) -> bool {
        self.direction > 0 && self.speed <= MAX_AUDIO_SPEED
    }

    pub fn frame(&self) -> u64 {
        frame_at(self.at)
    }

    /// The start of the frame on screen, as a player reports it.
    pub fn position(&self) -> f64 {
        self.frame() as f64 / FPS
    }

    /// Seconds of the sound, which does not wait for a frame.
    pub fn audio_position(&self) -> f64 {
        self.at
    }

    pub fn set_loop(&mut self, range: Option<(f64, f64)>) {
        self.loop_range = range;
    }

    pub fn take_jump(&mut self) -> bool {
        std::mem::take(&mut self.jumped)
    }

    fn seek(&mut self, seconds: f64) {
        self.at = frame_at(seconds) as f64 / FPS;
        self.jumped = true;
    }

    fn stop(&mut self) {
        self.direction = 0;
        self.speed = 1.0;
        self.at = self.position();
    }

    fn play_forward(&mut self) {
        let start = self.loop_range.map_or(0.0, |(a, _)| a);
        let outside = self
            .loop_range
            .is_some_and(|(a, b)| self.at < a || self.at >= b);
        if outside || self.frame() == FRAMES - 1 {
            self.seek(start);
        }
        self.direction = 1;
    }

    /// J and L: one step faster in the direction of the play, one step slower against it.
    fn shuttle(&mut self, direction: i8) {
        if self.direction == 0 {
            self.speed = 1.0;
            if direction > 0 {
                self.play_forward();
            } else {
                self.direction = -1;
            }
        } else if self.direction == direction {
            let next = STEPS.into_iter().find(|s| *s > self.speed);
            self.speed = next.unwrap_or(STEPS[3]);
        } else {
            match STEPS.into_iter().rfind(|s| *s < self.speed) {
                Some(s) => self.speed = s,
                None => self.stop(),
            }
        }
    }

    pub fn command(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Toggle if self.playing() => self.stop(),
            Cmd::Toggle | Cmd::Play => self.play_forward(),
            Cmd::ShuttleForward => self.shuttle(1),
            Cmd::PlayBackward => self.shuttle(-1),
            Cmd::Stop if !self.playing() => self.seek(self.loop_range.map_or(0.0, |(a, _)| a)),
            Cmd::Stop | Cmd::Pause => {
                if self.playing() {
                    self.stop();
                }
            }
            Cmd::StepForward | Cmd::StepBack => {
                self.stop();
                let frame = match cmd {
                    Cmd::StepForward => self.frame() + 1,
                    _ => self.frame().saturating_sub(1),
                };
                self.seek(frame as f64 / FPS);
            }
            Cmd::GoToStart => {
                self.stop();
                self.seek(0.0);
            }
            Cmd::GoToEnd => {
                self.stop();
                self.seek(DURATION);
            }
            Cmd::Restart => self.seek(0.0),
            Cmd::SeekTo(t) => self.seek(t),
            Cmd::SetSpeed(s) if s.is_finite() && s != 0.0 => {
                self.speed = s.abs().clamp(SET_SPEED.0, SET_SPEED.1);
                if self.playing() {
                    self.direction = if s < 0.0 { -1 } else { 1 };
                }
            }
            Cmd::SetSpeed(_) => {}
        }
    }

    /// Moves the playhead by `dt` seconds of the wall clock.
    pub fn advance(&mut self, dt: f64) {
        if self.direction == 0 {
            return;
        }
        let from = self.at;
        self.at += dt * f64::from(self.speed());
        if self.direction > 0
            && let Some((a, b)) = self.loop_range
            && from < b
            && self.at >= b
        {
            self.seek(a);
        } else if self.at >= DURATION {
            self.stop();
            self.seek(DURATION);
        } else if self.at <= 0.0 {
            self.stop();
            self.seek(0.0);
        }
    }
}
