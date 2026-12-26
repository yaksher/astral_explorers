// Optional identification of the runtime that actually opened this device.
// Logging must leave stdout available for the raw BGRA readback.
#pragma once
#if defined(__APPLE__) || defined(_GNU_SOURCE)
#include <dlfcn.h>
#endif

static void report_field(const char *key,const char *value){
    fprintf(stderr,"Vulkan %s: ",key);
    // Driver information can be multiline. Keep each field on its own line.
    if(!value||!*value)value="unavailable";
    for(const unsigned char *s=(const unsigned char *)value;*s;s++)
        fputc(*s<32||*s==127?' ':*s,stderr);
    fputc('\n',stderr);
}

static void report_device(SDL_GPUDevice *device,SDL_Window *window,const char *samples){
    const int version=SDL_GetVersion();
    fprintf(stderr,"Vulkan SDL headers: %d\nVulkan SDL runtime: %d\n",SDL_VERSION,version);
    // SDL_GetGPUDeviceProperties arrived in 3.4. Keep older SDL builds
    // and shared libraries usable, including with the report disabled.
    typedef SDL_PropertiesID (SDLCALL *GetProperties)(SDL_GPUDevice *);
    GetProperties properties=NULL;
#ifdef _WIN32
    HMODULE library=GetModuleHandleW(L"SDL3.dll");
    wchar_t path[1024];
    DWORD len=library?GetModuleFileNameW(library,path,SDL_arraysize(path)):0;
    char *name=len&&len<SDL_arraysize(path)?SDL_iconv_wchar_utf8(path):NULL;
    report_field("SDL library",name);
    SDL_free(name);
    if(library)properties=(GetProperties)(void(*)(void))GetProcAddress(library,"SDL_GetGPUDeviceProperties");
#elif defined(__APPLE__) || defined(_GNU_SOURCE)
    Dl_info info;
    void *symbol=dlsym(RTLD_DEFAULT,"SDL_GetVersion");
    report_field("SDL library",symbol&&dladdr(symbol,&info)?info.dli_fname:NULL);
    properties=(GetProperties)dlsym(RTLD_DEFAULT,"SDL_GetGPUDeviceProperties");
#else
    report_field("SDL library",NULL);
#endif
    SDL_PropertiesID id=properties&&version>=SDL_VERSIONNUM(3,4,0)?properties(device):0;
    report_field("device",id?SDL_GetStringProperty(id,"SDL.gpu.device.name",NULL):NULL);
    report_field("driver name",id?SDL_GetStringProperty(id,"SDL.gpu.device.driver_name",NULL):NULL);
    report_field("driver version",id?SDL_GetStringProperty(id,"SDL.gpu.device.driver_version",NULL):NULL);
    report_field("driver info",id?SDL_GetStringProperty(id,"SDL.gpu.device.driver_info",NULL):NULL);
    report_field("video",SDL_GetCurrentVideoDriver());
    report_field("requested MSAA",samples?samples:"auto");
    if(!window)return;
    SDL_DisplayID display=SDL_GetDisplayForWindow(window);
    report_field("display",display?SDL_GetDisplayName(display):NULL);
    const SDL_DisplayMode *mode=display?SDL_GetCurrentDisplayMode(display):NULL;
    if(mode)fprintf(stderr,"Vulkan display mode: %dx%d density %.3f refresh %.3f Hz\n",
                    mode->w,mode->h,mode->pixel_density,mode->refresh_rate);
    else report_field("display mode",NULL);
}
