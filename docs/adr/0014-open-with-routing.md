# Open With adds AnyPlay and opens a file where it cannot replace one

Status: accepted

## Context

Operators verify a file they have just found in Finder or Explorer. Right-click, Open With, AnyPlay is faster than starting AnyPlay and using OPEN FILE. AnyPlay must not take over the default app for any type: the operator's own player stays the default.

The two systems hand the file over in different ways:

- Explorer starts `AnyPlay.exe "<path>"`. That is a new process, which the command line already opens.
- Finder sends an Apple Event (`odoc`, open documents). On a cold start, macOS launches the app with no path in argv and sends the event during launch. If AnyPlay already runs, the event goes to a running process. winit 0.30 does not take the event, so AppKit showed "cannot open files in this format".

ADR 0007 makes each window its own process, so a running AnyPlay may already have a file open.

## Decision

The packaging registers AnyPlay as an extra handler only:

- macOS: `CFBundleDocumentTypes` with role Viewer and `LSHandlerRank` Alternate, by extension. No UTI is declared or exported, so AnyPlay owns no type.
- Windows MSI: `Applications\AnyPlay.exe\SupportedTypes` and `.<ext>\OpenWithProgids\AnyPlay.Media` under `HKMU\Software\Classes` (HKCU for the default per-user install). The default value of an extension key is never written. The zip has no installer and registers nothing.
- One list, `packaging/open-with.txt`, feeds both. A test keeps it equal to the "All supported files" filter of the open dialog, without `ps` (PostScript to both systems).

On macOS, `crates/app/src/open_with.rs` sets an `NSAppleEventManager` handler for `odoc`. It installs the handler from the `NSApplicationWillFinishLaunchingNotification` observer, because AppKit installs its own handler earlier in the launch and sends the cold-start event right after that notification. winit owns the app delegate, so the notification is the hook that does not touch it. The handler queues the paths and wakes the window.

A window routes files from the OS by its state:

- An Empty window opens the first file in place. A cold start is Empty, so the file opens in the window that the launch made.
- A window in any other state (a file, a failed file, a camera or a stream) sends the file to a new window, the same as OPEN IN NEW WINDOW. A file from Finder never replaces what the operator has open.
- More files in one event each get a new window, because the command line takes one path.

## Consequences

- Finder and Explorer behave the same from the operator's view: a new file never closes the current one.
- macOS sends the event to one AnyPlay process, which can be any window. The file still opens in a new window if that window has a file, so the choice of process does not matter.
- Open With on Windows needs the MSI. A zip copy is not offered in Open With.
- An extension added to the open dialog fails the fast test until `packaging/open-with.txt` lists it too.
- The objc2 crates that the hook uses were already in the tree through `anyplay-capture` and `rfd`.
