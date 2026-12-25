#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include <ft2build.h>
#include FT_FREETYPE_H

enum { FONT_ATLAS_W=1024,FONT_ATLAS_H=1728,FONT_CELL_W=64,FONT_CELL_H=72,FONT_GLYPHS=384 };

// A FreeType bitmap is not necessarily one byte per glyph pixel. Clip once
// against the existing atlas cell, preserve ordinary grayscale bytes, and
// expand legitimate packed coverage without reading across row boundaries.
static inline bool font_bitmap_copy(uint8_t *atlas,unsigned i,int64_t x0,int64_t y0,const FT_Bitmap *bitmap){
    if(i>=FONT_GLYPHS)return false;
    if(!bitmap->width||!bitmap->rows)return true;
    if(!bitmap->buffer||!bitmap->pitch)return false;
    unsigned bits;
    switch(bitmap->pixel_mode){
    case FT_PIXEL_MODE_GRAY:bits=8;break;
    case FT_PIXEL_MODE_MONO:bits=1;break;
    case FT_PIXEL_MODE_GRAY2:bits=2;break;
    case FT_PIXEL_MODE_GRAY4:bits=4;break;
    default:return false;
    }
    unsigned per_byte=8/bits,mask=(1u<<bits)-1;
    size_t row_bytes=bitmap->width/per_byte+(bitmap->width%per_byte!=0);
    size_t pitch=bitmap->pitch<0?(size_t)-(int64_t)bitmap->pitch:(size_t)bitmap->pitch;
    if(pitch<row_bytes||(size_t)(bitmap->rows-1)>(size_t)PTRDIFF_MAX/pitch)return false;
    // FreeType's pitch is the signed step DOWN one row; for an up-flow
    // bitmap the first displayed row is at the high end of its storage.
    const uint8_t *top=bitmap->buffer;
    if(bitmap->pitch<0)top+=(size_t)(bitmap->rows-1)*pitch;
    int64_t cx=(i%16)*FONT_CELL_W,cy=(i/16)*FONT_CELL_H;
    if(x0>=cx+FONT_CELL_W||y0>=cy+FONT_CELL_H||
       x0<=cx-(int64_t)bitmap->width||y0<=cy-(int64_t)bitmap->rows)return true;
    int64_t left=x0>cx?x0:cx,right=x0+bitmap->width<cx+FONT_CELL_W?x0+bitmap->width:cx+FONT_CELL_W;
    int64_t above=y0>cy?y0:cy,below=y0+bitmap->rows<cy+FONT_CELL_H?y0+bitmap->rows:cy+FONT_CELL_H;
    if(left>=right||above>=below)return true;
    size_t begin=(size_t)(left-x0),amount=(size_t)(right-left);
    for(int64_t y=above;y<below;y++){
        const uint8_t *src=top+(ptrdiff_t)(y-y0)*bitmap->pitch;
        uint8_t *dst=atlas+(size_t)y*FONT_ATLAS_W+(size_t)left;
        if(bits==8)memcpy(dst,src+begin,amount);
        else for(size_t x=0;x<amount;x++){
            size_t pixel=begin+x;unsigned shift=8-bits-(unsigned)(pixel%per_byte)*bits;
            dst[x]=(uint8_t)(((src[pixel/per_byte]>>shift)&mask)*(255/mask));
        }
    }
    return true;
}
