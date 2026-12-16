// anyplay-ndi: the NDI helper program of ADR 0013. Protocol 1.0, one JSON object for each line.
// stdin carries commands from AnyPlay and stdout carries events. stderr is the log.
//
// Not yet built against a real SDK. The picture and audio path into shared memory is not
// written: `opened` names no shared memory.

#include <atomic>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <iostream>
#include <mutex>
#include <string>
#include <thread>

#ifdef _WIN32
#include <windows.h>
#else
#include <dlfcn.h>
#endif
#include "Processing.NDI.DynamicLoad.h"
#include "Processing.NDI.Lib.h"

namespace {

constexpr int kMajor = 1;
constexpr int kMinor = 0;
std::mutex g_out;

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
    std::lock_guard<std::mutex> lock(g_out);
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

void error(const char* code, const std::string& reason) {
    emit(std::string("{\"type\":\"error\",\"code\":\"") + code + "\",\"reason\":\"" +
         json_escape(reason) + "\"}");
}

// The runtime library: NDI_RUNTIME_DIR_V6 first, then the place NDI Tools installs it.
const NDIlib_v6* load_runtime() {
    std::string dir;
    if (const char* env = std::getenv(NDILIB_REDIST_FOLDER)) dir = env;
#ifdef _WIN32
    std::string path = (dir.empty() ? std::string() : dir + "\\") + NDILIB_LIBRARY_NAME;
    HMODULE lib = LoadLibraryA(path.c_str());
    if (!lib) return nullptr;
    auto load = reinterpret_cast<const NDIlib_v6* (*)(void)>(GetProcAddress(lib, "NDIlib_v6_load"));
#else
    std::string path = (dir.empty() ? std::string("/usr/local/lib") : dir) + "/" + NDILIB_LIBRARY_NAME;
    void* lib = dlopen(path.c_str(), RTLD_LOCAL | RTLD_LAZY);
    if (!lib) return nullptr;
    auto load = reinterpret_cast<const NDIlib_v6* (*)(void)>(dlsym(lib, "NDIlib_v6_load"));
#endif
    return load ? load() : nullptr;
}

struct Format {
    int width = 0, height = 0, fps_num = 0, fps_den = 1, channels = 0, rate = 0;
    bool progressive = true;
    bool operator!=(const Format& o) const {
        return width != o.width || height != o.height || fps_num != o.fps_num ||
               fps_den != o.fps_den || channels != o.channels || rate != o.rate ||
               progressive != o.progressive;
    }
};

std::string format_json(const Format& f, bool lowest) {
    // The standard SDK gives decoded frames only, so the codec is reported as full NDI.
    return std::string("{\"codec\":\"full\",\"width\":") + std::to_string(f.width) +
           ",\"height\":" + std::to_string(f.height) + ",\"fps_num\":" + std::to_string(f.fps_num) +
           ",\"fps_den\":" + std::to_string(f.fps_den) +
           ",\"progressive\":" + (f.progressive ? "true" : "false") +
           ",\"audio_channels\":" + std::to_string(f.channels) +
           ",\"sample_rate\":" + std::to_string(f.rate) + ",\"bandwidth\":\"" +
           (lowest ? "lowest" : "highest") + "\"}";
}

class Receiver {
  public:
    Receiver(const NDIlib_v6* ndi, NDIlib_recv_instance_t recv, bool lowest)
        : ndi_(ndi), recv_(recv), lowest_(lowest), thread_([this] { run(); }) {}
    ~Receiver() {
        stop_ = true;
        thread_.join();
        ndi_->recv_destroy(recv_);
    }

