// Development probe only. Use the SDK's definitions for dyld and Mach.
#include <dlfcn.h>
#include <mach/mach.h>
#include <mach-o/dyld.h>
#include <stdint.h>
#include <string.h>

void *heat_open(const char *path, void **entry) {
    void *handle = dlopen(path, RTLD_NOW | RTLD_LOCAL | RTLD_FIRST);
    if (handle) *entry = dlsym(handle, "astral_heat_v1");
    return handle;
}

uint64_t resident_bytes(void) {
    mach_task_basic_info_data_t info;
    mach_msg_type_number_t count = MACH_TASK_BASIC_INFO_COUNT;
    if (task_info(mach_task_self(), MACH_TASK_BASIC_INFO, (task_info_t)&info, &count) != KERN_SUCCESS)
        return 0;
    return info.resident_size;
}

// The single supervisor thread owns all loader operations.
int heat_mapped(const char *path) {
    for (uint32_t i = 0; i < _dyld_image_count(); ++i) {
        const char *image = _dyld_get_image_name(i);
        if (image && !strcmp(path, image)) return 1;
    }
    return 0;
}
