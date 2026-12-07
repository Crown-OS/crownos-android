package org.crownos.agent.system;

import org.crownos.agent.platform.SystemProps;

/**
 * The desktop user running the Waydroid session. Waydroid writes its ids into {@code waydroid.host.uid}
 * and {@code waydroid.host.gid} (tools/helpers/images.py {@code make_prop}); the vendor patch
 * "init: Define host user" reads the same property for the init user name {@code host}. The
 * container maps no uids, so a host process connects with exactly this uid.
 */
public final class HostUser {
    /** Init's default for {@code host} when the property is missing. */
    private static final int INIT_DEFAULT_UID = 1000;

    public final int uid;
    public final int gid;

    private HostUser(int uid, int gid) {
        this.uid = uid;
        this.gid = gid;
    }

    public static HostUser fromProperties() {
        int uid = SystemProps.getInt("waydroid.host.uid", INIT_DEFAULT_UID);
        return new HostUser(uid, SystemProps.getInt("waydroid.host.gid", uid));
    }

    public boolean is(int peerUid) {
        return peerUid == uid;
    }
}
