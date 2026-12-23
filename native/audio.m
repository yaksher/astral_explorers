// Output only. AudioToolbox converts the mixer rate to the current device.
#import <AudioToolbox/AudioToolbox.h>

typedef void (*FillAudio)(void *state, float (*stereo)[2], size_t frames);

AudioQueueRef kl_audio_open(void *state, FillAudio fill, double rate) {
    enum { Frames = 256, Bytes = Frames * 2 * sizeof(float) };
    AudioStreamBasicDescription format = {
        .mSampleRate = rate, .mFormatID = kAudioFormatLinearPCM,
        .mFormatFlags = kAudioFormatFlagsNativeFloatPacked,
        .mBytesPerPacket = 8, .mFramesPerPacket = 1,
        .mBytesPerFrame = 8, .mChannelsPerFrame = 2, .mBitsPerChannel = 32
    };
    // Serial even when callbacks run on different threads. Only this block
    // borrows the mixer from open until synchronous disposal on the device thread.
    dispatch_queue_t serial = dispatch_queue_create("astral.audio", DISPATCH_QUEUE_SERIAL);
    AudioQueueRef queue;
    if (AudioQueueNewOutputWithDispatchQueue(&queue, &format, 0, serial,
            ^(AudioQueueRef q, AudioQueueBufferRef buffer) {
                fill(state, buffer->mAudioData, Frames);
                buffer->mAudioDataByteSize = Bytes;
                AudioQueueEnqueueBuffer(q, buffer, 0, NULL);
            })) return NULL;
    for (int i = 0; i < 3; ++i) {
        AudioQueueBufferRef buffer;
        if (AudioQueueAllocateBuffer(queue, Bytes, &buffer)) goto fail;
        memset(buffer->mAudioData, 0, Bytes);
        buffer->mAudioDataByteSize = Bytes;
        if (AudioQueueEnqueueBuffer(queue, buffer, 0, NULL)) goto fail;
    }
    if (!AudioQueueStart(queue, NULL)) return queue;
fail:
    AudioQueueDispose(queue, true);
    return NULL;
}

void kl_audio_close(AudioQueueRef queue) {
    AudioQueueDispose(queue, true);
}
