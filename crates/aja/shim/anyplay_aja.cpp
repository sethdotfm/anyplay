// The card layer of ticket 122 on top of libajantv2. Every call opens the card, reads, and
// closes it again, so no handle outlives a call and close frees everything.

#include "anyplay_aja.h"

#include "ntv2card.h"
#include "ntv2devicescanner.h"
#include "ntv2utils.h"

#include <cstring>
#include <string>
#include <vector>

namespace {

void copy(char *dst, size_t size, const std::string &src) {
    std::strncpy(dst, src.c_str(), size - 1);
    dst[size - 1] = '\0';
}

bool open(uint32_t index, CNTV2Card &card) {
    return CNTV2DeviceScanner::GetDeviceAtIndex(index, card) && card.IsOpen();
}

// The serial number, or a name from the scanner index when the card reports none.
std::string serial_of(CNTV2Card &card, uint32_t index) {
    std::string serial;
    if (!card.GetSerialNumberString(serial) || serial.empty()) {
        serial = "index" + std::to_string(index);
    }
    return serial;
}

std::vector<NTV2VideoFormat> formats(CNTV2Card &card) {
    std::vector<NTV2VideoFormat> out;
    for (ULWord f : card.GetSupportedItems(kNTV2EnumsID_VideoFormat)) {
        const NTV2VideoFormat vf = NTV2VideoFormat(f);
        if (NTV2_IS_VALID_VIDEO_FORMAT(vf)) {
            out.push_back(vf);
        }
    }
    return out;
}

}  // namespace

extern "C" {

uint32_t ap_aja_abi(void) { return AP_AJA_ABI; }

uint32_t ap_aja_card_count(void) {
    uint32_t n = 0;
    CNTV2Card card;
    while (open(n, card)) {
        card.Close();
        n++;
    }
    return n;
}

int32_t ap_aja_card(uint32_t index, ap_aja_card_info *out) {
    CNTV2Card card;
    if (out == nullptr || !open(index, card)) {
        return 0;
    }
    copy(out->serial, sizeof out->serial, serial_of(card, index));
    copy(out->name, sizeof out->name, card.GetDisplayName());
    out->inputs = card.GetNumSupported(kDeviceGetNumVideoInputs) +
                  card.GetNumSupported(kDeviceGetNumHDMIVideoInputs);
    out->audio_channels = card.GetNumSupported(kDeviceGetMaxAudioChannels);
    out->mode_count = uint32_t(formats(card).size());
    return 1;
}

int32_t ap_aja_mode(uint32_t index, uint32_t mode, ap_aja_mode_info *out) {
    CNTV2Card card;
    if (out == nullptr || !open(index, card)) {
        return 0;
    }
    const std::vector<NTV2VideoFormat> all = formats(card);
    if (mode >= all.size()) {
        return 0;
    }
    const NTV2VideoFormat vf = all[mode];
    ULWord num = 0, den = 0;
    if (!GetFramesPerSecond(GetNTV2FrameRateFromVideoFormat(vf), num, den) || den == 0) {
        return 0;
    }
    copy(out->id, sizeof out->id, NTV2VideoFormatToString(vf, true));
    out->width = GetDisplayWidth(vf);
    out->height = GetDisplayHeight(vf);
    out->fps_num = num;
    out->fps_den = den;
    out->interlaced = IsProgressivePicture(vf) ? 0 : 1;
    return 1;
}

int32_t ap_aja_rp188(const char *serial, uint32_t input, uint32_t out[3]) {
    if (serial == nullptr || out == nullptr) {
        return 0;
    }
    CNTV2Card card;
    for (uint32_t i = 0; open(i, card); i++) {
        if (serial_of(card, i) != serial) {
            card.Close();
            continue;
        }
        NTV2_RP188 rp;
        if (input >= card.GetNumSupported(kDeviceGetNumVideoInputs) ||
            !card.GetRP188Data(NTV2Channel(input), rp) || !rp.IsValid()) {
            return 0;
        }
        out[0] = rp.fDBB;
        out[1] = rp.fLo;
        out[2] = rp.fHi;
        return 1;
    }
    return 0;
}

}  // extern "C"
