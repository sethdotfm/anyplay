//! Every user-visible string. Words come from SPEC 7.13 and are checked against
//! `approved_words.txt` by `tests/labels.rs`. A new label needs a SPEC 7 or 9 edit in the same commit.
//! `{n}`, `{a}`, `{b}`, `{s}`, `{t}` and `{layout}` are filled by the helpers at the end of the file.

macro_rules! labels {
    ($($group:ident { $($name:ident = $text:expr;)* })*) => {
        $($(pub const $name: &str = $text;)*)*
        $(pub const $group: &[(&str, &str)] = &[$((stringify!($name), $name)),*];)*
    };
}

labels! {
    // Text on controls. Uppercase and at most 24 characters.
    BUTTONS {
        OPEN = "OPEN";
        OPEN_FILE = "OPEN FILE";
        OPEN_CAMERA = "OPEN CAMERA";
        FILE = "FILE";
        CAMERA = "CAMERA";
        CLOSE = "CLOSE";
        EXIT = "EXIT";
        SOLO = "SOLO";
        MUTE = "MUTE";
        MONITOR = "MONITOR";
        RESET = "RESET";
        VOLUME = "VOLUME";
        PIN = "PIN";
        LUT = "LUT";
        LOAD = "LOAD";
        CLEAR = "CLEAR";
        REPLACE = "REPLACE";
        RESET_ALL = "RESET ALL";
        // The button of the factory LUT list.
        MORE_MARK = "...";
        LOG_TO_709 = "LOG TO 709";
        S_LOG3 = "S-LOG3";
        LOGC3 = "LOGC3";
        V_LOG = "V-LOG";
        C_LOG3 = "C-LOG3";
        BAD_LUT_FILE = "BAD LUT FILE";
        HIDE = "HIDE";
        PLAY = "PLAY";
        STOP = "STOP";
        PAUSE = "PAUSE";
        RESET_IN = "RESET IN";
        RESET_OUT = "RESET OUT";
        PLAY_BACKWARD = "PLAY REVERSE";
        PLAY_FORWARD = "PLAY FORWARD";
        STEP_FORWARD = "+1 FRAME";
        STEP_BACK = "-1 FRAME";
        GO_TO_START = "GO TO START";
        GO_TO_END = "GO TO END";
        ANALYZE = "ANALYZE";
        ANALYZE_FILE = "ANALYZE FILE";
        ANALYZE_RANGE = "ANALYZE RANGE";
        CANCEL = "CANCEL";
        COPY_AS_JSON = "COPY AS JSON";
        TAB_VIDEO = "VIDEO";
        TAB_AUDIO = "AUDIO";
        TAB_COLOR = "COLOR";
        TAB_METADATA = "METADATA";
        PLAY_IN_THIS_WINDOW = "PLAY IN THIS WINDOW";
        OPEN_NEW_WINDOW = "OPEN NEW WINDOW";
        NEW_WINDOW = "NEW WINDOW";
        CLOSE_WINDOW = "CLOSE WINDOW";
        CLOSE_ALL_WINDOWS = "CLOSE ALL WINDOWS";
        SHORTCUTS = "SHORTCUTS";
        FULLSCREEN = "FULLSCREEN";
        METER_OVERLAY = "METERS";
        SCOPE_OVERLAY = "SCOPES";
        META_FORMAT = "FORMAT";
        META_TAGS = "TAGS";
        META_DISPOSITION = "DISPOSITION";
        META_SIDE_DATA = "SIDE DATA";
        META_CHAPTER = "CHAPTER {n}";
        PAUSE_OR_PLAY = "PAUSE OR PLAY";
        GO_TO_FIRST_FRAME = "GO TO FIRST FRAME";
        SAFE_FRAMES = "SAFE FRAMES";
        SCOPES_OVERLAY = "SCOPES OVERLAY";
        RESET_ZOOM = "RESET ZOOM";
        JUMP_KEY = "GO TO {n}%";
        SET_IN = "SET IN";
        SET_OUT = "SET OUT";
        RESET_RANGE = "RESET RANGE";
        CHANNEL_KEY = "CHANNEL {n}";
        SETTINGS = "SETTINGS";
        ON = "ON";
        OFF = "OFF";
        LOW = "LOW";
        HIGH = "HIGH";
        SMOOTH = "SMOOTH";
        CHECKERBOARD = "CHECKERBOARD";
        BLACK = "BLACK";
        WHITE = "WHITE";
        GRAY = "GRAY";
        FILL = "FILL";
        KEY = "KEY";
        SPLIT = "SPLIT";
        IN = "IN";
        OUT = "OUT";
        LOOP = "LOOP";
    }

    // Alarm sidebar and picture area states (SPEC 9) and the sidebar itself (SPEC 7.4).
    STATES {
        NO_ALARM = "NO ALARM";
        // Workspace: the units, the drag and the section in SETTINGS.
        WORKSPACE = "WORKSPACE";
        UNIT_ALARMS = "ALARMS";
        UNIT_PLAYBACK = "PLAYBACK";
        DOCK = "DOCK";
        FLOAT = "FLOAT";
        NO_ROOM = "NO ROOM";
        MOVE_UNIT = "MOVE {s}";
        RESTORE_DEFAULTS = "RESTORE DEFAULTS";
        CLIP = "CLIP";
        TIMES_FIRST = "{n} TIMES, FIRST";
        FROM_TIME = "FROM {t}";
        TO_TIME = "TO {t}";
        TO_END = "TO END";
        FRAMES_COUNT = "{n} FRAMES";
        FRAME_ONE = "1 FRAME";
        CH_NO_SIGNAL = "CH {n} NO SIGNAL";
        NO_SIGNAL = "NO SIGNAL";
        CH_CLIP = "CH {n} CLIP";
        TRUE_PEAK_WARNING = "TRUE PEAK";
        COLOR_ASSUMED = "COLOR ASSUMED";
        COLOR_CONFLICT = "COLOR TAG CONFLICT";
        COLOR_OVERRIDE = "COLOR OVERRIDE";
        HDR_TONE_MAPPED = "HDR  \u{2009}  TONE-MAPPED";
        FRAMES_MISSING_IN_FILE = "FRAMES MISSING IN FILE";
        PLAYER_DROPPED_FRAMES = "PLAYER DROPPED FRAMES";
        TURN_ON_HARDWARE_DECODE = "TURN ON HARDWARE DECODE";
        DECODE_SLOW = "DECODE IS SLOW: {m} OF {r}";
        ALPHA_NOT_DECODED = "ALPHA NOT DECODED";
        NOT_ANALYZED = "NOT ANALYZED";
        VFR_LIKELY = "VFR LIKELY";
        VFR = "VFR";
        CFR = "CFR";
        SLOW = "SLOW";
        DECODE_ERROR = "DECODE ERROR";
        CANNOT_PLAY_THIS_FILE = "CANNOT PLAY THIS FILE";
        FILE_NOT_FOUND = "FILE NOT FOUND";
        CANNOT_READ_FILE = "CANNOT READ FILE";
        CANNOT_OPEN_MODE = "CANNOT OPEN {mode}";
        STATS_NOT_AVAILABLE = "STATS NOT AVAILABLE";
        ANALYSIS_FAILED = "ANALYSIS FAILED";
        CAMERA_DISCONNECTED = "CAMERA DISCONNECTED";
        NO_CAMERA_PERMISSION = "NO CAMERA PERMISSION";
        NO_AUDIO_INPUT_PERMISSION = "NO AUDIO INPUT PERMISSION";
        ALLOW_CAMERA_ACCESS = "ALLOW CAMERA ACCESS IN THE SYSTEM PROMPT";
        ALLOW_MICROPHONE_ACCESS = "ALLOW MICROPHONE ACCESS IN THE SYSTEM PROMPT";
        NO_AUDIO_OUTPUT = "NO AUDIO OUTPUT";
        MORE_THAN_32_CHANNELS = "MORE THAN 32 CHANNELS. {n} NOT SHOWN";
        ONE_FILE_ONLY = "ONE FILE ONLY";
        SETTINGS_NOT_SAVED = "SETTINGS NOT SAVED";
    }

    // Captions and field names (SPEC 7.5 to 7.12).
    CAPTIONS {
        NOT_SET = "NOT SET";
        NOT_IN_HEADER = "NOT IN HEADER";
        TIMECODE_NOT_SET = "TIMECODE NOT SET";
        TIMECODE = "TIMECODE";
        NOT_A_TIMECODE = "NOT A TIMECODE";
        BEFORE_FILE = "BEFORE FILE";
        PAST_END = "PAST END";
        AFTER_OUT = "AFTER OUT";
        BEFORE_IN = "BEFORE IN";
        TIMECODE_DF = "TIMECODE  \u{2009}  DF";
        TIME_SINCE_OPEN = "TIME SINCE OPEN";
        NO_TIMECODE = "--:--:--:--";
        STILL = "STILL";
        CAPTION_START = "START";
        CAPTION_END = "END";
        CAPTION_BACKWARD = "REVERSE";
        CAPTION_FORWARD = "FORWARD";
        SPEED_DIAL = "SPEED DIAL";
        ASSUMED = "ASSUMED";
        OVERRIDE = "OVERRIDE";
        AUTO = "AUTO";
        ALL_COLOR_TAGS_TO_AUTO = "SET ALL COLOR TAGS TO AUTO";
        ANALYZED = "ANALYZED";
        NONE = "NONE";
        NO_TAG_FOUND = "NO TAG FOUND";
        CHARACTERS_COUNT = "{n} CHARACTERS";
        TONE_MAPPED_TO_SDR = "TONE-MAPPED TO SDR";
        SOFTWARE = "SOFTWARE";
        HARDWARE = "HARDWARE";
        SDR = "SDR";
        TFF = "TFF";
        BFF = "BFF";
        HDR = "HDR";
        DF = "DF";
        FRAME = "FRAME";
        FRAME_FROM = "FROM";
        FRAME_TO = "TO";
        SPEED = "SPEED";
        FPS = "fps";
        TIMES = "\u{00d7}";
        MINUS = "\u{2212}";
        SEPARATOR = "  \u{2009}  ";
        SEPARATOR_PLAIN = " | ";
        LUFS = "LUFS";
        MBPS = "Mb/s";
        HZ = "Hz";
        KHZ = "kHz";
        KBPS = "kb/s";
        BIT = "bit";
        LU = "LU";
        CD_M2 = "cd/m2";
        DBTP = "dBTP";
        DBFS = "dBFS";
        DB = "dB";
        NO_VALUE = "--";
        ROUTE_LEFT = "L";
        ROUTE_RIGHT = "R";
        ROUTE_MONO = "M";
        CH_OUTPUT = "CH {n} OUTPUT";
        CH_SOLO = "CH {n} SOLO";
        CH_MUTE = "CH {n} MUTE";
        // Hover text of a channel that shows a latched clip. RESET is the one verb for clear.
        RESET_CH_HOVER = "RESET CH {n}\nSHIFT TO RESET ALL";
        CH_PAIR = "CH {a}+{b}";
        CH_MONO = "CH {n} MONO";
        MONITOR_MIX = "MONITOR MIX";
        CH = "CH {n}";
        MONO = "MONO";
        STEREO = "STEREO";
        CHANNEL_COUNT = "{n} CH";
        LIVE = "LIVE";
        VIDEO_IN = "VIDEO IN";
        MODE = "MODE";
        AUDIO_IN = "AUDIO IN";
        NO_AUDIO = "NO AUDIO";
        NO_SOURCE_FOUND = "NO SOURCE FOUND";
        DEVICE_LIST_FAILED = "DEVICE LIST FAILED";
        DEVICE_DISCONNECTED = "DEVICE DISCONNECTED";
        IN_USE = "IN USE BY ANOTHER APP";
        CARD_CANNOT_PLAY = "CARD INPUT CANNOT PLAY YET";
        SET_BY_SOURCE = "SET BY SOURCE";
        NOT_LISTED = "NOT LISTED";
        WAS = "WAS {t}";
        COLOR_UYVY = "YUV 4:2:2 (UYVY)";
        COLOR_YUYV = "YUV 4:2:2 (YUYV)";
        COLOR_YVYU = "YUV 4:2:2 (YVYU)";
        COLOR_NV12 = "YUV 4:2:0 (NV12)";
        COLOR_PLANAR_420 = "YUV 4:2:0 (I420)";
        COLOR_BGRA = "RGB (BGRA)";
        COLOR_ARGB = "RGB (ARGB)";
        COLOR_BGR24 = "RGB 24 BIT (BGR)";
        COLOR_RGB24 = "RGB 24 BIT";
        COLOR_RGB565 = "RGB 16 BIT";
        COLOR_RGB555 = "RGB 15 BIT";
        SHORT_UYVY = "UYVY";
        SHORT_YUYV = "YUYV";
        SHORT_YVYU = "YVYU";
        SHORT_NV12 = "NV12";
        SHORT_I420 = "I420";
        SHORT_BGRA = "BGRA";
        SHORT_ARGB = "ARGB";
        SHORT_BGR24 = "BGR 24";
        SHORT_RGB24 = "RGB 24";
        SHORT_RGB565 = "RGB 16";
        SHORT_RGB555 = "RGB 15";
        NO_CAMERA_FOUND = "NO CAMERA FOUND";
        UNKNOWN_BUILD = "UNKNOWN BUILD";
        FIND = "FIND";
        TRACK = "TRACK {n}  \u{2009}  {layout}";
        MONO_TRACKS = "TRACKS {a}-{b}  \u{2009}  MONO";
        MOMENTARY = "MOMENTARY";
        MOMENTARY_LOUDNESS = "MOMENTARY LOUDNESS";
        TRACK_SHORT = "TRACK {n}";
        SHORT_TERM = "SHORT-TERM";
        INTEGRATED = "INTEGRATED";
        LOUDNESS = "LOUDNESS";
        LOUDNESS_SOURCE = "LOUDNESS  \u{2009}  {s}";
        INTEGRATED_FROM = "INTEGRATED  \u{2009}  FROM {t}";
        INTEGRATED_IN_OUT = "INTEGRATED  \u{2009}  IN {a} TO OUT {b}";
        TRUE_PEAK = "TRUE PEAK";
        LOUDNESS_RANGE = "LOUDNESS RANGE";
        LOUDNESS_TARGET = "LOUDNESS TARGET";
        TARGET_R128 = "EBU R128";
        TARGET_ATSC = "ATSC A/85";
        TARGET_STREAMING_14 = "STREAMING -14 LUFS";
        TARGET_STREAMING_16 = "STREAMING -16 LUFS";
        CUSTOM = "CUSTOM";
        TARGET = "TARGET";
        TOLERANCE = "TOLERANCE";
        TRUE_PEAK_LIMIT = "TRUE PEAK LIMIT";
        OUT_OF_TARGET = "NOT IN TARGET";
        PEAK_ABOVE_LIMIT = "PEAK ABOVE LIMIT";
        LIMIT = "LIMIT";
        DECREASE = "-";
        INCREASE = "+";
        SAMPLE_PEAK = "SAMPLE PEAK";
        HIGHEST_PEAK = "HIGHEST PEAK";
        FILE_VALUE = "FILE VALUE";
        VALUE_IN_USE = "VALUE IN USE";
        NAME = "NAME";
        CONTAINER = "CONTAINER";
        BITSTREAM = "BITSTREAM";
        FILE_SIZE = "FILE SIZE";
        DURATION = "DURATION";
        BIT_RATE = "BIT RATE";
        START_TIMECODE = "START TIMECODE";
        REEL_NAME = "REEL NAME";
        CREATION_TIME = "CREATION TIME";
        ENCODER = "ENCODER";
        MIN = "MIN";
        MEAN = "MEAN";
        MAX = "MAX";
        KEYFRAME_INTERVAL = "KEYFRAME INTERVAL";
        FRAME_COUNT = "FRAME COUNT";
        CODEC = "CODEC";
        PROFILE = "PROFILE";
        LEVEL = "LEVEL";
        FRAME_SIZE = "FRAME SIZE";
        DISPLAY_ASPECT = "DISPLAY ASPECT";
        FRAME_RATE = "FRAME RATE";
        FRAME_RATE_TYPE = "FRAME RATE TYPE";
        SCAN = "SCAN";
        PROGRESSIVE = "PROGRESSIVE";
        INTERLACED = "INTERLACED";
        PIXEL_FORMAT = "PIXEL FORMAT";
        DECODE = "DECODE";
        SAMPLE_RATE = "SAMPLE RATE";
        BIT_DEPTH = "BIT DEPTH";
        PHOTO = "PHOTO";
        MAKE = "MAKE";
        MODEL = "MODEL";
        LENS = "LENS";
        ISO = "ISO";
        SHUTTER = "SHUTTER";
        APERTURE = "APERTURE";
        FOCAL_LENGTH = "FOCAL LENGTH";
        CAPTURE_TIME = "CAPTURE TIME";
        RAW_SIZE = "RAW SIZE";
        CHANNELS = "CHANNELS";
        LAYOUT = "LAYOUT";
        PRIMARIES = "PRIMARIES";
        TRANSFER = "TRANSFER";
        MATRIX = "MATRIX";
        RANGE = "RANGE";
        CHROMA_SUBSAMPLING = "CHROMA SUBSAMPLING";
        MASTERING_DISPLAY = "MASTERING DISPLAY";
        MAX_CLL = "MAXCLL";
        MAX_FALL = "MAXFALL";
        DISPLAY = "DISPLAY";
        PLAY_ON_OPEN = "PLAY ON OPEN";
        HARDWARE_DECODE = "HARDWARE DECODE";
        AUDIO_OUTPUT = "AUDIO OUTPUT";
        SYSTEM_DEVICE = "SYSTEM DEVICE";
        SCRUB = "SCRUB";
        QUALITY = "QUALITY";
        ALPHA_BACKGROUND = "ALPHA BACKGROUND";
        ALPHA_VIEW = "ALPHA VIEW";
        ALPHA = "ALPHA";
        BALLISTICS = "BALLISTICS";
        DIGITAL_PEAK = "DIGITAL PEAK";
        VU = "VU";
        PPM_I = "PPM I";
        PPM_II = "PPM II";
        THEME = "THEME";
        SYSTEM = "SYSTEM";
        DARK = "DARK";
        LIGHT = "LIGHT";
        INSTALL_DECKLINK_PLUGIN = "INSTALL DECKLINK PLUGIN";
        OUTPUT = "OUTPUT";
        DEVICE = "DEVICE";
        APPLY = "APPLY";
        CARD = "CARD";
        NO_OUTPUT = "NO OUTPUT";
        NOT_INSTALLED = "NOT INSTALLED";
        NOT_AVAILABLE = "NOT AVAILABLE";
        APPLIED = "APPLIED";
        FALSE_COLOR = "FALSE COLOR";
        PEAKING = "PEAKING";
        KEY_E = "E";
        KEY_P = "P";
        IRE_CRUSHED = "CRUSHED";
        IRE_NEAR_BLACK = "NEAR BLACK";
        IRE_MID_GRAY = "MID GRAY";
        IRE_SKIN = "SKIN";
        IRE_NEAR_CLIP = "NEAR CLIPPED";
        IRE_CLIPPED = "CLIPPED";
        PEAK_RED = "RED";
        PEAK_GREEN = "GREEN";
        PEAK_BLUE = "BLUE";
        PEAK_YELLOW = "YELLOW";
        PEAK_LOW = "LOW";
        PEAK_MID = "MID";
        PEAK_HIGH = "HIGH";
        FAULT = "FAULT";
        NOT_AVAILABLE_NO_PICTURE = "NOT AVAILABLE. NO PICTURE";
        INSTALLING = "INSTALLING";
        INSTALLED = "INSTALLED";
        FAILED = "FAILED";
        INSTALL_NDI_PLUGIN = "INSTALL NDI PLUGIN";
        NDI = "NDI";
        NDI_HX = "NDI HX";
        NDI_SOURCE = "NDI SOURCE";
        HIGHEST = "HIGHEST";
        LOWEST = "LOWEST";
        PORTABLE = "PORTABLE";
        PORTABLE_SETTINGS = "PORTABLE SETTINGS";
        MAKE_PORTABLE = "MAKE PORTABLE";
        // The help button beside MAKE PORTABLE.
        HELP_MARK = "?";
    }

    // Lines of help and error reasons. One sentence each, STE style.
    LINES {
        HELP_EMPTY = "Drop a file on this window, or press OPEN FILE.";
        HELP_ANALYZE = "Reads the whole file. This can take a long time.";
        HELP_REPLACE = "Set this LUT in LOG TO 709.";
        HELP_FACTORY = "Factory LUTs.";
        HELP_ANALYZE_RANGE = "Reads the file from IN to OUT.";
        ANALYZED_RANGE = "ANALYZED  \u{2009}  IN {a} TO OUT {b}";
        ZONE_CLOSES_FILE = "Closes the current file.";
        ZONE_KEEPS_FILE = "Keeps the current file open.";
        ANYPLAY = "AnyPlay";
        DECKLINK_NO_DRIVER = "Blackmagic Desktop Video is not installed.";
        // A plugin help line has a link in it: what the plugin adds, then "Install", the link text and the tail.
        DECKLINK_HELP_HEAD = "Shows DeckLink input in VIDEO IN and OUTPUT.";
        DECKLINK_LINK = "Blackmagic Desktop Video";
        NDI_HELP_HEAD = "Shows NDI input in VIDEO IN.";
        NDI_LINK = "NDI Tools";
        PLUGIN_HELP_INSTALL = "Install";
        PLUGIN_HELP_TAIL = "first, then set ON.";
        PLUGIN_NOT_PUBLISHED = "No plugin is available to install yet.";
        // AnyPlay did not install it, so OFF must not delete it.
        PLUGIN_BY_HAND = "This plugin is not from AnyPlay. AnyPlay cannot remove the file.";
        NDI_NO_RUNTIME = "The NDI runtime is not installed.";
        // The attribution line that the NDI SDK license asks for. Not an STE sentence.
        NDI_TRADEMARK = "NDI\u{ae} is a registered trademark of Vizrt NDI AB.";
        HWDEC_NOTE = "Applies at the next open.";
        PORTABLE_FAILED = "AnyPlay cannot make the folder. The settings stay on this computer.";
        PORTABLE_HELP = "MAKE PORTABLE copies your settings and LUT files to a folder beside the app. Keep the app and the folder on one USB drive, and each Mac and PC uses the same settings. Audio output, hardware decode, layout, cameras and recent files stay with each computer. To stop, remove the folder.";
        HELP_CAP_IN = "Drag to set IN. Press to type a timecode.";
        HELP_CAP_OUT = "Drag to set OUT. Press to type a timecode.";
        HELP_PIN = "Keeps the band in view.";
        HELP_SPEED = "Press: next speed. Hold or drag: set the speed on a dial. Press two times: set 1.00\u{00d7}.";
        HELP_NO_DECODER = "This build cannot decode the codec. Make the file again in a different codec.";
        HELP_DECODE_FAILED = "The file is damaged, or this build cannot read the format. Try the file in the source app.";
        HELP_NO_PICTURE = "The video track gave no picture. Try the file in the source app.";
        HELP_NOTHING_PLAYED = "AnyPlay found no audio or video in this file to play.";
        HELP_UNKNOWN_FORMAT = "AnyPlay cannot read this file format. Use a video, audio or photo file.";
        HELP_CAMERA_MAC = "Open System Settings, then Privacy and Security, then Camera.";
        HELP_CAMERA_WINDOWS = "Open Settings, then Privacy and security, then Camera.";
        HELP_AUDIO_INPUT_MAC = "Open System Settings, then Privacy and Security, then Microphone.";
        HELP_AUDIO_INPUT_WINDOWS = "Open Settings, then Privacy and security, then Microphone.";
        NO_OPENGL = "ANYPLAY CANNOT OPEN THE WINDOW. THIS PC HAS NO OPENGL 2 DRIVER. INSTALL THE GRAPHICS DRIVER.";
        // Start error box of the Windows package; `{file}` is the path under the AnyPlay folder.
        RUNTIME_FILE_MISSING = "ANYPLAY CANNOT OPEN THE WINDOW. FILE NOT FOUND: {file}. COPY THE WHOLE ANYPLAY FOLDER AGAIN.";
        RUNTIME_LOAD_FAILED = "ANYPLAY CANNOT OPEN THE WINDOW. FILE ERROR: {file}. COPY THE WHOLE ANYPLAY FOLDER AGAIN.";
    }

    // The SCOPES tab and the scope overlay (SPEC 7.16). R, G, B and the other color names mark
    // the vectorscope targets and the parade columns.
    SCOPES {
        TAB_SCOPES = "SCOPES";
        WAVEFORM = "WAVEFORM";
        PARADE = "PARADE";
        VECTOR = "VECTOR";
        HISTOGRAM = "HISTOGRAM";
        OVERLAY = "OVERLAY";
        // The trace mode: picture colors or grey.
        SCOPE_COLOR = "COLOR";
        SCOPE_MONO = "MONO";
        IRE = "IRE";
        CODE = "CODE";
        LUMA = "LUMA";
        SKIN = "SKIN";
        SCOPE_RED = "R";
        SCOPE_GREEN = "G";
        SCOPE_BLUE = "B";
        SCOPE_YELLOW = "YL";
        SCOPE_CYAN = "CY";
        SCOPE_MAGENTA = "MG";
        PERCENT_75 = "75%";
        PERCENT_100 = "100%";
    }

    // Picture geometry (SPEC 7.8, 7.17).
    GEOMETRY {
        SIZE_VALUE = "{a}x{b}";
        PIXEL_ASPECT = "PIXEL ASPECT";
        ACTIVE_PICTURE = "ACTIVE PICTURE";
        BARS = "BARS";
        CHECK = "CHECK";
        CONFLICT = "CONFLICT";
        ASPECT_CONFLICT = "ASPECT CONFLICT";
        FIELD_CONFLICT = "FIELD ORDER CONFLICT";
        ACTION_SAFE = "ACTION SAFE";
        TITLE_SAFE = "TITLE SAFE";
        TOP = "TOP";
        BOTTOM = "BOTTOM";
        SIDE_LEFT = "LEFT";
        SIDE_RIGHT = "RIGHT";
    }

    // OPEN STREAM and the stream facts (SPEC 5.8).
    STREAMS {
        OPEN_STREAM = "OPEN STREAM";
        STREAM = "STREAM";
        URL = "URL";
        RECENT = "RECENT";
        CALLER = "CALLER";
        LISTENER = "LISTENER";
        PULL = "PULL";
        LISTEN = "LISTEN";
        UDP = "UDP";
        TCP = "TCP";
        LATENCY = "LATENCY";
        MS = "ms";
        STREAM_ID = "STREAM ID";
        PASSPHRASE = "PASSPHRASE";
        TRANSPORT = "TRANSPORT";
        PROTOCOL = "PROTOCOL";
        REMOTE_ADDRESS = "REMOTE ADDRESS";
        ROUND_TRIP = "ROUND TRIP";
        PACKET_LOSS = "PACKET LOSS";
        RETRANSMITTED = "RETRANSMITTED";
        LOSS = "LOSS";
        SRT = "SRT";
        RTSP = "RTSP";
        RTMP = "RTMP";
        RTMPS = "RTMPS";
        WAITING_FOR_SENDER = "WAITING FOR SENDER";
        CONNECTING = "CONNECTING";
        // The thin space between two spaces is SEPARATOR: the rule plugin draws a vertical rule there.
        NEXT_TRY_IN = "NO SIGNAL  \u{2009}  NEXT TRY IN {n} s";
        STREAM_ERR_EMPTY = "TYPE A URL.";
        STREAM_ERR_PROTOCOL = "USE SRT, RTSP, RTMP OR RTMPS.";
        STREAM_ERR_HOST = "THE URL HAS NO HOST.";
        STREAM_ERR_PORT = "THE URL HAS NO PORT.";
        STREAM_ERR_BAD_PORT = "USE A PORT FROM 1 TO 65535.";
        STREAM_ERR_PATH = "THE URL HAS NO APP NAME.";
        STREAM_ERR_PASSPHRASE = "USE A PASSPHRASE OF 10 TO 79 CHARACTERS.";
        STREAM_ERR_VALUE = "THE VALUE OF {key} IS NOT CORRECT.";
        STREAM_ERR_REPEATED = "{key} IS IN THE URL MORE THAN ONE TIME.";
        // The URL forms the panel lists while the URL names no protocol (SPEC 5.8).
        URL_SRT = "srt://host:port";
        URL_SRT_LISTEN = "srt://:port";
        URL_RTSP = "rtsp://user:password@host/path";
        URL_RTMP = "rtmp://host/app/key";
        URL_RTMPS = "rtmps://host/app/key";
    }

    // Key names for hover text (SPEC 4.3, 7.1).
    KEYS {
        KEY_SPACE = "Space";
        KEY_L = "L";
        KEY_K = "K";
        KEY_J = "J";
        KEY_RIGHT = "Right arrow";
        KEY_LEFT = "Left arrow";
        KEY_HOME = "Home";
        KEY_RETURN = "Return";
        KEY_END = "End";
        KEY_CMD = "Cmd";
        KEY_CTRL = "Ctrl";
        KEY_SHIFT = "Shift";
        KEY_O = "O";
        KEY_W = "W";
        KEY_A = "A";
        KEY_I = "I";
        KEY_X = "X";
        KEY_N = "N";
        KEY_Q = "Q";
        KEY_COMMA = ",";
        KEY_SLASH = "/";
        KEY_F = "F";
        KEY_F11 = "F11";
        KEY_M = "M";
        KEY_ALT = "Alt";
        KEY_OPTION = "Option";
        KEY_S = "S";
        KEY_G = "G";
        KEY_ESCAPE = "Escape";
    }

    // Captions: the VIDEO tab section, the settings group, the fact strip tag and the keys (SPEC 7.18).
    CAPTION_LABELS {
        CAPTIONS_NAME = "CAPTIONS";
        PLUGINS = "PLUGINS";
        // Headings of the SETTINGS panel.
        PLAYBACK = "PLAYBACK";
        PICTURE = "PICTURE";
        AUDIO = "AUDIO";
        APPLICATION = "APPLICATION";
        CAPTIONS_OFF = "CAPTIONS OFF";
        CAPTIONS_NUMBER = "CAPTIONS {n}";
        OPEN_CAPTION_FILE = "OPEN CAPTION FILE";
        SIZE = "SIZE";
        SIZE_S = "S";
        SIZE_M = "M";
        SIZE_L = "L";
        SIZE_XL = "XL";
        TEXT = "TEXT";
        BOX = "BOX";
        OUTLINE = "OUTLINE";
        POSITION = "POSITION";
        YELLOW = "YELLOW";
        HEX = "HEX";
        SELECT_COLOR = "SELECT COLOR";
        BOX_OPACITY = "BOX OPACITY";
        FORMAT = "FORMAT";
        LANGUAGE = "LANGUAGE";
        CHANNEL = "CHANNEL";
        SERVICE = "SERVICE";
        CUES = "CUES";
        FIRST_CUE = "FIRST CUE";
        LAST_CUE = "LAST CUE";
        DEFAULT = "DEFAULT";
        FORCED = "FORCED";
        SOURCE = "SOURCE";
        NO_CUES = "NO CUES";
        NOT_SUPPORTED = "NOT SUPPORTED";
        UNDEFINED = "UNDEFINED";
        UNKNOWN_CODE = "UNKNOWN CODE";
        // The thin space between two spaces is SEPARATOR: the rule plugin draws a vertical rule there.
        CAPTION_TRACK_HEAD = "CAPTIONS {n}  \u{2009}  {s}";
        CC_TAG = "CC {n}";
        // The CAPTIONS tab (SPEC 7.19).
        NO_CAPTIONS = "NO CAPTIONS";
        NO_CAPTIONS_LIVE = "NO CAPTIONS IN LIVE MODE";
        BITMAP_CAPTIONS = "BITMAP CAPTIONS HAVE NO TEXT";
        EMBEDDED_CAPTIONS = "NO LIST FOR EMBEDDED CAPTIONS";
        READ_CAPTIONS = "READ CAPTIONS";
        READING_CAPTIONS = "READING CAPTIONS";
        CANNOT_READ_CAPTIONS = "CANNOT READ CAPTIONS";
        SHOW_OR_HIDE_CAPTIONS = "SHOW OR HIDE CAPTIONS";
        NEXT_CAPTION_TRACK = "NEXT CAPTION TRACK";
        KEY_C = "C";
    }

    // Audio tracks: the AUDIO TRACK control, the AUDIO tab blocks and groups, the key (SPEC 6.1, 7.8).
    AUDIO_TRACK_LABELS {
        AUDIO_TRACK = "AUDIO TRACK";
        ALL_TRACKS = "ALL TRACKS";
        TRACK_TITLE = "TITLE";
        YES = "YES";
        NO = "NO";
        TRACK_HEAD = "TRACK {n}  \u{2009}  {name}";
        TRACK_GROUP_HEAD = "TRACKS {a} TO {b}  \u{2009}  {n} x MONO {facts}";
        TRACK_COUNT = "{n} TRACKS";
        FACT_TRACK = "T{n}";
        FACT_ALL = "ALL";
        STOP_THE_JOB = "STOP THE JOB TO CHANGE THE TRACK.";
        NEXT_AUDIO_TRACK = "NEXT AUDIO TRACK";
        KEY_T = "T";
    }
    // The bundled documentation: the row of SETTINGS and the key (SPEC 7.12).
    HELP_LABELS {
        HELP = "HELP";
        OPEN_HELP = "OPEN HELP";
        KEY_F1 = "F1";
    }
}

