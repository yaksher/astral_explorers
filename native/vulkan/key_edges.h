#pragma once
#include <SDL3/SDL_keyboard.h>
#include "bridge.h"

static unsigned key(SDL_Keycode k) {
    switch(k){
        case SDLK_LEFT:return 128;case SDLK_RIGHT:return 129;case SDLK_UP:return 130;case SDLK_DOWN:return 131;
        case SDLK_LSHIFT:case SDLK_RSHIFT:return 132;case SDLK_LCTRL:case SDLK_RCTRL:return 133;
        case SDLK_BACKSPACE:return 8;case SDLK_DELETE:return 127;case SDLK_RETURN:case SDLK_KP_ENTER:return 13;case SDLK_ESCAPE:return 27;
        case SDLK_TAB:return 9;
        case SDLK_KP_PLUS:return '+';case SDLK_KP_MINUS:return '-';
        default:if(k>='a'&&k<='z')k-=32;return k>0&&k<128?(unsigned)k:0;
    }
}

// Snapshot the modifier on the down edge. SDL can deliver its release
// before the next callback sees the completed input packet.
static void key_edge(Input *in, unsigned k, SDL_Keymod mods) {
    in->hits[k] = 1;
    switch (k) {
        case 8: case 127: in->hits[149] = (mods & SDL_KMOD_CTRL) != 0; break;
        case 'A': in->hits[141] = (mods & SDL_KMOD_ALT) != 0; break;
        case 'R': in->hits[142] = (mods & SDL_KMOD_ALT) != 0; break;
        case '.': in->hits[134] = (mods & SDL_KMOD_ALT) != 0; break;
        case 9: in->hits[136] = (mods & SDL_KMOD_SHIFT) != 0; break;
    }
}

// SDL_GetModState can already include a release still in the event queue.
// Use the modifier state reached by the preceding keyboard events.
static void left_press(Input *in, unsigned clicks) {
    in->pressed = true;
    in->hits[137] = clicks == 2;
    in->hits[135] = in->keys[138];
    in->pressControl = in->keys[133] != 0;
}
