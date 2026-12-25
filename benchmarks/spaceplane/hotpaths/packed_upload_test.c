// Narrow independent layout/overflow test, compile without SDL or Rust.
#include "../../../native/vulkan/packed_upload.h"
#include <assert.h>
#include <stdio.h>

int main(void){
    uint32_t offset[PACKED_UPLOAD_COUNT], total;
    size_t bytes[PACKED_UPLOAD_COUNT]={12,20,56,32};
    assert(packed_upload_layout(bytes,offset,&total));
    assert(offset[0]==0&&offset[1]==12&&offset[2]==32&&offset[3]==88&&total==120);
    bytes[0]=0;bytes[2]=0;
    assert(packed_upload_layout(bytes,offset,&total));
    assert(offset[0]==0&&offset[1]==0&&offset[2]==20&&offset[3]==20&&total==52);
    bytes[1]=bytes[3]=0;
    assert(packed_upload_layout(bytes,offset,&total)&&total==0);
    bytes[0]=UINT32_MAX-3u;
    assert(packed_upload_layout(bytes,offset,&total)&&total==UINT32_MAX-3u);
    bytes[3]=4;
    assert(!packed_upload_layout(bytes,offset,&total));
    bytes[0]=3;bytes[3]=0;
    assert(!packed_upload_layout(bytes,offset,&total));
#if SIZE_MAX > UINT32_MAX
    bytes[0]=(size_t)UINT32_MAX+1;
    assert(!packed_upload_layout(bytes,offset,&total));
#endif
    puts("packed upload layout: offsets, empty ranges, alignment and overflow passed");
}