/// The built-in transforms, in the order of `anyplay_probe::Transform::ALL`.
pub const TRANSFORMS: [&str; 4] = [S_LOG3, LOGC3, V_LOG, C_LOG3];

/// The modifier that the operator's OS uses for shortcuts.
pub const fn modifier() -> &'static str {
    if cfg!(target_os = "macos") {
        KEY_CMD
    } else {
        KEY_CTRL
    }
}

/// The modifier of the IN and OUT reset keys: Option on macOS, Alt elsewhere.
pub const fn alt_modifier() -> &'static str {
    if cfg!(target_os = "macos") {
        KEY_OPTION
    } else {
        KEY_ALT
    }
}

/// Every label, for the tests.
pub fn all() -> impl Iterator<Item = (&'static str, &'static str)> {
    [
        BUTTONS,
        STATES,
        CAPTIONS,
        LINES,
        SCOPES,
        GEOMETRY,
        STREAMS,
        KEYS,
        CAPTION_LABELS,
        AUDIO_TRACK_LABELS,
        HELP_LABELS,
    ]
    .into_iter()
    .flatten()
    .copied()
}

/// Joins key names with "+", for example `shortcut(&[modifier(), KEY_O])`.
pub fn shortcut(keys: &[&str]) -> String {
    keys.join("+")
}

