#pragma once
#include <stddef.h>
#include <stdint.h>
#include <string.h>

typedef struct {
    float bounds[4];
    uint32_t before;
} Portrait;
_Static_assert(sizeof(Portrait)==20 && offsetof(Portrait,before)==16,"Portrait layout mismatch");

// The character draws are already relative to the inset camera. The
// viewport clips to the well and this light is independent of the world.
static inline void portrait_scene(const Portrait *portrait,float scene[92]){
    memset(scene,0,92*sizeof(float));
    scene[0]=portrait->bounds[2];
    scene[1]=portrait->bounds[3];
    scene[2]=1.f;
    scene[11]=scene[69]=scene[70]=-1.f;
    scene[25]=-1.f;
    scene[26]=scene[30]=1.f;
    scene[32]=.5f*scene[0];
    scene[33]=.5f*scene[1];
    scene[34]=2.42f*scene[1];
    scene[39]=-.51f;
    scene[40]=.56f;
    scene[41]=.65f;
}
