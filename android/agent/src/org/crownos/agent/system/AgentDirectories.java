package org.crownos.agent.system;

import java.io.IOException;

/**
 * The agent's directories in Android's {@code /data}, which is the host user's Waydroid data
 * directory. {@code crownos} is root:root 0711, the same as setup makes it: the host user, apps and
 * SurfaceFlinger can reach {@code agent.sock} and {@code venus/} in it, but nobody can add or replace a
 * name there. {@code inbox} belongs to the host user, mode 0700. Setup and the render server own
 * {@code venus/}, so the agent never touches it.
 */
public final class AgentDirectories {
    private static final String DATA = "/data";
    private static final String CROWNOS = "crownos";
    private static final String INBOX = "inbox";
    private static final int ROOT_ID = 0;
    private static final int CROWNOS_MODE = 0711;
    private static final int INBOX_MODE = 0700;

    private AgentDirectories() {
    }

    /** Gives {@code crownos} and {@code inbox} their owners and modes, and returns {@code crownos} open. */
    public static DirectoryHandle prepare(HostUser host) throws IOException {
        try (DirectoryHandle data = DirectoryHandle.open(DATA)) {
            DirectoryHandle crownos = data.ownedChild(CROWNOS, ROOT_ID, ROOT_ID, CROWNOS_MODE);
            try {
                crownos.ownedChild(INBOX, host.uid, host.gid, INBOX_MODE).close();
                return crownos;
            } catch (IOException e) {
                crownos.close();
                throw e;
            }
        }
    }

    /** Opens the inbox, but only while {@code crownos} is root's and the inbox is the host user's. */
    public static DirectoryHandle openInbox(HostUser host) throws IOException {
        try (DirectoryHandle data = DirectoryHandle.open(DATA);
                DirectoryHandle crownos = data.child(CROWNOS, ROOT_ID)) {
            return crownos.child(INBOX, host.uid);
        }
    }
}