/// A number and its unit, for example "48 kHz".
pub fn with_unit(value: impl std::fmt::Display, unit: &str) -> String {
    format!("{value} {unit}")
}

/// "1920x1080".
pub fn frame_size(width: u32, height: u32) -> String {
    SIZE_VALUE
        .replace("{a}", &width.to_string())
        .replace("{b}", &height.to_string())
}

/// "WAS 60 fps": the value a picker had before another choice moved it.
pub fn was(old: &str) -> String {
    WAS.replace("{t}", old)
}

/// "16 CH".
pub fn channel_count(channels: u32) -> String {
    CHANNEL_COUNT.replace("{n}", &channels.to_string())
}

/// "CHAPTER 2", the section of a chapter in the METADATA tab.
pub fn chapter(n: usize) -> String {
    META_CHAPTER.replace("{n}", &n.to_string())
}

/// "CHANNEL 3", the shortcuts list entry for the Alt number keys.
pub fn channel_key(channel: usize) -> String {
    CHANNEL_KEY.replace("{n}", &channel.to_string())
}

/// The stats box of an analyze graph: the time, then the line and its value with the unit.
pub fn graph_stats(time: &str, name: &str, value: &str, unit: &str) -> String {
    format!("{time}\n{name}  {value} {unit}")
}

