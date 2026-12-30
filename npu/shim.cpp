// The few XRT calls ZERO needs, behind a C interface. No C++ exception leaves
// this file: every failure returns -1 (or null) with a message in `err`.
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <xrt/xrt_bo.h>
#include <xrt/xrt_device.h>
#include <xrt/xrt_hw_context.h>
#include <xrt/xrt_kernel.h>

struct zx {
    xrt::device device;
    xrt::hw_context context;
    xrt::kernel kernel;
    std::vector<xrt::bo> buffers;
};

namespace {

template <typename F>
int guarded(char* err, size_t len, F&& body) {
    try {
        return body();
    } catch (const std::exception& e) {
        std::snprintf(err, len, "%s", e.what());
    } catch (...) {
        std::snprintf(err, len, "unknown XRT error");
    }
    return -1;
}

}  // namespace

extern "C" {

zx* zx_open(char* name, size_t name_len, char* err, size_t len) {
    zx* handle = nullptr;
    guarded(err, len, [&] {
        auto opened = std::make_unique<zx>();
        opened->device = xrt::device(0);
        const std::string found = opened->device.get_info<xrt::info::device::name>();
        std::snprintf(name, name_len, "%s", found.c_str());
        handle = opened.release();
        return 0;
    });
    return handle;
}

int zx_load(zx* h, const char* xclbin_path, char* err, size_t len) {
    return guarded(err, len, [&] {
        xrt::xclbin xclbin{std::string(xclbin_path)};
        h->device.register_xclbin(xclbin);
        h->context = xrt::hw_context(h->device, xclbin.get_uuid());
        h->kernel = xrt::kernel(h->context, "MLIR_AIE");
        return 0;
    });
}

// Returns the buffer's index. `instructions` buffers belong to the kernel.
int zx_buffer(zx* h, size_t bytes, int instructions, char* err, size_t len) {
    return guarded(err, len, [&] {
        const auto flags = instructions ? xrt::bo::flags::cacheable : xrt::bo::flags::host_only;
        const auto group = instructions ? h->kernel.group_id(1) : 0;
        h->buffers.emplace_back(h->device, bytes, flags, group);
        return static_cast<int>(h->buffers.size() - 1);
    });
}

void* zx_map(zx* h, int buffer, char* err, size_t len) {
    void* address = nullptr;
    guarded(err, len, [&] {
        address = h->buffers.at(buffer).map<void*>();
        return 0;
    });
    return address;
}

int zx_sync(zx* h, int buffer, int to_device, char* err, size_t len) {
    return guarded(err, len, [&] {
        h->buffers.at(buffer).sync(to_device ? XCL_BO_SYNC_BO_TO_DEVICE : XCL_BO_SYNC_BO_FROM_DEVICE);
        return 0;
    });
}

int zx_run(zx* h, int insts, uint32_t insts_bytes, int ctrl, int weights, int pos, int io,
           uint32_t timeout_ms, char* err, size_t len) {
    return guarded(err, len, [&] {
        const unsigned int opcode = 3;
        auto run = h->kernel(opcode, h->buffers.at(insts), insts_bytes, h->buffers.at(ctrl),
                             h->buffers.at(weights), h->buffers.at(pos), h->buffers.at(io));
        const auto state = run.wait(std::chrono::milliseconds(timeout_ms));
        if (state != ERT_CMD_STATE_COMPLETED) {
            std::snprintf(err, len, "NPU run ended in state %d", static_cast<int>(state));
            return -1;
        }
        return 0;
    });
}

}  // extern "C"
