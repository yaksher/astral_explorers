// The cache key is the complete byte range, never a producer pointer or
// hash. Exercise bounded policy independent of SDL.
#include "../../../native/vulkan/ui_residency.h"
#include <stdio.h>
#define CHECK(x) do{if(!(x)){fprintf(stderr,"line %d: %s\n",__LINE__,#x);return 1;}}while(0)
int main(void){
    UiRangeResidency s={0};uint8_t a[64]={0},b[64]={0};bool remember=false;
    CHECK(!ui_range_skip(&s,a,sizeof(a),true,&remember)&&!remember);
    CHECK(!ui_range_skip(&s,a,sizeof(a),true,&remember)&&remember);
    ui_range_record(&s,a,sizeof(a));CHECK(s.valid&&s.capacity==sizeof(a));
    CHECK(ui_range_skip(&s,b,sizeof(b),true,&remember)&&!remember); // different address
    a[63]=1;CHECK(!ui_range_skip(&s,a,sizeof(a),true,&remember)&&!remember&&!s.valid); // same address, changed tail
    for(unsigned i=0;i<UI_RETRY_FRAMES;i++)CHECK(!ui_range_skip(&s,a,sizeof(a),true,&remember)&&!remember);
    CHECK(!ui_range_skip(&s,a,sizeof(a),true,&remember)&&remember);
    ui_range_record(&s,a,sizeof(a));CHECK(ui_range_skip(&s,a,sizeof(a),true,&remember));
    CHECK(!ui_range_skip(&s,a,sizeof(a)-1,true,&remember)&&!remember&&!s.valid);
    for(unsigned i=0;i<UI_RETRY_FRAMES;i++)CHECK(!ui_range_skip(&s,a,sizeof(a)-1,true,&remember)&&!remember);
    CHECK(!ui_range_skip(&s,a,sizeof(a)-1,true,&remember)&&remember);ui_range_record(&s,a,sizeof(a)-1);
    CHECK(!ui_range_skip(&s,a,0,true,&remember)&&!remember&&!s.snapshot&&!s.capacity);
    CHECK(!ui_range_skip(&s,a,UI_RANGE_MAX+1,true,&remember)&&!remember&&!s.snapshot&&!s.capacity);
    CHECK(!ui_range_skip(&s,a,sizeof(a),false,&remember)&&!remember&&!s.snapshot);
    ui_range_clear(&s);puts("Exact byte/address/length/cooldown/retirement UI residency policy passed");return 0;
}