/// The part of the file that a zoomed graph shows, for example "00:01:10 \u{2013} 00:01:40".
pub fn time_range(from: &str, to: &str) -> String {
    format!("{from} \u{2013} {to}")
}

pub fn track_name(n: usize) -> String {
    TRACK_SHORT.replace("{n}", &n.to_string())
}

/// "GO TO 30%", the shortcuts list entry for a number key.
pub fn jump_key(percent: usize) -> String {
    JUMP_KEY.replace("{n}", &percent.to_string())
}

pub fn ch(channel: usize) -> String {
    CH.replace("{n}", &channel.to_string())
}

pub fn reset_ch_hover(channel: usize) -> String {
    RESET_CH_HOVER.replace("{n}", &channel.to_string())
}

pub fn ch_solo(channel: usize) -> String {
    CH_SOLO.replace("{n}", &channel.to_string())
}

pub fn ch_mute(channel: usize) -> String {
    CH_MUTE.replace("{n}", &channel.to_string())
}

pub fn ch_output(channel: usize) -> String {
    CH_OUTPUT.replace("{n}", &channel.to_string())
}

/// The loudness caption for a plain monitor pair.
pub fn ch_pair(left: usize, right: usize) -> String {
    CH_PAIR
        .replace("{a}", &left.to_string())
        .replace("{b}", &right.to_string())
}

