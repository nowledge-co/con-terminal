package co.nowledge.terminal.mobile;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Context;
import android.os.Bundle;
import org.json.JSONObject;
import java.io.*;
import java.security.MessageDigest;
import java.util.Locale;

/** Runs against a second APK built with the same development key and a higher versionCode. */
public final class UpdateProbe extends Instrumentation {
    @Override public void onCreate(Bundle args) { super.onCreate(args); start(); }
    @Override public void onStart() {
        Bundle report = new Bundle();
        try {
            Context context = getTargetContext();
            File file = new File(context.getCacheDir(), "candidate.apk");
            MessageDigest digest = MessageDigest.getInstance("SHA-256");
            try (InputStream in = new FileInputStream(file)) {
                byte[] buf = new byte[16384];
                int n;
                while ((n = in.read(buf)) != -1) digest.update(buf, 0, n);
            }
            StringBuilder hex = new StringBuilder();
            for (byte b : digest.digest()) hex.append(String.format(Locale.ROOT, "%02x", b & 255));
            JSONObject meta = new JSONObject().put("versionName","0.1.0").put("versionCode",2)
                .put("size",file.length()).put("sha256",hex.toString()).put("notes","Fixture");
            try (InputStream in = new FileInputStream(file)) {
                if (!"content".equals(Updates.stage(context,new Updates.Release(meta),in).getScheme())) throw new AssertionError();
            }
            reject(context,file,new JSONObject(meta.toString()).put("versionCode",1));
            reject(context,file,new JSONObject(meta.toString()).put("sha256",String.format("%064d",0)));
            reject(context,file,new JSONObject(meta.toString()).put("size",file.length()-1));
            report.putString("stream","Verified signed upgrade, rejected wrong version, digest and length.");
            finish(Activity.RESULT_OK,report);
        } catch (Throwable error) {
            report.putString("stream",error.toString()); finish(Activity.RESULT_CANCELED,report);
        }
    }
    private static void reject(Context c, File apk, JSONObject meta) throws Exception {
        try (InputStream in = new FileInputStream(apk)) {
            Updates.stage(c,new Updates.Release(meta),in);
        } catch (IOException expected) { return; }
        throw new AssertionError("Expected verification failure");
    }
}
