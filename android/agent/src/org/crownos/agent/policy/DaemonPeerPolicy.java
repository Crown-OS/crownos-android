package org.crownos.agent.policy;

/**
 * Which peers may drive the agent over {@code agent.sock}. The container maps no uids, so Android's
 * system and radio processes can have the host user's uid. The daemon is the only peer outside the
 * container's pid namespace, and SO_PEERCRED gives pid 0 for a process the reader's pid namespace
 * cannot see. A different mount namespace does not prove the same: zygote gives system_server and each
 * app a mount namespace of its own.
 */
public final class DaemonPeerPolicy {
    /** The pid that SO_PEERCRED gives for a peer outside the reader's pid namespace. */
    public static final int PID_OUTSIDE_THE_CONTAINER = 0;

    private DaemonPeerPolicy() {
    }

    public static boolean admits(int peerUid, int peerPid, int hostUid) {
        return peerUid == hostUid && peerPid == PID_OUTSIDE_THE_CONTAINER;
    }
}
