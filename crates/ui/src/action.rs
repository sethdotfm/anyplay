//! What the UI asks `app` to do. The UI never changes the session itself.

use crate::model::{
    AlphaBackground, AlphaView, Ballistics, CaptionSettings, CustomTarget, FaultKind,
    LoudnessTargetKind, ScrubMode, Smoothing, Tab,
};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    OpenFileDialog,
    OpenCamera,
    Close,
    /// EXIT with nothing open, and Cmd+W: close this window. Any open file closes with it.
    Exit,
    /// Cmd+N: start an empty window as a separate process.
    NewWindow,
    /// Cmd+Q: tell every other AnyPlay window to close, then close this one.
    QuitAll,
    /// Cmd+, : open the settings panel.
    OpenSettings,
    /// Cmd+/ : show or hide the shortcuts panel.
    ToggleShortcuts,
    /// F1 and OPEN HELP: show the bundled documentation in the browser.
    OpenHelp,
    /// The PAUSE button: hold the picture while playing; while paused, STOP to the first frame.
    Pause,
    /// A click on the picture, as Space: pause while playing, play while paused. Never moves the playhead.
    PlayPause,
    /// BACKWARD and J: backward at 1x, then 2x, 4x and 8x. During a forward play it slows the play.
    PlayBackward,
    /// FORWARD and L: forward at 1x, then 2x, 4x and 8x. During a backward play it slows the play.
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
    /// A press on a latched channel clears its clip (`Some(n)`). Shift clears every channel (`None`).
    ClearClip(Option<usize>),
    /// The volume fader, in dB from the OFF floor up to 0. Listening only: the meters never move with it.
    SetVolume(f32),
    /// The UI also switches its own tab.
    ShowTab(Tab),
    /// Read the cues of a track that is in the file, on the CAPTIONS tab.
    ReadCues,
    /// End the read of a track that is in the file.
    CancelCues,
    AnalyzeFile,
    /// Only IN to OUT. The row is off with no range.
    AnalyzeRange,
    CancelJob,
    /// Text for the clipboard. COPY AS JSON sends the full ffprobe JSON.
    CopyText(String),
    /// OPEN or APPLY of the CAMERA panel. Ids, because the device lists can change under it.
    OpenSource {
        id: String,
        /// `None` for a source with no mode list.
        mode: Option<crate::source::SourceMode>,
        /// The id of the audio input. `None` is NO AUDIO.
        audio: Option<String>,
    },
    /// The CAMERA panel opened from the live bar, so `app` reads the device lists (SPEC 7.11).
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
    /// The meter section's height in pixels, once at the end of a drag. `None` is the shared default.
    SetMeterHeight(Option<f32>),
    /// A unit moved, or a side or group changed its size. `app` saves `ViewState::workspace`.
    WorkspaceChanged,
    /// F, F11 or Cmd+Ctrl+F, and Escape to leave: `app` sends the viewport command.
    SetFullscreen(bool),
    /// MAKE PORTABLE in the settings: `app` moves the settings into a folder beside the app.
    MakePortable,
    /// LOAD in the settings: `app` opens the file dialog for a .cube file.
    LoadLut,
    /// A file from the LUT folder.
    LoadLutFile(std::path::PathBuf),
    ClearLut,
    /// The LUT of a slot of LOG TO 709, 0 to 3.
    SetLutSlot(usize),
    /// The LUT in use goes into this slot, in place of what it holds.
    ReplaceLutSlot(usize),
    /// Each slot goes back to its built-in transform.
    ResetLutSlots,
    /// The factory LUT of this place, whatever the slots hold.
    LoadFactoryLut(usize),
    /// The swatch of the caption HEX color: `app` opens the system color picker.
    PickColor,
    /// A press on ALPHA VIEW or its key: the view to show next (SPEC 7.15).
    SetAlphaView(AlphaView),
    /// A press on G: the safe-area guides on or off (SPEC 7.17).
    SetGuides(bool),
    SetAids(anyplay_scopes::Aids),
    /// The value over one color tag, by its place in the row's `choices`. `None` is AUTO.
    OverrideColor(crate::model::ColorTag, Option<usize>),
    /// Every color tag back to AUTO.
    ColorAuto,
    /// The AUDIO OUTPUT list opened, so `app` reads the output devices again.
    RefreshAudioOutputs,
    /// A press on a scope name in the SCOPES tab: turn that scope on or off.
    ToggleScopeKind(anyplay_scopes::ScopeKind),
    /// COLOR or MONO in the SCOPES tab: the trace mode of every scope.
    SetScopeMode(anyplay_scopes::TraceMode),
    /// OVERLAY in the SCOPES tab, or the S key: show or hide the scope on the picture.
    SetScopeOverlay(bool),
    /// OPEN in the OPEN STREAM panel. `Debug` masks the passphrase.
    OpenStream(anyplay_stream::StreamSpec),
    /// C: show or hide the captions. File mode only.
    ToggleCaptions,
    /// Shift+C: the next caption track; after the last one the captions are OFF.
    NextCaptionTrack,
    /// The SHOW control of the CAPTIONS section.
    ShowCaptions(bool),
    /// A press on a caption track row, by mpv `sid`. Turns the captions on.
    SelectCaptionTrack(u32),
    /// OPEN CAPTION FILE: `app` opens the file dialog for a sidecar file.
    OpenCaptionsDialog,
    /// A press in the AUDIO TRACK list or on a track heading of the AUDIO tab.
    PickAudioTrack(crate::model::ActiveTrack),
    /// T: the next entry of the AUDIO TRACK list, after ALL TRACKS the first track again.
    NextAudioTrack,
}

/// One change from the settings in the top bar (SPEC 7.3, 7.12).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    PlayOnOpen(bool),
    HardwareDecode(bool),
    /// Index into the audio output options.
    AudioOutput(usize),
    AlphaBackground(AlphaBackground),
    Ballistics(Ballistics),
    Scrub(ScrubMode),
    /// SMOOTH above the analyze graphs. It is saved and applies to every graph.
    Smoothing(Smoothing),
    /// The KEY / FILL / SPLIT switch. It is saved, so the next window opens in it.
    AlphaView(AlphaView),
    Theme(crate::theme::ThemeSetting),
    /// The INSTALL DECKLINK PLUGIN box.
    InstallDecklink(bool),
    /// Index into the output options. 0 is NO OUTPUT.
    Output(usize),
    /// The INSTALL NDI PLUGIN box.
    InstallNdi(bool),
    LoudnessTarget(LoudnessTargetKind),
    /// The values of the CUSTOM target. Sent with the whole set, as a press on - or + changes one.
    CustomTarget(CustomTarget),
    /// The CAPTIONS group, sent with the whole set as one press changes one value.
    Captions(CaptionSettings),
}
