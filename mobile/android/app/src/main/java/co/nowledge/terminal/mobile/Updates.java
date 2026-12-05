package co.nowledge.terminal.mobile;

import android.content.Context;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.Signature;
import android.net.Uri;
import androidx.core.content.FileProvider;
import org.json.JSONObject;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.*;

final class Updates {
    private static final String REPO = "nowledge-co/con-terminal";
    private static final String FEED = "https://raw.githubusercontent.com/" + REPO + "/gh-pages/mobile/android.json";
    private static final long MAX_APK = 64 * 1024 * 1024;
    // Independent of desktop betas: a desktop-only release must not hide the latest APK.
    static final class Release {
        final int code;
        final long size;
        final String version, notes, digest, url, metadata;
        Release(JSONObject j) throws Exception {
            metadata = j.toString();
            code = j.getInt("versionCode"); size = j.getLong("size");
            version = j.getString("versionName"); notes = j.getString("notes");
            digest = j.getString("sha256");
            if (code <= 0 || !version.matches("[0-9]+\\.[0-9]+\\.[0-9]+") || size < 1 || size > MAX_APK
                    || !digest.matches("[0-9a-f]{64}")) throw new IOException("Invalid update metadata");
            url = "https://github.com/" + REPO + "/releases/download/android-build-" + code + "/con-mobile.apk";
        }
    }

    static Release check(Context context) throws Exception {
        HttpURLConnection connection = open(FEED, false);
        try (InputStream in = connection.getInputStream(); ByteArrayOutputStream out = new ByteArrayOutputStream()) {
            transfer(in, out, 65536, null);
            Release release = new Release(new JSONObject(new String(out.toByteArray(), StandardCharsets.UTF_8)));
            PackageInfo installed = context.getPackageManager().getPackageInfo(context.getPackageName(), 0);
            return release.code > installed.getLongVersionCode() ? release : null;
        } finally { connection.disconnect(); }
    }

    static Uri download(Context context, Release release) throws Exception {
        HttpURLConnection connection = open(release.url, true);
        try (InputStream in = connection.getInputStream()) {
            return stage(context, release, in);
        } finally { connection.disconnect(); }
    }

    static Uri stage(Context context, Release release, InputStream in) throws Exception {
        File dir = new File(context.getCacheDir(), "app-updates");
        if (!dir.isDirectory() && !dir.mkdirs()) throw new IOException("Update cache unavailable");
        File file = File.createTempFile("candidate-", ".apk", dir);
        boolean verified = false;
        try {
            MessageDigest digest = MessageDigest.getInstance("SHA-256");
            try (OutputStream out = new FileOutputStream(file)) {
                if (transfer(in, out, release.size, digest) != release.size) throw new IOException("Incomplete APK");
            }
            if (!hex(digest.digest()).equals(release.digest)) throw new IOException("Checksum mismatch");
            PackageManager pm = context.getPackageManager();
            PackageInfo current = pm.getPackageInfo(context.getPackageName(), PackageManager.GET_SIGNING_CERTIFICATES);
            PackageInfo next = pm.getPackageArchiveInfo(file.getPath(), PackageManager.GET_SIGNING_CERTIFICATES);
            if (next == null || !current.packageName.equals(next.packageName) || !release.version.equals(next.versionName)
                || next.getLongVersionCode() != release.code || next.getLongVersionCode() <= current.getLongVersionCode()
                || !signers(current).equals(signers(next))) throw new IOException("Incompatible update");
            File dest = new File(dir, "update-" + release.code + ".apk");
            java.nio.file.Files.move(file.toPath(), dest.toPath(), java.nio.file.StandardCopyOption.REPLACE_EXISTING);
            verified = true;
            return FileProvider.getUriForFile(context, context.getPackageName() + ".updates", dest);
        } finally { if (!verified) file.delete(); }
    }

    private static Set<Signature> signers(PackageInfo p) throws IOException {
        if (p.signingInfo == null) throw new IOException("Missing signature");
        Signature[] certs = p.signingInfo.getApkContentsSigners();
        if (certs == null || certs.length == 0) throw new IOException("Missing signer");
        return new HashSet<>(Arrays.asList(certs));
    }
    private static HttpURLConnection open(String address, boolean asset) throws IOException {
        URL url = new URL(address);
        for (int hop = 0; hop < 5; hop++) {
            if (!url.getProtocol().equals("https") || url.getUserInfo() != null || url.getPort() != -1)
                throw new IOException("Invalid update origin");
            if (asset && !(url.getHost().equals("github.com") || url.getHost().equals("release-assets.githubusercontent.com")
                    || url.getHost().equals("objects.githubusercontent.com"))) throw new IOException("Invalid asset origin");
            HttpURLConnection c = (HttpURLConnection)url.openConnection();
            c.setUseCaches(false); c.setInstanceFollowRedirects(false); c.setConnectTimeout(10000); c.setReadTimeout(20000);
            try {
                int status = c.getResponseCode();
                if (status == 200) return c;
                String location = c.getHeaderField("Location");
                if (!asset || status < 300 || status >= 400 || location == null) throw new IOException("Update unavailable");
                url = new URL(url, location);
            } catch (IOException e) { c.disconnect(); throw e; }
            c.disconnect();
        }
        throw new IOException("Too many redirects");
    }
    private static long transfer(InputStream in, OutputStream out, long limit, MessageDigest digest) throws IOException {
        long count = 0;
        byte[] buffer = new byte[16384];
        for (int n; (n = in.read(buffer)) != -1;) {
            if (Thread.currentThread().isInterrupted() || (count += n) > limit) throw new IOException("Download interrupted");
            if (digest != null) digest.update(buffer, 0, n);
            out.write(buffer, 0, n);
        }
        return count;
    }
    private static String hex(byte[] bytes) {
        StringBuilder s = new StringBuilder();
        for (byte b : bytes) s.append(String.format(Locale.ROOT, "%02x", b & 255));
        return s.toString();
    }
}
