//! Enough of CEA-608 to list the text of an SCC file: channel 1 of field 1, pop-on, roll-up and
//! paint-on. Colors, italics and columns beyond the text are dropped.

use crate::cues::Cue;

const ROWS: usize = 15;
const COLUMNS: usize = 32;

type Screen = [[char; COLUMNS]; ROWS];
const BLANK: Screen = [[' '; COLUMNS]; ROWS];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    PopOn,
    RollUp(usize),
    PaintOn,
    /// Text mode (TR, RTD) is not captions.
    Text,
}

/// 0x11, 0x30 to 0x3f.
const SPECIAL: [char; 16] = [
    '®', '°', '½', '¿', '™', '¢', '£', '♪', 'à', ' ', 'è', 'â', 'ê', 'î', 'ô', 'û',
];
/// 0x12 and 0x13, 0x20 to 0x3f. Each replaces the plain character sent before it.
const EXTENDED_12: [char; 32] = [
    'Á', 'É', 'Ó', 'Ú', 'Ü', 'ü', '‘', '¡', '*', '\'', '—', '©', '℠', '•', '“', '”', 'À', 'Â', 'Ç',
    'È', 'Ê', 'Ë', 'ë', 'Î', 'Ï', 'ï', 'Ô', 'Ù', 'ù', 'Û', '«', '»',
];
const EXTENDED_13: [char; 32] = [
    'Ã', 'ã', 'Í', 'Ì', 'ì', 'Ò', 'ò', 'Õ', 'õ', '{', '}', '\\', '^', '_', '|', '~', 'Ä', 'ä', 'Ö',
    'ö', 'ß', '¥', '¤', '│', 'Å', 'å', 'Ø', 'ø', '┌', '┐', '└', '┘',
];

fn odd_parity(byte: u8) -> bool {
    byte.count_ones() % 2 == 1
}

fn basic(c: u8) -> char {
    match c {
        0x2a => 'á',
        0x5c => 'é',
        0x5e => 'í',
        0x5f => 'ó',
        0x60 => 'ú',
        0x7b => 'ç',
        0x7c => '÷',
        0x7d => 'Ñ',
        0x7e => 'ñ',
        0x7f => '█',
        c => c as char,
    }
}

/// The row (from 0) that a preamble address code names.
fn pac_row(first: u8, second: u8) -> usize {
    let low = usize::from(second & 0x20 != 0);
    let row = match first & 0x07 {
        1 => 1 + low,
        2 => 3 + low,
        5 => 5 + low,
        6 => 7 + low,
        7 => 9 + low,
        0 => 11,
        3 => 12 + low,
        _ => 14 + low,
    };
    row - 1
}

#[derive(Debug)]
pub(crate) struct Decoder608 {
    mode: Mode,
    shown: Screen,
    hidden: Screen,
    row: usize,
    column: usize,
    /// The data channel of the last control code. Characters follow it.
    ours: bool,
    /// Control codes are sent twice; the repeat is dropped.
    last_control: Option<(u8, u8)>,
    /// The cue on screen: its start and text.
    open: Option<(f64, String)>,
    last_end: f64,
}

impl Default for Decoder608 {
    fn default() -> Self {
        Self {
            mode: Mode::PopOn,
            shown: BLANK,
            hidden: BLANK,
            row: ROWS - 1,
            column: 0,
            ours: true,
            last_control: None,
            open: None,
            last_end: 0.0,
        }
    }
}

impl Decoder608 {
    /// One packet of `cc_data` triples. What the screen shows after it starts at `time`.
    pub(crate) fn push(&mut self, time: f64, end: Option<f64>, data: &[u8], cues: &mut Vec<Cue>) {
        for t in data.as_chunks::<3>().0 {
            // cc_valid, and cc_type 0: field 1.
            if t[0] & 0x07 != 0x04 {
                continue;
            }
            // Bad parity as FFmpeg's decoder takes it, so the list reads as the picture does: a
            // bad second byte drops the pair, a bad first byte is a solid box.
            if !odd_parity(t[2]) {
                continue;
            }
            let first = if odd_parity(t[1]) { t[1] } else { 0x7f };
            self.pair(first & 0x7f, t[2] & 0x7f);
        }
        self.last_end = end.unwrap_or(time);
        let now = text(&self.shown);
        if self.open.as_ref().map_or("", |o| o.1.as_str()) != now {
            self.close(time, cues);
            if !now.is_empty() {
                self.open = Some((time, now));
            }
        }
    }