/// The loudness caption for one channel on both outputs.
pub fn ch_mono(channel: usize) -> String {
    CH_MONO.replace("{n}", &channel.to_string())
}

/// "CANNOT OPEN 1920x1080 30 FPS": a live mode that failed. It names the mode, never a file.
pub fn cannot_open_mode(mode: &str) -> String {
    CANNOT_OPEN_MODE.replace("{mode}", mode)
}

pub fn more_than_32_channels(not_shown: u32) -> String {
    MORE_THAN_32_CHANNELS.replace("{n}", &not_shown.to_string())
}

pub fn ch_no_signal(channel: usize) -> String {
    CH_NO_SIGNAL.replace("{n}", &channel.to_string())
}

/// "DECODE IS SLOW: 46.0 OF 59.94 fps": the measured rate and the rate of the file.
pub fn decode_slow(measured: f64, rate: f64) -> String {
    let rate = format!("{rate:.2}");
    let rate = rate.trim_end_matches('0').trim_end_matches('.');
    let text = DECODE_SLOW
        .replace("{m}", &format!("{measured:.1}"))
        .replace("{r}", rate);
    with_unit(text, FPS)
}

pub fn times_first(count: usize) -> String {
    TIMES_FIRST.replace("{n}", &count.to_string())
}

pub fn from_time(time: &str) -> String {
    FROM_TIME.replace("{t}", time)
}

