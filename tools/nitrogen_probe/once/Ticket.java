package os.mindcore.nitrogen.once;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.net.Uri;
import android.os.Binder;
import android.os.Bundle;
import android.os.Process;
import android.os.SystemClock;

// Only the ADB shell can arm or consume a short-lived request. The activity can only approve it.
public final class Ticket extends ContentProvider {
    static final String PREVIEW = "preview";
    static final String PADS = "pads";
    static final String MILESTONE = "milestone";
    static final String TIMER = "timer";
    static final String INIT = "init";
    static final String VECTOR = "vector";
    static final class Request {
        final String id;
        final String mode;
        final long until;
        boolean approved;
        Request(String key, String kind, long now) {
            id = key;
            mode = kind;
            until = now + 60000;
        }
    }
    private static Request pending;

    static synchronized Request active() {
        if (pending != null && SystemClock.elapsedRealtime() >= pending.until) pending = null;
        return pending;
    }

    static synchronized boolean approve(Request seen) {
        if (seen == null || active() != seen || seen.approved) return false;
        seen.approved = true;
        return true;
    }

    private static synchronized String exchange(String op, String id) {
        if (id == null || !id.matches("[a-f0-9]{32}")) return "invalid";
        Request r = active();
        if (PREVIEW.equals(op) || PADS.equals(op) || MILESTONE.equals(op) || TIMER.equals(op) || VECTOR.equals(op) || INIT.equals(op)) {
            if (r != null) return "busy";
            pending = new Request(id, op, SystemClock.elapsedRealtime());
            return "armed";
        }
        if (r == null || !id.equals(r.id)) return "absent";
        if ("cancel".equals(op)) {
            pending = null;
            return "cancelled";
        }
        if (!"take".equals(op)) return "invalid";
        if (!r.approved) return "waiting";
        pending = null;
        return r.mode;
    }

    @Override public Bundle call(String op, String id, Bundle extra) {
        if (Binder.getCallingUid() != Process.SHELL_UID) throw new SecurityException();
        Bundle result = new Bundle();
        result.putString("state", exchange(op, id));
        return result;
    }
    @Override public boolean onCreate() { return true; }
    @Override public String getType(Uri uri) { return null; }
    @Override public Cursor query(Uri u, String[] p, String s, String[] a, String o) { return null; }
    @Override public Uri insert(Uri u, ContentValues v) { throw new UnsupportedOperationException(); }
    @Override public int delete(Uri u, String s, String[] a) { throw new UnsupportedOperationException(); }
    @Override public int update(Uri u, ContentValues v, String s, String[] a) { throw new UnsupportedOperationException(); }
}
