// Pure neutral bitmap atlas clipping and packed-coverage checks.
#include "../../../native/vulkan/font_bitmap.h"
#include <stdio.h>
#include <stdlib.h>
#define CHECK(x) do{if(!(x)){fprintf(stderr,"line %d: %s\n",__LINE__,#x);return 1;}}while(0)
static size_t at(unsigned i,unsigned x,unsigned y){return (size_t)((i/16)*FONT_CELL_H+y)*FONT_ATLAS_W+(i%16)*FONT_CELL_W+x;}
int main(void){
    size_t n=(size_t)FONT_ATLAS_W*FONT_ATLAS_H;uint8_t *a=calloc(n,1),*b=calloc(n,1);CHECK(a&&b);
    unsigned i=17;int x=64,y=72;
    uint8_t gray[]={1,2,3,4,99,99,5,6,7,8,99,99,9,10,11,12,99,99};
    uint8_t upside[]={9,10,11,12,99,99,5,6,7,8,99,99,1,2,3,4,99,99};
    FT_Bitmap g={.rows=3,.width=4,.pitch=6,.buffer=gray,.num_grays=256,.pixel_mode=FT_PIXEL_MODE_GRAY};
    CHECK(font_bitmap_copy(a,i,x-2,y-1,&g));g.buffer=upside;g.pitch=-6;CHECK(font_bitmap_copy(b,i,x-2,y-1,&g));
    CHECK(!memcmp(a,b,n));CHECK(a[at(i,0,0)]==7&&a[at(i,1,0)]==8&&a[at(i,0,1)]==11&&a[at(i,1,1)]==12);
    CHECK(a[at(i,2,0)]==0&&a[at(i,0,2)]==0&&a[at(i-1,63,0)]==0);
    memset(a,0,n);memset(b,0,n);
    uint8_t mono[]={0x81,0xA8,0xff,0xee,0x7e,0x50,0xaa,0xff};
    uint8_t mono_up[]={0x7e,0x50,0xaa,0xff,0x81,0xA8,0xff,0xee};
    FT_Bitmap m={.rows=2,.width=13,.pitch=4,.buffer=mono,.pixel_mode=FT_PIXEL_MODE_MONO};
    CHECK(font_bitmap_copy(a,i,x-7,y+2,&m));m.buffer=mono_up;m.pitch=-4;CHECK(font_bitmap_copy(b,i,x-7,y+2,&m));CHECK(!memcmp(a,b,n));
    const uint8_t expected[]={255,255,0,255,0,255};for(unsigned k=0;k<6;k++)CHECK(a[at(i,k,2)]==expected[k]);
    CHECK(a[at(i,6,2)]==0&&a[at(i-1,63,2)]==0);
    uint8_t g2[]={0x1b,0x40};FT_Bitmap p2={.rows=1,.width=5,.pitch=2,.buffer=g2,.pixel_mode=FT_PIXEL_MODE_GRAY2};
    CHECK(font_bitmap_copy(a,i,x+60,y+71,&p2));const uint8_t e2[]={0,85,170,255};for(unsigned k=0;k<4;k++)CHECK(a[at(i,60+k,71)]==e2[k]);CHECK(a[at(i+1,0,71)]==0);
    uint8_t g4[]={0x08,0xf0};FT_Bitmap p4={.rows=1,.width=3,.pitch=2,.buffer=g4,.pixel_mode=FT_PIXEL_MODE_GRAY4};
    CHECK(font_bitmap_copy(a,i,x+2,y+6,&p4));CHECK(a[at(i,2,6)]==0&&a[at(i,3,6)]==136&&a[at(i,4,6)]==255);
    memcpy(b,a,n);m.pitch=1;CHECK(!font_bitmap_copy(a,i,x,y,&m));p4.pixel_mode=FT_PIXEL_MODE_LCD;CHECK(!font_bitmap_copy(a,i,x,y,&p4));CHECK(!memcmp(a,b,n));
    CHECK(font_bitmap_copy(a,i,INT64_MAX,INT64_MAX,&g));CHECK(font_bitmap_copy(a,i,INT64_MIN,INT64_MIN,&g));CHECK(!memcmp(a,b,n));
    free(a);free(b);puts("Exact grayscale, negative pitch, MONO/GRAY2/GRAY4, clipped/invalid bitmap policy passed");return 0;
}
