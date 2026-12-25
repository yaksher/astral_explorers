#include "../../../native/vulkan/scenery_stage.h"
#include <assert.h>
#include <stdio.h>
int main(void){
    size_t bytes[SCENERY_STAGE_RANGES]={642816,0,32832};
    uint32_t offsets[SCENERY_STAGE_RANGES],total;
    assert(scenery_stage_layout(bytes,offsets,&total));
    assert(offsets[0]==0&&offsets[1]==642816&&offsets[2]==642816&&total==675648);
    assert(scenery_stage_size(total)==1024*1024);
    bytes[0]=SCENERY_STAGE_LIMIT-4;bytes[1]=4;bytes[2]=0;
    assert(scenery_stage_layout(bytes,offsets,&total)&&total==SCENERY_STAGE_LIMIT);
    assert(scenery_stage_size(total)==SCENERY_STAGE_LIMIT);
    bytes[2]=4;assert(!scenery_stage_layout(bytes,offsets,&total));
    bytes[0]=SIZE_MAX;assert(!scenery_stage_layout(bytes,offsets,&total));
    bytes[0]=3;bytes[1]=bytes[2]=0;assert(!scenery_stage_layout(bytes,offsets,&total));
    bytes[0]=0;assert(!scenery_stage_layout(bytes,offsets,&total));
    assert(!scenery_stage_size(0)&&!scenery_stage_size(SCENERY_STAGE_LIMIT+1));
    assert(scenery_stage_size(4)==64*1024);
    puts("scenery staging: aligned offsets, empty/oversize and overflow fallback, bounded high-water capacity passed");
}
