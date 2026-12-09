package co.nowledge.terminal.mobile;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Bundle;
import android.provider.Settings;
import android.widget.Toast;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Shares the native update flow across the desktop picker and the terminal. */
abstract class UpdateActivity extends Activity {
    private static final int INSTALL_PERMISSION = 42;
    private static final long CHECK_INTERVAL = 60 * 60_000L;
    private static final long RETRY_INTERVAL = 5 * 60_000L;
    private static final long REMIND_INTERVAL = 6 * CHECK_INTERVAL;

    private final ExecutorService updateWork = Executors.newSingleThreadExecutor();
    private SharedPreferences updatePrefs;
    private boolean resumed, checking, manualCheck, downloading;
    private Runnable foregroundResult;
    private Updates.Release permissionPending;
    private AlertDialog offer;

    protected final boolean hasAppUpdates() {
        return "co.nowledge.terminal.mobile".equals(getPackageName());
    }

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        updatePrefs = getSharedPreferences("desktop", MODE_PRIVATE);
        if (state != null && state.containsKey("pendingRelease")) {
            try { permissionPending = new Updates.Release(new org.json.JSONObject(state.getString("pendingRelease"))); }
            catch (Exception ignored) { permissionPending = null; }
        }
    }

    @Override protected void onResume() {
        super.onResume();
        resumed = true;
        if (foregroundResult != null) {
            Runnable result = foregroundResult;
            foregroundResult = null;
            result.run();
        } else checkForUpdates(false);
    }

    @Override protected void onPause() {
        resumed = false;
        super.onPause();
    }

    private static boolean recent(long when, long interval) {
        long age = System.currentTimeMillis() - when;
        return when > 0 && age >= 0 && age < interval;
    }

    protected final void checkForUpdates(boolean manual) {
        if (!hasAppUpdates() || !resumed || permissionPending != null || offer != null) return;
        if (downloading) {
            if (manual) message("Downloading and verifying update…");
            return;
        }
        if (checking) {
            if (manual && !manualCheck) message("Checking for updates…");
            manualCheck |= manual;
            return;
        }
        if (!manual && (recent(updatePrefs.getLong("checked", 0), CHECK_INTERVAL)
                || recent(updatePrefs.getLong("update_attempt", 0), RETRY_INTERVAL))) return;
        checking = true;
        manualCheck = manual;
        if (manual) message("Checking for updates…");
        updateWork.execute(() -> {
            try {
                Updates.Release release = Updates.check(this);
                whenForeground(() -> {
                    checking = false;
                    updatePrefs.edit().putLong("checked", System.currentTimeMillis()).apply();
                    if (release != null) {
                        boolean snoozed = updatePrefs.getInt("update_snooze_code", 0) == release.code
                                && recent(updatePrefs.getLong("update_snooze_time", 0), REMIND_INTERVAL);
                        if (manualCheck || !snoozed) showOffer(release);
                    } else if (manualCheck) {
                        message("You’re up to date.");
                    }
                });
            } catch (Exception e) {
                whenForeground(() -> {
                    checking = false;
                    updatePrefs.edit().putLong("update_attempt", System.currentTimeMillis()).apply();
                    if (manualCheck) message("Could not check for updates. Try again.");
                });
            }
        });
    }

    private void showOffer(Updates.Release release) {
        offer = new AlertDialog.Builder(this)
                .setTitle("Update available")
                .setMessage(release.version + " (build " + release.code + ")"
                        + (release.notes.trim().isEmpty() ? "" : "\n\n" + release.notes))
                .setNegativeButton("Later", (dialog, which) -> postpone(release))
                .setPositiveButton("Download", (dialog, which) -> {
                    postpone(release);
                    download(release);
                })
                .create();
        offer.setOnCancelListener(dialog -> postpone(release));
        offer.setOnDismissListener(dialog -> offer = null);
        offer.show();
    }

    private void postpone(Updates.Release release) {
        updatePrefs.edit().putInt("update_snooze_code", release.code)
                .putLong("update_snooze_time", System.currentTimeMillis()).apply();
    }

    private void download(Updates.Release release) {
        if (!getPackageManager().canRequestPackageInstalls()) {
            new AlertDialog.Builder(this).setTitle("Allow updates from con")
                    .setMessage("Android will ask you to confirm the installation after the download is verified.")
                    .setNegativeButton("Cancel", null).setPositiveButton("Open Settings", (dialog, which) -> {
                        permissionPending = release;
                        try {
                            startActivityForResult(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                                    Uri.parse("package:" + getPackageName())), INSTALL_PERMISSION);
                        } catch (ActivityNotFoundException e) {
                            permissionPending = null;
                            message("Open system settings to allow app updates.");
                        }
                    }).show();
            return;
        }
        downloading = true;
        message("Downloading and verifying update…");
        updateWork.execute(() -> {
            try {
                Uri apk = Updates.download(this, release);
                whenForeground(() -> {
                    downloading = false;
                    try {
                        startActivity(new Intent(Intent.ACTION_INSTALL_PACKAGE, apk)
                                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION));
                    } catch (ActivityNotFoundException e) {
                        message("The package installer is unavailable.");
                    }
                });
            } catch (Exception e) {
                whenForeground(() -> {
                    downloading = false;
                    message("Could not download or verify the update. Check again to retry.");
                });
            }
        });
    }

    private void whenForeground(Runnable result) {
        runOnUiThread(() -> {
            if (isDestroyed() || isFinishing()) return;
            if (resumed) result.run();
            else foregroundResult = result;
        });
    }

    private void message(String text) {
        Toast.makeText(this, text, Toast.LENGTH_SHORT).show();
    }

    @Override protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        if (permissionPending != null) state.putString("pendingRelease", permissionPending.metadata);
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != INSTALL_PERMISSION || permissionPending == null) return;
        Updates.Release release = permissionPending;
        permissionPending = null;
        if (getPackageManager().canRequestPackageInstalls()) whenForeground(() -> download(release));
    }

    @Override protected void onDestroy() {
        if (offer != null) offer.dismiss();
        updateWork.shutdownNow();
        super.onDestroy();
    }
}
