// The existing Rust mixer owns all sound synthesis. SDL only presents its
// stereo float frames to the platform's selected output device.
#include <SDL3/SDL.h>
#include <stdlib.h>
typedef void (*FillAudio)(void*,float (*)[2],size_t);
typedef struct {SDL_AudioStream *stream;void *state;FillAudio fill;} Audio;
static void SDLCALL refill(void *userdata,SDL_AudioStream *stream,int additional,int total) {
    (void)total;
    Audio *a=userdata;float stereo[256][2];
    while(additional>0){
        a->fill(a->state,stereo,256);
        if(!SDL_PutAudioStreamData(stream,stereo,sizeof(stereo)))break;
        additional-=(int)sizeof(stereo);
    }
}
void *kl_audio_open(void *state,FillAudio fill,double rate) {
    if(!SDL_InitSubSystem(SDL_INIT_AUDIO))return NULL;
    Audio *a=calloc(1,sizeof(*a));
    if(!a){SDL_QuitSubSystem(SDL_INIT_AUDIO);return NULL;}
    a->state=state;a->fill=fill;
    SDL_AudioSpec spec={.format=SDL_AUDIO_F32,.channels=2,.freq=(int)rate};
    a->stream=SDL_OpenAudioDeviceStream(SDL_AUDIO_DEVICE_DEFAULT_PLAYBACK,&spec,refill,a);
    if(a->stream&&SDL_ResumeAudioStreamDevice(a->stream))return a;
    if(a->stream)SDL_DestroyAudioStream(a->stream);
    free(a);SDL_QuitSubSystem(SDL_INIT_AUDIO);return NULL;
}
void kl_audio_close(void *device) {
    Audio *a=device;if(!a)return;
    SDL_DestroyAudioStream(a->stream);free(a);SDL_QuitSubSystem(SDL_INIT_AUDIO);
}
