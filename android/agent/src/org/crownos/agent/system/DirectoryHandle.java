package org.crownos.agent.system;

import android.os.ParcelFileDescriptor;
import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;

import java.io.FileDescriptor;
import java.io.IOException;

import org.crownos.agent.util.AgentLog;

/**
 * A directory held open by its descriptor. Each name below it resolves through
 * {@code /proc/self/fd/N/<name>} with O_NOFOLLOW, so a user who can rename or replace a directory on
 * the way can never redirect root through a symlink. O_NONBLOCK keeps a planted FIFO from blocking an
 * open, and fstat confirms what was opened.
 */
public final class DirectoryHandle implements AutoCloseable {
    private static final int OPEN_FLAGS =
            OsConstants.O_RDONLY | OsConstants.O_NOFOLLOW | OsConstants.O_NONBLOCK | OsConstants.O_CLOEXEC;

    private final String path;
    private final ParcelFileDescriptor descriptor;

    private DirectoryHandle(String path, ParcelFileDescriptor descriptor) {
        this.path = path;
        this.descriptor = descriptor;
    }

    /** Opens the absolute directory {@code path}. Only its last component is refused as a symlink. */
    public static DirectoryHandle open(String path) throws IOException {
        return openDirectory(path, path);
    }

    /** Opens the existing directory {@code name} and requires that {@code ownerUid} owns it. */
    public DirectoryHandle child(String name, int ownerUid) throws IOException {
        DirectoryHandle child = openDirectory(pathOf(name), shownPath(name));
        try {
            int owner = Os.fstat(child.descriptor.getFileDescriptor()).st_uid;
            if (owner != ownerUid) {
                throw new IOException(child.path + " belongs to uid " + owner + ", not uid " + ownerUid);
            }
            return child;
        } catch (ErrnoException | IOException e) {
            child.close();
            throw asIOException(child.path, e);
        }
    }

    /**
     * Opens or makes the directory {@code name}, then gives it {@code uid}:{@code gid} and {@code mode}
     * through its descriptor. A file, symlink, FIFO or socket found at that name is removed first.
     */
    public DirectoryHandle ownedChild(String name, int uid, int gid, int mode) throws IOException {
        removeUnlessDirectory(name);
        try {
            Os.mkdir(pathOf(name), mode);
        } catch (ErrnoException e) {
            if (e.errno != OsConstants.EEXIST) {
                throw asIOException(shownPath(name), e);
            }
        }
        DirectoryHandle child = openDirectory(pathOf(name), shownPath(name));
        try {
            Os.fchown(child.descriptor.getFileDescriptor(), uid, gid);
            Os.fchmod(child.descriptor.getFileDescriptor(), mode);
            return child;
        } catch (ErrnoException e) {
            child.close();
            throw asIOException(child.path, e);
        }
    }

    /** Opens {@code name} for reading without following a symlink or blocking on a FIFO. */
    public FileDescriptor openFile(String name) throws IOException {
        try {
            return Os.open(pathOf(name), OPEN_FLAGS, 0);
        } catch (ErrnoException e) {
            throw asIOException(shownPath(name), e);
        }
    }

    /** Removes {@code name} from this directory, never from a directory a symlink points to. */
    public void remove(String name) throws IOException {
        try {
            Os.remove(pathOf(name));
        } catch (ErrnoException e) {
            throw asIOException(shownPath(name), e);
        }
    }

    /** The path of {@code name} as the kernel resolves it: through this descriptor, not by name. */
    public String pathOf(String name) {
        return "/proc/self/fd/" + descriptor.getFd() + "/" + name;
    }

    @Override
    public void close() {
        try {
            descriptor.close();
        } catch (IOException e) {
            AgentLog.warn("cannot close " + path + ": " + e.getMessage());
        }
    }

    private void removeUnlessDirectory(String name) throws IOException {
        try {
            if (!OsConstants.S_ISDIR(Os.lstat(pathOf(name)).st_mode)) {
                Os.remove(pathOf(name));
            }
        } catch (ErrnoException e) {
            if (e.errno != OsConstants.ENOENT) {
                throw asIOException(shownPath(name), e);
            }
        }
    }

    private static DirectoryHandle openDirectory(String resolvedPath, String shownPath) throws IOException {
        FileDescriptor opened;
        try {
            opened = Os.open(resolvedPath, OPEN_FLAGS, 0);
        } catch (ErrnoException e) {
            throw asIOException(shownPath, e);
        }
        try {
            if (!OsConstants.S_ISDIR(Os.fstat(opened).st_mode)) {
                throw new IOException(shownPath + " is not a directory");
            }
            return new DirectoryHandle(shownPath, ParcelFileDescriptor.dup(opened));
        } catch (ErrnoException e) {
            throw asIOException(shownPath, e);
        } finally {
            closeQuietly(opened, shownPath);
        }
    }

    private String shownPath(String name) {
        return path + "/" + name;
    }

    private static void closeQuietly(FileDescriptor descriptor, String shownPath) {
        try {
            Os.close(descriptor);
        } catch (ErrnoException e) {
            AgentLog.warn("cannot close " + shownPath + ": " + e.getMessage());
        }
    }

    private static IOException asIOException(String shownPath, Exception cause) {
        if (cause instanceof IOException) {
            return (IOException) cause;
        }
        return new IOException(shownPath + ": " + cause.getMessage(), cause);
    }
}
