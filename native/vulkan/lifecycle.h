// Opt-in physical-window check. Drive the production loop only after a
// successful submission, then observe SDL's real events before continuing.
#pragma once
typedef struct {
    SDL_WindowID id;
    Uint64 started;
    int width,height,adjusted;
    Uint32 pw,ph;
    bool require_focus,resized,minimized,lost,paused,restoring,restored,gained;
} WindowCheck;

static void check_event(WindowCheck *c,const SDL_Event *e,unsigned long frames){
    if(e->type<SDL_EVENT_WINDOW_FIRST||e->type>SDL_EVENT_WINDOW_LAST||e->window.windowID!=c->id)return;
    if((frames==1||frames==2)&&e->type==SDL_EVENT_WINDOW_RESIZED)
        c->resized=e->window.data1==(frames==1?c->adjusted:c->width)&&e->window.data2==c->height;
    if(frames!=3)return;
    if(!c->restoring){
        if(e->type==SDL_EVENT_WINDOW_MINIMIZED)c->minimized=true;
        if(e->type==SDL_EVENT_WINDOW_FOCUS_LOST)c->lost=true;
    }else{
        if(e->type==SDL_EVENT_WINDOW_RESTORED)c->restored=true;
        if(e->type==SDL_EVENT_WINDOW_FOCUS_GAINED)c->gained=true;
    }
}

static bool check_ready(WindowCheck *c,SDL_Window *window,unsigned long frames,int w,int h,bool *ready){
    SDL_WindowFlags flags=SDL_GetWindowFlags(window);
    const bool focused=(flags&SDL_WINDOW_INPUT_FOCUS)!=0;
    const bool minimized=(flags&SDL_WINDOW_MINIMIZED)!=0;
    if(SDL_GetTicks()-c->started>45000){
        fprintf(stderr,"Vulkan lifecycle timeout after %lu submissions: %dx%d focus=%d resize=%d minimize=%d lost=%d pause=%d restore=%d gained=%d\n",
                frames,w,h,focused,c->resized,c->minimized,c->lost,c->paused,c->restored,c->gained);
        return false;
    }
    // Some window managers only grant focus once an image is visible.
    // Require it before minimizing, then again after restoration.
    *ready=!minimized&&(!c->require_focus||frames<2||focused);
    if(frames==1||frames==2)*ready=*ready&&c->resized&&w==(frames==1?c->adjusted:c->width)&&h==c->height;
    if(frames==3){
        if(!c->restoring&&minimized&&c->minimized&&(!c->require_focus||(c->lost&&!focused))){
            if(!c->paused)c->paused=true;
            else{
                c->restoring=true;
                fprintf(stderr,"Vulkan lifecycle: minimized and suspended, focus lost=%d\n",c->lost);
                if(!SDL_RestoreWindow(window)||!SDL_SyncWindow(window)||
                   (c->require_focus&&!SDL_RaiseWindow(window)))
                    return fail("restore window");
            }
        }
        *ready=*ready&&c->restored&&(!c->require_focus||c->gained)&&w==c->width&&h==c->height;
    }
    return true;
}

static bool check_submit(WindowCheck *c,SDL_Window *window,unsigned long frames,int w,int h,Uint32 pw,Uint32 ph){
    int width,height;
    if(!SDL_GetWindowSizeInPixels(window,&width,&height)||width!=(int)pw||height!=(int)ph||
       (frames==1&&pw==c->pw)||(frames>=2&&(pw!=c->pw||ph!=c->ph))){
        fprintf(stderr,"Vulkan lifecycle: wrong swapchain size at frame %lu (%ux%u)\n",frames+1,pw,ph);
        return false;
    }
    fprintf(stderr,"Vulkan lifecycle: submit %lu at %dx%d points, %ux%u pixels\n",frames+1,w,h,pw,ph);
    c->resized=false;
    if(frames==0){
        c->width=w;c->height=h;c->pw=pw;c->ph=ph;
        c->adjusted=w>=1130?w-80:w+80;
    }
    if(frames<2){
        if(!SDL_SetWindowSize(window,frames==0?c->adjusted:c->width,c->height)||!SDL_SyncWindow(window))
            return fail("resize window");
        if(frames==1&&c->require_focus&&!(SDL_GetWindowFlags(window)&SDL_WINDOW_INPUT_FOCUS)){
            if(!SDL_RaiseWindow(window))return fail("focus resized window");
            fprintf(stderr,"Vulkan lifecycle: waiting for keyboard focus in the test window\n");
        }
    }else if(frames==2){
        if(!SDL_MinimizeWindow(window)||!SDL_SyncWindow(window))return fail("minimize window");
    }else fprintf(stderr,"Vulkan lifecycle: restored and submitted, focus gained=%d, focus check=%s\n",
                  c->gained,c->require_focus?"passed":"not requested");
    return true;
}
