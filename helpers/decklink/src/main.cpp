// anyplay-decklink: the helper program of ADR 0013. Protocol 1.0, one JSON object for each line.
// stdin carries commands from AnyPlay and stdout carries events. stderr is the log.
//
// Not yet built against a real SDK. The frame path (open, start, shared memory, timecode) is
// not written; those commands answer with an error.

#include <cstdio>
#include <iostream>
#include <string>
#include <vector>

#ifdef _WIN32
#include <comutil.h>
#include <windows.h>
#endif
#include "DeckLinkAPI.h"

namespace {

constexpr int kMajor = 1;
constexpr int kMinor = 0;

std::string json_escape(const std::string& s) {
    std::string out;
    for (unsigned char c : s) {
        switch (c) {
            case '"': out += "\\\""; break;
            case '\\': out += "\\\\"; break;
            case '\n': out += "\\n"; break;
            case '\r': out += "\\r"; break;
            case '\t': out += "\\t"; break;
            default:
                if (c < 0x20) {
                    char buf[8];
                    std::snprintf(buf, sizeof buf, "\\u%04x", c);
                    out += buf;
                } else {
                    out += static_cast<char>(c);
                }
        }
    }
    return out;
}

// A write to a closed pipe ends the helper, so it never outlives AnyPlay.
void emit(const std::string& line) {
    if (std::fputs(line.c_str(), stdout) < 0 || std::fputc('\n', stdout) < 0 ||
        std::fflush(stdout) != 0) {
        std::exit(1);
    }
}

// The value of a string field of a flat object. Enough for the commands of protocol 1.0.
std::string field(const std::string& line, const std::string& key) {
    const std::string needle = "\"" + key + "\":\"";
    auto at = line.find(needle);
    if (at == std::string::npos) return "";
    at += needle.size();
    std::string out;
    for (; at < line.size() && line[at] != '"'; ++at) {
        if (line[at] == '\\' && at + 1 < line.size()) ++at;
        out += line[at];
    }
    return out;
}

void emit_error(const char* code, const std::string& reason) {
    emit(std::string("{\"type\":\"error\",\"code\":\"") + code + "\",\"reason\":\"" +
         json_escape(reason) + "\"}");
}

#ifdef _WIN32
std::string to_utf8(BSTR s) {
    if (!s) return "";
    int n = WideCharToMultiByte(CP_UTF8, 0, s, -1, nullptr, 0, nullptr, nullptr);
    std::string out(n > 0 ? n - 1 : 0, '\0');
    WideCharToMultiByte(CP_UTF8, 0, s, -1, out.data(), n, nullptr, nullptr);
    SysFreeString(s);
    return out;
}
IDeckLinkIterator* make_iterator() {
    IDeckLinkIterator* it = nullptr;
    CoCreateInstance(CLSID_CDeckLinkIterator, nullptr, CLSCTX_ALL, IID_IDeckLinkIterator,
                     reinterpret_cast<void**>(&it));
    return it;
}
#else
std::string to_utf8(CFStringRef s) {
    if (!s) return "";
    char buf[512];
    std::string out;
    if (CFStringGetCString(s, buf, sizeof buf, kCFStringEncodingUTF8)) out = buf;
    CFRelease(s);
    return out;
}
IDeckLinkIterator* make_iterator() { return CreateDeckLinkIteratorInstance(); }
#endif

// The four letters of a BMDDisplayMode, for example "Hp59". The id of a mode in the protocol.
std::string mode_id(BMDDisplayMode m) {
    std::string s(4, ' ');
    s[0] = static_cast<char>(m >> 24);
    s[1] = static_cast<char>(m >> 16);
    s[2] = static_cast<char>(m >> 8);
    s[3] = static_cast<char>(m);
    return s;
}

std::string modes_json(IDeckLinkInput* input) {
    std::string out = "[";
    IDeckLinkDisplayModeIterator* it = nullptr;
    if (input && input->GetDisplayModeIterator(&it) == S_OK) {
        IDeckLinkDisplayMode* mode = nullptr;
        bool first = true;
        while (it->Next(&mode) == S_OK) {
            BMDTimeValue value = 0;
            BMDTimeScale scale = 1;
            mode->GetFrameRate(&value, &scale);
            const bool interlaced = mode->GetFieldDominance() != bmdProgressiveFrame &&
                                    mode->GetFieldDominance() != bmdProgressiveSegmentedFrame;
            if (!first) out += ",";
            first = false;
            out += "{\"id\":\"" + json_escape(mode_id(mode->GetDisplayMode())) +
                   "\",\"width\":" + std::to_string(mode->GetWidth()) +
                   ",\"height\":" + std::to_string(mode->GetHeight()) +
                   ",\"fps_num\":" + std::to_string(scale) + ",\"fps_den\":" +
                   std::to_string(value) + ",\"interlaced\":" + (interlaced ? "true" : "false") + "}";
            mode->Release();
        }
        it->Release();
    }
    return out + "]";
}

void list_devices() {
    IDeckLinkIterator* it = make_iterator();
    std::string out = "{\"type\":\"devices\",\"devices\":[";
    if (it) {
        IDeckLink* card = nullptr;
        bool first = true;
        int index = 0;
        while (it->Next(&card) == S_OK) {
#ifdef _WIN32
            BSTR name = nullptr;
#else
            CFStringRef name = nullptr;
#endif
            card->GetDisplayName(&name);
            IDeckLinkInput* input = nullptr;
            IDeckLinkOutput* output = nullptr;
            card->QueryInterface(IID_IDeckLinkInput, reinterpret_cast<void**>(&input));
            card->QueryInterface(IID_IDeckLinkOutput, reinterpret_cast<void**>(&output));
            bool key_fill = false;
            int64_t channels = 0;
            IDeckLinkProfileAttributes* attrs = nullptr;
            if (card->QueryInterface(IID_IDeckLinkProfileAttributes,
                                     reinterpret_cast<void**>(&attrs)) == S_OK) {
#ifdef _WIN32
                BOOL flag = FALSE;
#else
                bool flag = false;
#endif
                if (attrs->GetFlag(BMDDeckLinkSupportsInternalKeying, &flag) == S_OK) key_fill = flag;
                attrs->GetInt(BMDDeckLinkMaximumAudioChannels, &channels);
                attrs->Release();
            }
            if (!first) out += ",";
            first = false;
            out += "{\"id\":\"card" + std::to_string(index++) + "\",\"name\":\"" +
                   json_escape(to_utf8(name)) + "\",\"input\":" + (input ? "true" : "false") +
                   ",\"output\":" + (output ? "true" : "false") + ",\"key_fill\":" +
                   (key_fill ? "true" : "false") + ",\"modes\":" + modes_json(input) +
                   ",\"audio_channels\":" + std::to_string(channels) + "}";
            if (input) input->Release();
            if (output) output->Release();
            card->Release();
        }
        it->Release();
    }
    emit(out + "]}");
}

}  // namespace

int main() {
#ifdef _WIN32
    CoInitializeEx(nullptr, COINIT_MULTITHREADED);
#endif
    IDeckLinkIterator* probe = make_iterator();
    const bool driver = probe != nullptr;
    if (probe) probe->Release();
    emit("{\"type\":\"hello\",\"version\":{\"major\":" + std::to_string(kMajor) + ",\"minor\":" +
         std::to_string(kMinor) + "},\"helper\":\"anyplay-decklink 1.0.0\",\"driver\":" +
         (driver ? "true" : "false") + "}");

    std::string line;
    while (std::getline(std::cin, line)) {
        const std::string type = field(line, "type");
        if (type == "bye") return 0;
        if (type == "list_devices") {
            list_devices();
        } else if (type == "open_input" || type == "open_output" || type == "set_mode" ||
                   type == "start") {
            emit_error("internal", "This helper build cannot open a card yet.");
        } else if (type == "hello" || type == "stop" || type == "close") {
            // Nothing to do while no card is open.
        }
        // A type that this helper does not know is skipped, as the protocol says.
    }
    return 0;
}
