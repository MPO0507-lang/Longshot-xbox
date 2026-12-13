// A lost device's VK_EXT_device_fault report (vk_draw.cpp device_fault_report, cut) against a stand-in driver. A driver
// with vendor binary data answers the second query VK_INCOMPLETE (the report asks for none of that data): its fault
// description, addresses and vendor lines are said all the same. A query that fails is said with its result, never
// dropped without a line (issue 3927: RX_VK_FAULT_INFO=1 printed nothing after an NVIDIA device loss). Only the
// entries the driver wrote are said, and a description that fills its array is read no further.
#define VK_NO_PROTOTYPES
#include "doctest.h"
#include <vulkan/vulkan.h>
#include "std_all.h"
static std::vector<std::string> logs;
static void logf(const char* format, ...) {
    char line[1024];
    va_list a;
    va_start(a, format);
    std::vsnprintf(line, sizeof line, format, a);
    va_end(a);
    logs.emplace_back(line);
}
struct { VkDevice device = reinterpret_cast<VkDevice>(uintptr_t{1}); bool device_fault = true; } dev;
static VkResult second_gives = VK_SUCCESS, first_gives = VK_SUCCESS;
static uint32_t binary_size = 0, addresses_counted = 1, addresses_written = 1;
static bool full_descriptions = false;   // (all 256 bytes used, no NUL: the struct's next bytes follow it)
static VKAPI_ATTR VkResult VKAPI_CALL fault_info(VkDevice, VkDeviceFaultCountsEXT* counts, VkDeviceFaultInfoEXT* info) {
    if (!info) {
        counts->addressInfoCount = addresses_counted, counts->vendorInfoCount = 1, counts->vendorBinarySize = binary_size;
        return first_gives;
    }
    std::snprintf(info->description, sizeof info->description, "%s", "page fault in a fragment shader");
    // (a driver writes at most the counts it is given, and sets them to what it wrote)
    counts->addressInfoCount = std::min(counts->addressInfoCount, addresses_written);
    for (uint32_t i = 0; i < counts->addressInfoCount; i++)
        info->pAddressInfos[i] = {VK_DEVICE_FAULT_ADDRESS_TYPE_READ_INVALID_EXT, 0x7f3a00010000ull + i * 0x1000, 0xfff};
    if (counts->vendorInfoCount) {
        std::snprintf(info->pVendorInfos[0].description, sizeof info->pVendorInfos[0].description, "%s", "MMU fault");
        info->pVendorInfos[0].vendorFaultCode = 0x1f, info->pVendorInfos[0].vendorFaultData = 0x2;
    }
    if (full_descriptions) {
        std::memset(info->description, 'd', sizeof info->description);
        if (counts->vendorInfoCount) std::memset(info->pVendorInfos[0].description, 'v', sizeof info->pVendorInfos[0].description);
    }
    return second_gives;
}
static PFN_vkGetDeviceFaultInfoEXT vkGetDeviceFaultInfoEXT = fault_info;
#include "cut/fault_report.inc"
static bool said(const char* s) {
    for (const auto& l : logs) if (l.find(s) != std::string::npos) return true;
    return false;
}
static int lines_with(const char* s) {
    int n = 0;
    for (const auto& l : logs) n += l.find(s) != std::string::npos;
    return n;
}
static void run(VkResult first, VkResult second, uint32_t binary, uint32_t counted = 1, uint32_t written = 1,
                bool full = false) {
    logs.clear(), first_gives = first, second_gives = second, binary_size = binary;
    addresses_counted = counted, addresses_written = written, full_descriptions = full;
    device_fault_report();
    for (const auto& l : logs) MESSAGE(l);
}

TEST_CASE("a fault report whose driver has vendor binary data is said whole") {
    run(VK_SUCCESS, VK_INCOMPLETE, 4096);
    CHECK(said("vk: device fault: page fault in a fragment shader"));
    CHECK(said("read invalid at 0x7f3a00010000 (precision 0xfff)"));
    CHECK(said("vendor: MMU fault (code 0x1f, data 0x2)"));
}

TEST_CASE("a fault report with no vendor binary data is said as before") {
    run(VK_SUCCESS, VK_SUCCESS, 0);
    CHECK(said("vk: device fault: page fault in a fragment shader"));
    CHECK(said("read invalid at 0x7f3a00010000"));
}

TEST_CASE("a second fault query that fails is said with its result") {
    run(VK_SUCCESS, VK_ERROR_OUT_OF_HOST_MEMORY, 0);
    CHECK(said("vk: device fault: no information (-1, from the second query)"));
    CHECK(logs.size() == 1);
}

TEST_CASE("a driver that writes fewer addresses than it counted has only those said") {
    run(VK_SUCCESS, VK_SUCCESS, 0, 3, 2);
    CHECK(lines_with("read invalid at") == 2);
    CHECK(!said("none at"));   // (an entry the driver did not write)
}

TEST_CASE("a description that fills its 256 bytes is said to its end and no further") {
    run(VK_SUCCESS, VK_SUCCESS, 0, 1, 1, true);
    const std::string d(VK_MAX_DESCRIPTION_SIZE, 'd'), v(VK_MAX_DESCRIPTION_SIZE, 'v');
    CHECK(said(("vk: device fault: " + d).c_str()));
    CHECK(!said((d + "d").c_str()));
    CHECK(said(("vendor: " + v + " (code 0x1f").c_str()));
}