pub fn analyzed_range(a: &str, b: &str) -> String {
    ANALYZED_RANGE.replace("{a}", a).replace("{b}", b)
}

pub fn loudness_source(source: &str) -> String {
    LOUDNESS_SOURCE.replace("{s}", source)
}

pub fn integrated_from(time: &str) -> String {
    INTEGRATED_FROM.replace("{t}", time)
}

pub fn integrated_in_out(in_time: &str, out_time: &str) -> String {
    INTEGRATED_IN_OUT
        .replace("{a}", in_time)
        .replace("{b}", out_time)
}

pub fn to_time(time: &str) -> String {
    TO_TIME.replace("{t}", time)
}

pub fn characters_count(n: usize) -> String {
    CHARACTERS_COUNT.replace("{n}", &n.to_string())
}

pub fn frames_count(frames: u64) -> String {
    match frames {
        1 => FRAME_ONE.to_owned(),
        n => FRAMES_COUNT.replace("{n}", &n.to_string()),
    }
}

pub fn ch_clip(channel: usize) -> String {
    CH_CLIP.replace("{n}", &channel.to_string())
}

/// The operator's word for a track layout. mpv and ffprobe names such as `unknown16` or `quad`
/// are not shown: a layout with no standard name reads as its channel count.
pub fn layout_name(layout: &str, channels: usize) -> String {
    let l = layout.trim().to_ascii_lowercase();
    let b = l.as_bytes();
    match l.as_str() {
        "mono" => MONO.to_owned(),
        "stereo" => STEREO.to_owned(),
        // `5.1`, `7.1`, and variants such as `5.1(side)`.
        _ if b.len() >= 3 && b[0].is_ascii_digit() && b[1] == b'.' && b[2].is_ascii_digit() => {
            l[..3].to_owned()
        }
        _ if channels == 0 => NO_VALUE.to_owned(),
        _ => CHANNEL_COUNT.replace("{n}", &channels.to_string()),
    }
}

