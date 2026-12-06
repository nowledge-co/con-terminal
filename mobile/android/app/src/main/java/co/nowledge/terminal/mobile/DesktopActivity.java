package co.nowledge.terminal.mobile;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.content.res.Configuration;
import android.graphics.Color;
import android.widget.*;
import java.net.URI;
import android.content.pm.PackageManager;
import com.journeyapps.barcodescanner.ScanOptions;
import com.google.zxing.client.android.Intents;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

public class DesktopActivity extends Activity {
    private static final int SCAN_PAIRING_CODE = 43;
    private final ExecutorService work = Executors.newSingleThreadExecutor();
    private SharedPreferences prefs;
    private EditText address;
    private Button saved;
    private Button browser;
    private Button updates;
    private TextView status;
    private Updates.Release permissionPending;
    private int dp(int value) { return Math.round(value * getResources().getDisplayMetrics().density); }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        if (state != null && state.containsKey("pendingRelease")) {
            try { permissionPending = new Updates.Release(new org.json.JSONObject(state.getString("pendingRelease"))); }
            catch (Exception ignored) { permissionPending = null; }
        }
        prefs = getSharedPreferences("desktop", MODE_PRIVATE);
        ScrollView scroll = new ScrollView(this);
        LinearLayout home = new LinearLayout(this);
        home.setOrientation(LinearLayout.VERTICAL);
        home.setPadding(dp(24), dp(24), dp(24), dp(24));
        boolean dark = (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        int paper = Color.parseColor(dark ? "#24232A" : "#FFFFFF");
        int ink = Color.parseColor(dark ? "#F4F2F7" : "#292731");
        scroll.setBackgroundColor(Color.parseColor(dark ? "#17171A" : "#F4F3F7"));
        FrameLayout canvas = new FrameLayout(this);
        canvas.addView(home, new FrameLayout.LayoutParams(-1, -2, Gravity.TOP | Gravity.CENTER_HORIZONTAL));
        canvas.addOnLayoutChangeListener((v,l,t,r,b,ol,ot,or,ob) -> {
            int w = Math.min(r-l, dp(520));
            if (home.getLayoutParams().width != w) {
                home.getLayoutParams().width = w; home.requestLayout();
            }
        });
        scroll.addView(canvas);
        home.setFocusableInTouchMode(true);
        scroll.setOnApplyWindowInsetsListener((v, insets) -> {
            v.setPadding(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(),
                insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
            return insets;
        });
        setContentView(scroll);
        TextView title = new TextView(this);
        title.setText("Desktops"); title.setTextColor(ink); title.setTypeface(Typeface.DEFAULT, Typeface.BOLD); title.setTextSize(32); title.setPadding(0,dp(20),0,dp(12)); home.addView(title);
        saved = button(home, "", v -> connect(prefs.getString("origin", "")));
        browser = button(home, "Open in browser for web notifications", v -> {
            try { startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(prefs.getString("origin", "")))); }
            catch (android.content.ActivityNotFoundException e) { status.setText("No browser available."); }
        });
        updateSaved();
        TextView hint = new TextView(this);
        hint.setText("Open the phone button in con to get a pairing link.");
        hint.setPadding(0, dp(20), 0, dp(6)); home.addView(hint);
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        GradientDrawable material = new GradientDrawable();
        material.setColor(paper); material.setCornerRadius(dp(20));
        card.setBackground(material); card.setPadding(dp(12),dp(8),dp(12),dp(4));
        home.addView(card);
        if (getPackageManager().hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)) {
            button(card, "Scan pairing code", v -> {
                ScanOptions options = new ScanOptions();
                options.setDesiredBarcodeFormats(ScanOptions.QR_CODE);
                options.setPrompt("Scan the pairing code on your desktop");
                options.setOrientationLocked(false);
                options.setBeepEnabled(false);
                startActivityForResult(options.createScanIntent(this), SCAN_PAIRING_CODE);
            });
        }
        address = new EditText(this);
        address.setTextSize(16); address.setMinHeight(dp(52));
        address.setSingleLine(); address.setHint("HTTPS address or pairing link");
        address.setInputType(android.text.InputType.TYPE_CLASS_TEXT | android.text.InputType.TYPE_TEXT_VARIATION_URI);
        address.setSaveEnabled(false);
        card.addView(address);
        if (Intent.ACTION_SEND.equals(getIntent().getAction())) {
            address.setText(getIntent().getStringExtra(Intent.EXTRA_TEXT));
            setIntent(new Intent());
        }
        button(card, "Connect", v -> connect(address.getText().toString()));
        updates = button(home, "Check for updates", v -> check(true));
        status = new TextView(this); status.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        home.addView(status);
        boolean distributionBuild = getPackageName().equals("co.nowledge.terminal.mobile");
        updates.setVisibility(distributionBuild ? View.VISIBLE : View.GONE);
        if (distributionBuild && permissionPending == null && System.currentTimeMillis() - prefs.getLong("checked", 0) >= 6 * 3600_000L) check(false);
    }

    private Button button(LinearLayout home, String text, View.OnClickListener click) {
        Button b = new Button(this, null, android.R.attr.borderlessButtonStyle);
        b.setText(text); b.setAllCaps(false); b.setGravity(Gravity.START | Gravity.CENTER_VERTICAL);
        b.setOnClickListener(click); home.addView(b); return b;
    }
    private void updateSaved() {
        String origin = prefs.getString("origin", "");
        saved.setVisibility(origin.isEmpty() ? View.GONE : View.VISIBLE);
        saved.setText(Uri.parse(origin).getHost());
        browser.setVisibility(saved.getVisibility());
    }
    private void connect(String text) {
        try {
            URI url = URI.create(text.trim());
            if (!"https".equalsIgnoreCase(url.getScheme()) || url.getHost() == null || url.getUserInfo() != null
                || url.getQuery() != null || !(url.getPath().isEmpty() || url.getPath().equals("/"))) throw new IllegalArgumentException();
            startActivity(new Intent(this, TerminalActivity.class).setData(Uri.parse(url.toASCIIString())));
            prefs.edit().putString("origin", "https://" + url.getRawAuthority()).apply();
            address.setText(""); updateSaved();
        } catch (IllegalArgumentException e) { address.setError("Use the HTTPS link from your desktop."); }

    }

    private void check(boolean manual) {
        updates.setEnabled(false);
        if (manual) status.setText("Checking for updates…");
        work.execute(() -> {
            try {
                Updates.Release release = Updates.check(this);
                prefs.edit().putLong("checked", System.currentTimeMillis()).apply();
                runOnUiThread(() -> {
                    if (isDestroyed() || isFinishing()) return;
                    updates.setEnabled(true);
                    if (release == null) { if (manual) status.setText("You’re up to date."); return; }
                    if (!manual && prefs.getInt("later", 0) == release.code) return;
                    status.setText("");
                    new AlertDialog.Builder(this).setTitle("Update to " + release.version + "?")
                        .setMessage(release.notes).setNegativeButton("Later", (d,w) -> prefs.edit().putInt("later", release.code).apply())
                        .setPositiveButton("Download", (d,w) -> download(release)).show();
                });
            } catch (Exception e) { finished(manual ? "Could not check for updates." : ""); }
        });
    }
    private void download(Updates.Release release) {
        if (!getPackageManager().canRequestPackageInstalls()) {
            new AlertDialog.Builder(this).setTitle("Allow updates from con")
                .setMessage("Android will ask you to confirm the installation after the download is verified.")
                .setNegativeButton("Cancel", null).setPositiveButton("Open Settings", (d,w) -> {
                    permissionPending = release;
                    try { startActivityForResult(new Intent(android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:" + getPackageName())), 42); }
                    catch (android.content.ActivityNotFoundException e) { permissionPending = null; status.setText("Open system settings to allow app updates."); }
                }).show();
            return;
        }
        status.setText("Downloading and verifying update…"); updates.setEnabled(false);
        work.execute(() -> {
            try {
                Uri apk = Updates.download(this, release);
                runOnUiThread(() -> {
                    if (isDestroyed() || isFinishing()) return;
                    updates.setEnabled(true); status.setText("");
                    try { startActivity(new Intent(Intent.ACTION_INSTALL_PACKAGE, apk)
                        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)); }
                    catch (android.content.ActivityNotFoundException e) { status.setText("The package installer is unavailable."); }
                });
            } catch (Exception e) { finished("Download or verification failed. Check again to retry."); }
        });
    }
    private void finished(String message) {
        runOnUiThread(() -> { if (!isDestroyed()) { updates.setEnabled(true); status.setText(message); } });
    }
    @Override protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        if (permissionPending != null) state.putString("pendingRelease", permissionPending.metadata);
    }
    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == SCAN_PAIRING_CODE) {
            String code = data == null ? null : data.getStringExtra(Intents.Scan.RESULT);
            if (result == RESULT_OK && code != null) connect(code);
            else if (data != null && data.getBooleanExtra(Intents.Scan.MISSING_CAMERA_PERMISSION, false))
                status.setText("Allow camera access to scan, or paste the pairing link.");
            return;
        }
        if (request != 42 || permissionPending == null) return;
        Updates.Release release = permissionPending;
        permissionPending = null;
        if (getPackageManager().canRequestPackageInstalls()) download(release);
        else status.setText("Update postponed.");
    }
    @Override public void onDestroy() { work.shutdownNow(); super.onDestroy(); }
}