    fn close(&mut self, time: f64, cues: &mut Vec<Cue>) {
        if let Some((start, text)) = self.open.take() {
            cues.push(Cue {
                start,
                end: time,
                text,
            });
        }
    }

    pub(crate) fn finish(&mut self, cues: &mut Vec<Cue>) {
        let end = self.last_end;
        if let Some(start) = self.open.as_ref().map(|o| o.0) {
            self.close(end.max(start), cues);
        }
    }

    fn pair(&mut self, a: u8, b: u8) {
        if (0x10..0x20).contains(&a) {
            if self.last_control == Some((a, b)) {
                self.last_control = None;
                return;
            }
            self.last_control = Some((a, b));
            self.ours = a & 0x08 == 0;
            if self.ours {
                self.control(a & !0x08, b);
            }
            return;
        }
        self.last_control = None;
        if self.ours {
            for c in [a, b] {
                if c >= 0x20 {
                    self.write(basic(c));
                }
            }
        }
    }

    fn control(&mut self, a: u8, b: u8) {
        match (a, b) {
            (_, 0x40..=0x7f) => {
                let row = pac_row(a, b);
                // In roll-up the preamble moves the whole window to a new base row.
                if matches!(self.mode, Mode::RollUp(_)) && row != self.row {
                    let mut moved = BLANK;
                    for up in 0..=row.min(self.row) {
                        moved[row - up] = self.shown[self.row - up];
                    }
                    self.shown = moved;
                }
                self.row = row;
                self.column = if b & 0x10 != 0 {
                    usize::from((b >> 1) & 0x07) * 4
                } else {
                    0
                };
            }
            (0x11, 0x20..=0x2f) => self.write(' '),
            (0x11, 0x30..=0x3f) => self.write(SPECIAL[usize::from(b - 0x30)]),
            (0x12 | 0x13, 0x20..=0x3f) => {
                self.column = self.column.saturating_sub(1);
                let set = if a == 0x12 { EXTENDED_12 } else { EXTENDED_13 };
                self.write(set[usize::from(b - 0x20)]);
            }
            (0x17, 0x21..=0x23) => {
                self.column = (self.column + usize::from(b - 0x20)).min(COLUMNS - 1);
            }
            (0x14 | 0x15, 0x20..=0x2f) => self.command(b),
            _ => {}
        }
    }

    fn command(&mut self, b: u8) {
        match b {
            0x20 => self.mode = Mode::PopOn,
            0x21 => {
                self.column = self.column.saturating_sub(1);
                let at = (self.row, self.column);
                if let Some(screen) = self.screen() {
                    screen[at.0][at.1] = ' ';
                }
            }
            0x24 => {
                let at = (self.row, self.column);
                if let Some(screen) = self.screen() {
                    screen[at.0][at.1..].fill(' ');
                }
            }
            0x25..=0x27 => {
                if !matches!(self.mode, Mode::RollUp(_)) {
                    self.shown = BLANK;
                    self.hidden = BLANK;
                    self.row = ROWS - 1;
                    self.column = 0;
                }
                self.mode = Mode::RollUp(usize::from(b - 0x23));
            }
            0x29 => self.mode = Mode::PaintOn,
            0x2a | 0x2b => self.mode = Mode::Text,
            0x2c => self.shown = BLANK,
            0x2d => {
                if let Mode::RollUp(lines) = self.mode {
                    let top = (self.row + 1).saturating_sub(lines);
                    let mut rolled = BLANK;
                    rolled[top..self.row].copy_from_slice(&self.shown[top + 1..=self.row]);
                    self.shown = rolled;
                    self.column = 0;
                }
            }
            0x2e => self.hidden = BLANK,
            0x2f => {
                std::mem::swap(&mut self.shown, &mut self.hidden);
                self.mode = Mode::PopOn;
            }
            _ => {}
        }
    }

    fn screen(&mut self) -> Option<&mut Screen> {
        match self.mode {
            Mode::PopOn => Some(&mut self.hidden),
            Mode::RollUp(_) | Mode::PaintOn => Some(&mut self.shown),
            Mode::Text => None,
        }
    }

    fn write(&mut self, c: char) {
        let (row, column) = (self.row, self.column);
        if let Some(screen) = self.screen() {
            screen[row][column] = c;
            self.column = (column + 1).min(COLUMNS - 1);
        }
    }
}

fn text(screen: &Screen) -> String {
    screen
        .iter()
        .map(|row| row.iter().collect::<String>().trim().to_owned())
        .filter(|row| !row.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}
