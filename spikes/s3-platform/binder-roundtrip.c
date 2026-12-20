// SPDX-License-Identifier: MIT OR Apache-2.0
// Run in a private binderfs mount. A fresh device has no Android service manager.
#include <err.h>
#include <fcntl.h>
#include <linux/android/binderfs.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <unistd.h>

static const size_t map_size = 1024 * 1024;
static const size_t sizes[] = {4096, 512 * 1024, 1024 * 1024 - 8192, 1024 * 1024};
static uint8_t payload[1024 * 1024];

static int endpoint(const char *name) {
    int fd = open(name, O_RDWR | O_CLOEXEC);
    if (fd < 0)
        err(1, "open %s", name);
    struct binder_version version = {0};
    if (ioctl(fd, BINDER_VERSION, &version))
        err(1, "BINDER_VERSION");
    if (version.protocol_version != BINDER_CURRENT_PROTOCOL_VERSION)
        errx(1, "unexpected version %d", version.protocol_version);
    if (mmap(NULL, map_size, PROT_READ, MAP_PRIVATE, fd, 0) == MAP_FAILED)
        err(1, "mmap");
    return fd;
}

static void send_command(int fd, uint32_t command, const void *data) {
    uint8_t request[sizeof(command) + sizeof(struct binder_transaction_data)];
    memcpy(request, &command, sizeof(command));
    if (_IOC_SIZE(command))
        memcpy(request + sizeof(command), data, _IOC_SIZE(command));
    struct binder_write_read io = {
        .write_size = sizeof(command) + _IOC_SIZE(command),
        .write_buffer = (uintptr_t)request,
    };
    if (ioctl(fd, BINDER_WRITE_READ, &io))
        err(1, "send %#x", command);
    if (io.write_consumed != io.write_size)
        errx(1, "short write");
}

static struct binder_transaction_data receive(int fd, uint32_t expected) {
    for (;;) {
        uint8_t reply[512];
        struct binder_write_read io = {.read_size = sizeof(reply), .read_buffer = (uintptr_t)reply};
        if (ioctl(fd, BINDER_WRITE_READ, &io))
            err(1, "receive");
        for (size_t offset = 0; offset < io.read_consumed;) {
            uint32_t command;
            memcpy(&command, reply + offset, sizeof(command));
            offset += sizeof(command);
            if (command == BR_NOOP || command == BR_TRANSACTION_COMPLETE)
                continue;
            if (command != expected)
                errx(1, "expected %#x, got %#x", expected, command);
            struct binder_transaction_data data;
            memcpy(&data, reply + offset, sizeof(data));
            return data;
        }
    }
}

static void test_device(int control, const char *name) {
    struct binderfs_device device = {0};
    snprintf(device.name, sizeof(device.name), "%s", name);
    if (ioctl(control, BINDER_CTL_ADD, &device))
        err(1, "add %s", name);
    int server = endpoint(name);
    int unused = 0;
    if (ioctl(server, BINDER_SET_CONTEXT_MGR, &unused))
        err(1, "context manager");
    send_command(server, BC_ENTER_LOOPER, NULL);
    pid_t client_pid = fork();
    if (client_pid < 0)
        err(1, "fork");
    int fd = server;
    if (!client_pid) {
        close(server);
        fd = endpoint(name);
    }
    for (size_t index = 0; index < sizeof(sizes) / sizeof(*sizes); ++index) {
        size_t size = sizes[index];
        struct binder_transaction_data request = {.data_size = size,
                                                  .data.ptr.buffer = (uintptr_t)payload};
        if (!client_pid)
            send_command(fd, BC_TRANSACTION, &request);
        struct binder_transaction_data data = receive(fd, client_pid ? BR_TRANSACTION : BR_REPLY);
        if (data.data_size != size ||
            memcmp((void *)(uintptr_t)data.data.ptr.buffer, payload, size))
            errx(1, "%s: %zu-byte transfer mismatch", name, size);
        if (client_pid)
            send_command(fd, BC_REPLY, &data);
        send_command(fd, BC_FREE_BUFFER, &data.data.ptr.buffer);
        if (client_pid)
            printf("%s: %zu bytes each way\n", name, size);
    }
    if (!client_pid)
        _exit(0);
    int status;
    if (waitpid(client_pid, &status, 0) < 0 || status != 0)
        errx(1, "client failed");
    close(server);
}

int main(void) {
    int control = open("binder-control", O_RDONLY | O_CLOEXEC);
    if (control < 0)
        err(1, "open binder-control");
    for (size_t i = 0; i < sizeof(payload); ++i)
        payload[i] = (uint8_t)(i * 7 + i / 1024);
    test_device(control, "binder");
    test_device(control, "hwbinder");
    test_device(control, "vndbinder");
    return 0;
}
