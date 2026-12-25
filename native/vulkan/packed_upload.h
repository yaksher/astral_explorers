#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// SDL buffer-copy offsets/sizes are four-byte aligned, and the API's
// transfer size and offsets are uint32_t. Do not reject an otherwise
// valid set of large independent uploads: the caller falls back if
// the aggregate cannot be represented.
enum { PACKED_UPLOAD_COUNT = 4 };
static inline bool packed_upload_layout(const size_t bytes[PACKED_UPLOAD_COUNT],
                                        uint32_t offsets[PACKED_UPLOAD_COUNT],
                                        uint32_t *total) {
    uint32_t n=0;
    for(size_t i=0;i<PACKED_UPLOAD_COUNT;i++){
        if(bytes[i]%4||bytes[i]>UINT32_MAX-n)return false;
        offsets[i]=n;n+=(uint32_t)bytes[i];
    }
    *total=n;return true;
}
