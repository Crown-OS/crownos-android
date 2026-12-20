package org.crownos.agent.system;

import android.content.IntentSender;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
import android.os.ParcelFileDescriptor;
import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;
import android.system.StructStat;

import java.io.FileDescriptor;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

import org.crownos.agent.platform.Hidden;
import org.crownos.agent.platform.HiddenApiException;
import org.crownos.agent.platform.Services;
import org.crownos.agent.util.AgentLog;

/**
 * Installs one APK from the inbox through a PackageInstaller session. The file is opened with
 * O_NOFOLLOW and must be a regular file, so a symlink planted in the user-owned inbox can never make
 * root install something else. The inbox file is removed afterwards either way.
 */
public final class PackageInstall {
    private static final String SESSION_FILE = "base.apk";
    private static final long COMMIT_WAIT_MINUTES = 10;

    private PackageInstall() {
    }

    public static InstallOutcome install(String path) {
        FileDescriptor apk;
        try {
            apk = Os.open(path, OsConstants.O_RDONLY | OsConstants.O_NOFOLLOW, 0);
        } catch (ErrnoException e) {
            return InstallOutcome.failed("cannot open " + path + ": " + e.getMessage());
        }
        try {
            StructStat status = Os.fstat(apk);
            if (!OsConstants.S_ISREG(status.st_mode)) {
                return InstallOutcome.failed(path + " is not a regular file");
            }
            return commit(apk, status.st_size);
        } catch (ErrnoException e) {
            return InstallOutcome.failed("cannot read " + path + ": " + e.getMessage());
        } finally {
            closeQuietly(apk);
            removeQuietly(path);
        }
    }

    private static InstallOutcome commit(FileDescriptor apk, long size) {
        Object installer;
        int sessionId;
        try {
            installer = Hidden.call(Services.packageManager(), "getPackageInstaller", Hidden.NO_TYPES);
            PackageInstaller.SessionParams params =
                    new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
            params.setSize(size);
            Hidden.addFlag(params, "installFlags", PackageManager.class, "INSTALL_REPLACE_EXISTING");
            sessionId = (Integer) Hidden.call(installer, "createSession",
                    Hidden.types(PackageInstaller.SessionParams.class, String.class, String.class, int.class),
                    params, Services.SHELL_PACKAGE, null, Services.USER_SYSTEM);
        } catch (HiddenApiException e) {
            return InstallOutcome.failed("cannot create an install session: " + e.getMessage());
        }
        try (PackageInstaller.Session session = openSession(installer, sessionId)) {
            copy(session, apk, size);
            InstallStatusReceiver receiver = new InstallStatusReceiver();
            IntentSender statusSender = (IntentSender) Hidden.construct(IntentSender.class,
                    Hidden.types("android.content.IIntentSender"), receiver);
            session.commit(statusSender);
            return receiver.await(COMMIT_WAIT_MINUTES);
        } catch (IOException | RuntimeException | LinkageError e) {
            abandon(installer, sessionId);
            return InstallOutcome.failed("install session failed: " + e);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            abandon(installer, sessionId);
            return InstallOutcome.failed("interrupted");
        }
    }

    private static PackageInstaller.Session openSession(Object installer, int sessionId) {
        Object remote = Hidden.call(installer, "openSession", Hidden.types(int.class), sessionId);
        return (PackageInstaller.Session) Hidden.construct(PackageInstaller.Session.class,
                Hidden.types("android.content.pm.IPackageInstallerSession"), remote);
    }

    /** Android can return a FileBridge socket. The session stream writes its frame headers. */
    private static void copy(PackageInstaller.Session session, FileDescriptor apk, long size) throws IOException {
        try (InputStream input = new ParcelFileDescriptor.AutoCloseInputStream(ParcelFileDescriptor.dup(apk));
                OutputStream output = session.openWrite(SESSION_FILE, 0L, size)) {
            byte[] buffer = new byte[65536];
            long remaining = size;
            while (remaining > 0) {
                int count = input.read(buffer, 0, (int) Math.min(buffer.length, remaining));
                if (count < 0) {
                    throw new IOException("the APK shrank while it was copied");
                }
                output.write(buffer, 0, count);
                remaining -= count;
            }
            session.fsync(output);
        }
    }

    private static void abandon(Object installer, int sessionId) {
        try {
            Hidden.call(installer, "abandonSession", Hidden.types(int.class), sessionId);
        } catch (HiddenApiException e) {
            AgentLog.warn("cannot abandon install session " + sessionId + ": " + e.getMessage());
        }
    }

    private static void closeQuietly(FileDescriptor descriptor) {
        try {
            Os.close(descriptor);
        } catch (ErrnoException e) {
            AgentLog.warn("cannot close an inbox file: " + e.getMessage());
        }
    }

    private static void removeQuietly(String path) {
        try {
            Os.remove(path);
        } catch (ErrnoException e) {
            AgentLog.warn("cannot remove " + path + ": " + e.getMessage());
        }
    }
}
