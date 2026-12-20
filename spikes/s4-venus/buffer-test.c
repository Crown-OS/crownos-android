// SPDX-License-Identifier: MIT OR Apache-2.0
// Run in Android. A pbuffer provides the context. The draw target is a gralloc buffer.
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GLES2/gl2.h>
#include <GLES2/gl2ext.h>
#include <android/hardware_buffer.h>
#include <err.h>
#include <poll.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

#define REQUIRE(expr)                                                                              \
    do {                                                                                           \
        if (!(expr))                                                                               \
            errx(1, "failed: %s", #expr);                                                          \
    } while (0)
#define LOAD(type, name)                                                                           \
    type name = (type)eglGetProcAddress(#name);                                                    \
    REQUIRE(name)
enum { SIDE = 64 };

static void check_fence(EGLDisplay display) {
    LOAD(PFNEGLCREATESYNCKHRPROC, eglCreateSyncKHR);
    LOAD(PFNEGLDUPNATIVEFENCEFDANDROIDPROC, eglDupNativeFenceFDANDROID);
    LOAD(PFNEGLDESTROYSYNCKHRPROC, eglDestroySyncKHR);
    EGLSyncKHR fence = eglCreateSyncKHR(display, EGL_SYNC_NATIVE_FENCE_ANDROID, NULL);
    REQUIRE(fence != EGL_NO_SYNC_KHR);
    glFlush();
    struct pollfd wait = {.fd = eglDupNativeFenceFDANDROID(display, fence), .events = POLLIN};
    REQUIRE(wait.fd >= 0);
    REQUIRE(eglDestroySyncKHR(display, fence));
    REQUIRE(poll(&wait, 1, 3000) == 1 && wait.revents == POLLIN);
    close(wait.fd);
    puts("Native fence signaled");
}

static void check_pixels(EGLDisplay display, int software) {
    glClearColor(0, 1, 0, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    glEnable(GL_SCISSOR_TEST);
    glScissor(0, 0, SIDE / 2, SIDE);
    glClearColor(1, 0, 0, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    if (!software)
        check_fence(display);
    GLubyte pixels[SIDE][SIDE][4];
    glReadPixels(0, 0, SIDE, SIDE, GL_RGBA, GL_UNSIGNED_BYTE, pixels);
    REQUIRE(glGetError() == GL_NO_ERROR);
    const GLubyte red[] = {255, 0, 0, 255}, green[] = {0, 255, 0, 255};
    for (size_t y = 0; y < SIDE; ++y) {
        for (size_t x = 0; x < SIDE; ++x) {
            if (memcmp(pixels[y][x], x < SIDE / 2 ? red : green, 4))
                errx(1, "unexpected pixel at (%zu, %zu)", x, y);
        }
    }
    printf("%d pixels verified\n", SIDE * SIDE);
}

static void check_buffer(EGLDisplay display, int software) {
    LOAD(PFNEGLGETNATIVECLIENTBUFFERANDROIDPROC, eglGetNativeClientBufferANDROID);
    LOAD(PFNEGLCREATEIMAGEKHRPROC, eglCreateImageKHR);
    LOAD(PFNEGLDESTROYIMAGEKHRPROC, eglDestroyImageKHR);
    LOAD(PFNGLEGLIMAGETARGETRENDERBUFFERSTORAGEOESPROC, glEGLImageTargetRenderbufferStorageOES);
    const AHardwareBuffer_Desc description = {
        .width = SIDE,
        .height = SIDE,
        .layers = 1,
        .format = AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM,
        .usage = AHARDWAREBUFFER_USAGE_GPU_COLOR_OUTPUT | AHARDWAREBUFFER_USAGE_GPU_SAMPLED_IMAGE,
    };
    AHardwareBuffer *buffer;
    REQUIRE(AHardwareBuffer_allocate(&description, &buffer) == 0);
    EGLClientBuffer client = eglGetNativeClientBufferANDROID(buffer);
    REQUIRE(client);
    EGLImageKHR image =
        eglCreateImageKHR(display, EGL_NO_CONTEXT, EGL_NATIVE_BUFFER_ANDROID, client, NULL);
    REQUIRE(image != EGL_NO_IMAGE_KHR);
    GLuint color, frame;
    glGenFramebuffers(1, &frame);
    glBindFramebuffer(GL_FRAMEBUFFER, frame);
    glGenRenderbuffers(1, &color);
    glBindRenderbuffer(GL_RENDERBUFFER, color);
    glEGLImageTargetRenderbufferStorageOES(GL_RENDERBUFFER, image);
    glFramebufferRenderbuffer(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_RENDERBUFFER, color);
    REQUIRE(glCheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE);
    check_pixels(display, software);
    glDeleteFramebuffers(1, &frame);
    glDeleteRenderbuffers(1, &color);
    REQUIRE(eglDestroyImageKHR(display, image));
    AHardwareBuffer_release(buffer);
}

int main(int argc, char **argv) {
    int software = argc == 2 && !strcmp(argv[1], "--software");
    if (argc != 1 && !software)
        errx(1, "usage: buffer-test [--software]");
    EGLDisplay display = eglGetDisplay(EGL_DEFAULT_DISPLAY);
    REQUIRE(display != EGL_NO_DISPLAY);
    REQUIRE(eglInitialize(display, NULL, NULL));
    const EGLint attributes[] = {EGL_SURFACE_TYPE, EGL_PBUFFER_BIT, EGL_RENDERABLE_TYPE,
                                 EGL_OPENGL_ES2_BIT, EGL_NONE};
    EGLConfig config;
    EGLint count;
    REQUIRE(eglChooseConfig(display, attributes, &config, 1, &count) && count == 1);
    const EGLint size[] = {EGL_WIDTH, 1, EGL_HEIGHT, 1, EGL_NONE};
    EGLSurface surface = eglCreatePbufferSurface(display, config, size);
    REQUIRE(surface != EGL_NO_SURFACE);
    const EGLint version[] = {EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE};
    EGLContext context = eglCreateContext(display, config, EGL_NO_CONTEXT, version);
    REQUIRE(context != EGL_NO_CONTEXT);
    REQUIRE(eglMakeCurrent(display, surface, surface, context));
    const char *renderer = (const char *)glGetString(GL_RENDERER);
    REQUIRE(renderer);
    printf("Renderer: %s\n", renderer);
    REQUIRE(strstr(renderer, "ANGLE"));
    if (software)
        REQUIRE(strstr(renderer, "SwiftShader"));
    else
        REQUIRE(strstr(renderer, "Venus") && strstr(renderer, "NVIDIA"));
    check_buffer(display, software);
    REQUIRE(eglMakeCurrent(display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT));
    REQUIRE(eglDestroyContext(display, context));
    REQUIRE(eglDestroySurface(display, surface));
    REQUIRE(eglTerminate(display));
    return 0;
}