pub fn track(n: usize, layout: &str) -> String {
    TRACK
        .replace("{n}", &n.to_string())
        .replace("{layout}", layout)
}

pub fn mono_tracks(first: usize, last: usize) -> String {
    MONO_TRACKS
        .replace("{a}", &first.to_string())
        .replace("{b}", &last.to_string())
}

/// The last line of the settings panel: product and version, then commit and date, or UNKNOWN BUILD with no git.
pub fn build(version: &str, commit_and_date: Option<(&str, &str)>) -> String {
    let name = [ANYPLAY, version]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    match commit_and_date {
        Some((commit, date)) => [name.as_str(), commit, date]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(SEPARATOR),
        None => [name.as_str(), UNKNOWN_BUILD].join(SEPARATOR),
    }
}

pub fn runtime_file_missing(file: &str) -> String {
    RUNTIME_FILE_MISSING.replace("{file}", file)
}

pub fn runtime_load_failed(file: &str) -> String {
    RUNTIME_LOAD_FAILED.replace("{file}", file)
}

/// "MOVE METERS": the grip of a unit.
pub fn move_unit(unit: &str) -> String {
    MOVE_UNIT.replace("{s}", unit)
}

/// The state of a plugin row once the plugin is there, with its version when that is known.
pub fn installed(version: &str) -> String {
    if version.is_empty() {
        return INSTALLED.to_owned();
    }
    [INSTALLED, version].join(" ")
}

