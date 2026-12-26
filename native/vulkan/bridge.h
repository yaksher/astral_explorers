#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include "../portrait.h"
// Target dimensions are physical pixels. UI vertices use points.
typedef struct { uint32_t width,height; float pointsWide,pointsHigh; } Surface;
_Static_assert(sizeof(Surface)==16 && offsetof(Surface,pointsWide)==8,"Surface layout mismatch");
enum { WindowOutput=0, CaptureOutput=1, ReplayOutput=2 };

typedef struct {
    float w,h,dt,x,y,scroll;
    bool down,pressed,released,rightDown,rightPressed,pressControl;
    uint8_t keys[256],hits[256];
    bool focusLost;
    bool pilotChanged;
    char pilotPath[1024];
    uint8_t addressEdits[16];
    uint8_t textEdits[256];
    float mouseDx,mouseDy;
    bool mouseCaptured;
} Input;
typedef struct {
    uint32_t first,count;
    float pose[12];
    uint32_t flexStart, flexCount;
} DebrisDraw;
typedef struct {
    float position[3],normal[3];
    uint32_t color,part,logical,slot;
} HullVertex;
_Static_assert(sizeof(HullVertex)==40 && offsetof(HullVertex,part)==28 && offsetof(HullVertex,logical)==32 && offsetof(HullVertex,slot)==36,"Hull layout mismatch");
typedef struct {
    float center[3],age,normal[3],scale,direction[3],air;
    uint32_t kind,seed;
} Effect;
_Static_assert(sizeof(Effect)==56 && offsetof(Effect,kind)==48,"Effect layout mismatch");
typedef struct {
    float x,y,size;
    uint32_t before,page;
} Thumbnail;
_Static_assert(sizeof(Thumbnail)==20 && offsetof(Thumbnail,before)==12,"Thumbnail layout mismatch");
typedef struct {
    const void *shapes; size_t shapeCount;
    const void *letters; size_t letterCount;
    float scene[92];
    const HullVertex *model;
    const uint32_t *indices;
    size_t modelCount,indexCount,activeCount;
    uint64_t revision;
    const DebrisDraw *debris;
    size_t debrisCount;
    const void *terrain; size_t patchCount;
    const float (*flex)[8]; size_t flexCount;
    const void *trees, *sprites;
    size_t treeCount, spriteCount;
    const Effect *effects;
    size_t effectCount;
    const uint8_t *albedo;
    size_t albedoCount;
    uint64_t albedoRevision;
    const Thumbnail *thumbnails;
    size_t thumbnailCount;
    const uint8_t *thumbnailPixels;
    size_t thumbnailPages;
    uint64_t thumbnailRevision;
    uint64_t sceneryRevision; // exact output generation; Metal retains its usual upload path
    const Portrait *portrait;
    const DebrisDraw *portraitDraws;
    size_t portraitCount;
    float lights[100];
    bool captureMouse;
} Packet;
_Static_assert(sizeof(Packet)==1048 && offsetof(Packet,captureMouse)==1040 && offsetof(Packet,lights)==640 && offsetof(Packet,thumbnails)==568 && offsetof(Packet,sceneryRevision)==608 && offsetof(Packet,portrait)==616,"HUD packet mismatch");
_Static_assert(sizeof(Input)==1852 && offsetof(Input,mouseDx)==1840 && offsetof(Input,mouseDy)==1844 && offsetof(Input,mouseCaptured)==1848,"Relative mouse layout mismatch");
_Static_assert(offsetof(Input,textEdits)==1584 && offsetof(Input,addressEdits)==1568 && offsetof(Input,keys)==30 && offsetof(Input,focusLost)==542 && offsetof(Input,pilotPath)==544 && offsetof(Packet,albedo)==544 && offsetof(Packet,effects)==528 && offsetof(Packet,trees)==496 && offsetof(Packet,flex)==480 && offsetof(Packet,terrain)==464 && offsetof(Packet,model)==400, "Rust bridge layout mismatch");
_Static_assert(offsetof(Packet,debris)==448 && sizeof(DebrisDraw)==64 && offsetof(DebrisDraw,pose)==8 && offsetof(DebrisDraw,flexStart)==56, "Debris layout mismatch");
typedef bool (*Callback)(void*,Input const*,Packet*,const float*);
