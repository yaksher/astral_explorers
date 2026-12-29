#include "../../../native/vulkan/key_edges.h"
#include <assert.h>

int main(void) {
    for (unsigned i = 0; i < 2; ++i) {
        unsigned deletion = key(i ? SDLK_DELETE : SDLK_BACKSPACE);
        assert(deletion == (i ? 127 : 8));
        Input edges = {0};
        key_edge(&edges, deletion, SDL_KMOD_LCTRL);
        assert(edges.hits[149] && edges.hits[deletion]);
        key_edge(&edges, deletion, SDL_KMOD_NONE);
        assert(!edges.hits[149] && edges.hits[deletion]);
        SDL_Keycode symbol = i ? SDLK_R : SDLK_A;
        unsigned ordinary = i ? 'R' : 'A';
        unsigned shortcut = i ? 142 : 141;
        for (unsigned alt = 0; alt < 2; ++alt) {
            Input input = {0};
            key_edge(&input, key(symbol), alt ? SDL_KMOD_RALT : SDL_KMOD_NONE);
            assert(input.hits[ordinary]);
            assert(input.hits[shortcut] == alt);
            assert(input.textEdits[0] == 0);
            input.keys[138] = alt;
            input.keys[133] = !alt;
            left_press(&input, 1);
            input.keys[138] = !alt;
            input.keys[133] = alt;
            assert(input.pressed && input.hits[135] == alt && input.pressControl == !alt);
        }
    }
}