  private:
    void run() {
        Format format;
        bool opened = false;
        while (!stop_) {
            NDIlib_video_frame_v2_t video;
            NDIlib_audio_frame_v3_t audio;
            switch (ndi_->recv_capture_v3(recv_, &video, &audio, nullptr, 200)) {
                case NDIlib_frame_type_video: {
                    Format next = format;
                    next.width = video.xres;
                    next.height = video.yres;
                    next.fps_num = video.frame_rate_N;
                    next.fps_den = video.frame_rate_D;
                    next.progressive = video.frame_format_type == NDIlib_frame_format_type_progressive;
                    const int64_t tc = video.timecode;
                    ndi_->recv_free_video_v2(recv_, &video);
                    if (!opened) {
                        emit("{\"type\":\"opened\",\"shm\":{\"name\":\"\",\"size\":0},\"format\":" +
                             format_json(next, lowest_) + "}");
                        opened = true;
                    } else if (next != format) {
                        emit("{\"type\":\"format\",\"format\":" + format_json(next, lowest_) + "}");
                    }
                    format = next;
                    emit("{\"type\":\"timecode\",\"ticks\":" + std::to_string(tc) + "}");
                    break;
                }
                case NDIlib_frame_type_audio:
                    format.channels = audio.no_channels;
                    format.rate = audio.sample_rate;
                    ndi_->recv_free_audio_v3(recv_, &audio);
                    break;
                default:
                    break;
            }
        }
    }

    const NDIlib_v6* ndi_;
    NDIlib_recv_instance_t recv_;
    bool lowest_;
    std::atomic<bool> stop_{false};
    std::thread thread_;
};

}  // namespace

int main() {
    const NDIlib_v6* ndi = load_runtime();
    const bool runtime = ndi && ndi->initialize();
    emit(std::string("{\"type\":\"hello\",\"version\":{\"major\":") + std::to_string(kMajor) +
         ",\"minor\":" + std::to_string(kMinor) + "},\"helper\":\"anyplay-ndi 1.0.0\",\"runtime\":" +
         (runtime ? "true" : "false") + "}");

    NDIlib_find_instance_t finder = nullptr;
    Receiver* receiver = nullptr;
    std::string line;
    while (std::getline(std::cin, line)) {
        const std::string type = field(line, "type");
        if (type == "bye") break;
        if (type == "hello") continue;
        if (!runtime) {
            error("no_driver", "The NDI runtime is not installed.");
            continue;
        }
        if (type == "list_sources") {
            if (!finder) {
                NDIlib_find_create_t create;
                create.show_local_sources = true;
                finder = ndi->find_create_v2(&create);
                // Discovery needs a moment after the first call.
                ndi->find_wait_for_sources(finder, 1000);
            }
            uint32_t count = 0;
            const NDIlib_source_t* sources = ndi->find_get_current_sources(finder, &count);
            std::string out = "{\"type\":\"sources\",\"sources\":[";
            for (uint32_t i = 0; i < count; ++i) {
                if (i) out += ",";
                out += "{\"name\":\"" + json_escape(sources[i].p_ndi_name ? sources[i].p_ndi_name : "") + "\"";
                if (sources[i].p_url_address) {
                    out += ",\"url\":\"" + json_escape(sources[i].p_url_address) + "\"";
                }
                out += "}";
            }
            emit(out + "]}");
        } else if (type == "open_source") {
            delete receiver;
            receiver = nullptr;
            const std::string name = field(line, "name");
            const bool lowest = field(line, "bandwidth") == "lowest";
            NDIlib_source_t source;
            source.p_ndi_name = name.c_str();
            NDIlib_recv_create_v3_t create;
            create.source_to_connect_to = source;
            create.color_format = NDIlib_recv_color_format_UYVY_BGRA;
            create.bandwidth = lowest ? NDIlib_recv_bandwidth_lowest : NDIlib_recv_bandwidth_highest;
            create.allow_video_fields = true;
            NDIlib_recv_instance_t recv = ndi->recv_create_v3(&create);
            if (!recv) {
                error("no_device", "The NDI source did not open.");
                continue;
            }
            receiver = new Receiver(ndi, recv, lowest);
        } else if (type == "close") {
            delete receiver;
            receiver = nullptr;
            emit("{\"type\":\"status\",\"state\":\"idle\",\"dropped\":0}");
        }
    }
    delete receiver;
    if (finder) ndi->find_destroy(finder);
    if (runtime) ndi->destroy();
    return 0;
}
