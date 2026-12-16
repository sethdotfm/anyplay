//! What the UI asks `app` to do. The UI never changes the session itself.

use crate::model::{AlphaBackground, AlphaView, FaultKind, Tab};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    OpenFileDialog,
    OpenCamera,
    Close,
    Play,
    /// A click on the picture: pause when it plays, play when it is paused.
    TogglePlay,
    Stop,
    PlayBackward,
    /// L: play forward at 1x, then 2x, 4x and 8x with each more press.
    ShuttleForward,
    /// From the speed button: the speed of the current play, or of the next PLAY while stopped.
    /// Negative is backward.
    SetSpeed(f32),
    StepForward,
    StepBack,
    GoToStart,
    GoToEnd,
    /// Seconds. Sent for a press on the timeline, a fault and the end of a drag.
    SeekTo(f64),
    /// Seconds. Sent while the pointer drags on the timeline.
    Scrub(f64),
    /// I: IN at the playhead.
    MarkIn,
    /// O: OUT at the playhead.
    MarkOut,
    /// Seconds. The end of a drag of the IN cap.
    SetIn(f64),
    /// Seconds. The end of a drag of the OUT cap.
    SetOut(f64),
    /// A double click on the IN cap.
    ClearIn,
    /// A double click on the OUT cap.
    ClearOut,
    /// X: both points back to the ends of the file.
    ClearRange,
    /// LOOP or Shift+L.
    ToggleLoop,
    ToggleSolo(usize),
    ToggleMute(usize),
    /// A press on a channel's route tag: the next of L, R, M and X.
    CycleRoute(usize),
    ResetMeters,
    /// The UI also switches its own tab.
    ShowTab(Tab),
    AnalyzeFile,
    /// Only IN to OUT. The row is off with no range.
    AnalyzeRange,
    CancelJob,
    /// Text for the clipboard. COPY AS JSON sends the full ffprobe JSON.
    CopyText(String),
    /// A new choice in the live input bar. Closes the session and opens it again with these indexes.
    OpenCameraWith {
        camera: usize,
        mode: usize,
        /// `None` is NO AUDIO.
        audio: Option<usize>,
    },
    /// A live selector opened, so `app` reads the device lists again (SPEC 7.11).
    RefreshDevices,
    /// A file dropped on the zone that plays it in this window.
    OpenFile(PathBuf),
    /// A file dropped on the zone that opens a new window.
    OpenInNewWindow(PathBuf),
    /// A state that the UI saw and `app` must add to the fault strip.
    Fault(FaultKind),
    SetSetting(Setting),
    /// Pixels. Sent when a drag of the right column handle ends, and on the reset by double click.
    SetRightWidth(f32),
    /// F, F11 or Cmd+Ctrl+F, and Escape to leave: `app` sends the viewport command.
    SetFullscreen(bool),
    /// LOAD in the settings: `app` opens the file dialog for a .cube file.
    LoadLut,
    ClearLut,
    /// A built-in transform, by its place in `labels::TRANSFORMS`.
    SetTransform(usize),
    /// A press on ALPHA VIEW or its key: the view to show next (SPEC 7.15).
    SetAlphaView(AlphaView),
    /// The AUDIO OUTPUT list opened, so `app` reads the output devices again.
    RefreshAudioOutputs,
}

/// One change from the settings in the top bar (SPEC 7.3, 7.12).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    PlayOnOpen(bool),
    HardwareDecode(bool),
    DisplayColorCorrection(bool),
    /// Index into the audio output options.
    AudioOutput(usize),
    AlphaBackground(AlphaBackground),
    /// The KEY / FILL / SPLIT switch. It is saved, so the next window opens in it.
    AlphaView(AlphaView),
}