/// The start of a plugin help line: what the plugin adds, then a line that says to install the
/// link's target first. The link text follows it, then `plugin_help_tail`.
pub fn plugin_help_head(what: &str) -> String {
    format!("{what}\n{PLUGIN_HELP_INSTALL} ")
}

/// The end of a plugin help line, after the link text.
pub fn plugin_help_tail() -> String {
    format!(" {PLUGIN_HELP_TAIL}")
}

/// Where Blackmagic keeps the Desktop Video driver. AnyPlay never ships it (ADR 0013).
pub const BLACKMAGIC_DOWNLOAD_URL: &str =
    "https://www.blackmagicdesign.com/support/family/capture-and-playback";

/// Where NDI Tools, with the NDI runtime, comes from. AnyPlay never ships the runtime.
pub const NDI_DOWNLOAD_URL: &str = "https://ndi.video/tools/";

/// The fact for an NDI source: codec, frame rate, INTERLACED for a source that sends fields,
/// bandwidth. The rate has at most two decimals.
pub fn ndi_format(hx: bool, fps: f64, interlaced: bool, lowest: bool) -> String {
    let rate = format!("{fps:.2}");
    let rate = rate.trim_end_matches('0').trim_end_matches('.');
    let rate = format!("{rate} {FPS}");
    let mut facts = vec![if hx { NDI_HX } else { NDI }, &rate];
    if interlaced {
        facts.push(INTERLACED);
    }
    facts.push(if lowest { LOWEST } else { HIGHEST });
    facts.join(SEPARATOR)
}

/// The measured rate after the nominal one in the FRAME RATE cell: "  \u{2009}  25.0".
pub fn measured_rate_suffix(measured: &str) -> String {
    format!("{SEPARATOR}{measured}")
}

/// NO SIGNAL, a rule, then "NEXT TRY IN 4 s".
pub fn next_try_in(seconds: u64) -> String {
    NEXT_TRY_IN.replace("{n}", &seconds.to_string())
}

/// "CAPTIONS 2", the separator and "SRT": the heading of one caption track, numbered from 1.
pub fn caption_track_head(n: usize, short: &str) -> String {
    CAPTION_TRACK_HEAD
        .replace("{n}", &n.to_string())
        .replace("{s}", short)
}

/// "CAPTIONS 2": the caption selector with a track chosen, numbered from 1.
pub fn captions_number(n: usize) -> String {
    CAPTIONS_NUMBER.replace("{n}", &n.to_string())
}

/// "CC 3": the fact strip tag with the count of caption tracks.
pub fn cc_tag(count: usize) -> String {
    CC_TAG.replace("{n}", &count.to_string())
}

/// True for a fact strip tag made by `cc_tag`.
pub fn is_cc_tag(text: &str) -> bool {
    CC_TAG
        .strip_suffix("{n}")
        .and_then(|prefix| text.strip_prefix(prefix))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// "TRACK 2", then the separator and "FRANCAIS" when the track has a name.
pub fn track_head(n: usize, name: Option<&str>) -> String {
    match name.filter(|s| !s.is_empty()) {
        Some(name) => TRACK_HEAD
            .replace("{n}", &n.to_string())
            .replace("{name}", name),
        None => track_short(n),
    }
}

/// "TRACK 2".
pub fn track_short(n: usize) -> String {
    TRACK_SHORT.replace("{n}", &n.to_string())
}

/// "TRACKS 1 TO 16", the separator, then "16 x MONO PCM 24 bit 48 kHz".
pub fn track_group_head(first: usize, last: usize, facts: &str) -> String {
    TRACK_GROUP_HEAD
        .replace("{a}", &first.to_string())
        .replace("{b}", &last.to_string())
        .replace("{n}", &(last + 1 - first).to_string())
        .replace("{facts}", facts)
        .trim_end()
        .to_owned()
}

/// "2 TRACKS": the AUDIO cell tag of a file with two or more audio tracks.
pub fn track_count(n: usize) -> String {
    TRACK_COUNT.replace("{n}", &n.to_string())
}

/// "T2": the active track at the start of the AUDIO cell.
pub fn fact_track(n: usize) -> String {
    FACT_TRACK.replace("{n}", &n.to_string())
}

/// "ANALYZED", the separator and the track the run measured, then IN and OUT for a range.
pub fn analyzed_track(track: &str, range: Option<(&str, &str)>) -> String {
    match range {
        Some((a, b)) => {
            let r = analyzed_range(a, b);
            let tail = r.strip_prefix(ANALYZED).unwrap_or(&r);
            format!("{ANALYZED}{SEPARATOR}{track}{tail}")
        }
        None => format!("{ANALYZED}{SEPARATOR}{track}"),
    }
}
