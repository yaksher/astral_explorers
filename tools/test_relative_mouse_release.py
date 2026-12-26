#!/usr/bin/env python3
"""Source-link the SDL desktop window's pointer-mode transition to a neutral mock.

No SDL, GPU, game callback, or simulation is required. --source can point to an
older host.c to reproduce the prior failure policy with the same oracle.
"""
import argparse
from pathlib import Path
import re
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]

MOCK = r'''
#include <assert.h>
#include <stdbool.h>
#include <stdio.h>
typedef struct {
    bool relative, refuse_enable, refuse_disable;
    unsigned enables, disables, flushes;
    float dx, dy;
} SDL_Window;
static bool SDL_GetWindowRelativeMouseMode(SDL_Window *w) { return w->relative; }
static bool SDL_SetWindowRelativeMouseMode(SDL_Window *w, bool want) {
    // SDL documents false as a failure; the active flag is unchanged.
    if(want) { ++w->enables; if(w->refuse_enable)return false; }
    else { ++w->disables; if(w->refuse_disable)return false; }
    w->relative=want;return true;
}
static const char *SDL_GetError(void) { return "mock backend refused mode transition"; }
static void SDL_GetRelativeMouseState(float *x,float *y) {
    // Window-scoped test, main-thread only.
    extern SDL_Window *active_window;
    ++active_window->flushes;
    if(x)*x=active_window->dx;
    if(y)*y=active_window->dy;
    active_window->dx=active_window->dy=0;
}
SDL_Window *active_window;
'''
TEST = r'''
static bool step(SDL_Window *w,bool want,bool *failed) {
    active_window=w;
#ifdef LEGACY_VOID
    relative_mouse(w,want,failed);
    // The old window loop unconditionally proceeded after the void call.
    return true;
#else
    return relative_mouse(w,want,failed);
#endif
}
int main(void) {
    SDL_Window w={0};bool failed=false;
    // No repeated transitions or drain in a stable mode.
    assert(step(&w,false,&failed)&&w.flushes==0);
    w.dx=9;w.dy=-4;
    assert(step(&w,true,&failed)&&w.relative&&w.enables==1&&w.flushes==1);
    assert(w.dx==0&&w.dy==0);
    w.dx=5;w.dy=6;
    assert(step(&w,true,&failed)&&w.flushes==1&&w.dx==5&&w.dy==6);
    assert(step(&w,false,&failed)&&!w.relative&&w.disables==1&&w.flushes==2);
    assert(w.dx==0&&w.dy==0);
    // A refused enable remains normal pointer mode, bounded retry only
    // after the next explicit request epoch.
    w.refuse_enable=true;w.dx=8;
    assert(step(&w,true,&failed)&&failed&&!w.relative&&w.dx==0);
    unsigned attempts=w.enables;
    assert(step(&w,true,&failed)&&w.enables==attempts&&!w.relative);
    assert(step(&w,false,&failed)&&!failed);
    w.refuse_enable=false;
    assert(step(&w,true,&failed)&&w.relative);
    // The actual prior bug: disabling can fail while the SDL window flag
    // remains relative. Continuing would expose capture after the release
    // request. The neutral window loop must terminate instead.
    w.refuse_disable=true;w.dx=77;w.dy=-11;
    bool can_continue=step(&w,false,&failed);
    if(can_continue || !w.relative || w.dx!=0 || w.dy!=0) {
        fprintf(stderr,"FAIL: release refusal continued=%d backend_relative=%d residual=(%g,%g)\n",
            can_continue,w.relative,w.dx,w.dy);
        return 1;
    }
    // Teardown gets one retry, irrespective of the earlier failure.
    w.refuse_disable=false;
    assert(step(&w,false,&failed)&&!w.relative);
    // Persistent release refusal remains a failure, never reports success.
    assert(step(&w,true,&failed));
    w.refuse_disable=true;
    assert(!step(&w,false,&failed));
    assert(!step(&w,false,&failed)&&w.relative);
    // A recreated neutral window starts with no relative mode or failure.
    SDL_Window next={0};bool next_failed=false;
    assert(step(&next,false,&next_failed)&&!next.relative&&!next_failed);
    puts("relative-pointer transitions, refusal, stale-delta drain and bounded cleanup passed");
}
'''

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--source",type=Path,default=ROOT/"native/vulkan/host.c")
    args=p.parse_args()
    source=args.source.read_text()
    match=re.search(r"static (void|bool) relative_mouse\(SDL_Window \*window,bool want,bool \*failed\)\{.*?\n\}",source,re.S)
    if match is None:
        raise SystemExit("production relative_mouse function not found")
    with tempfile.TemporaryDirectory() as td:
        c=Path(td)/"relative_mouse.c";exe=Path(td)/"relative_mouse"
        c.write_text(MOCK+("\n#define LEGACY_VOID\n" if match[1]=="void" else "")+match[0]+TEST)
        subprocess.run(["cc","-std=c11","-Wall","-Wextra","-Werror",str(c),"-o",str(exe)],check=True)
        return subprocess.run([str(exe)]).returncode

if __name__=="__main__":
    raise SystemExit(main())
