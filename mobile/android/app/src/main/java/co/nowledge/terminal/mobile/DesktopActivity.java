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
import android.content.res.ColorStateList;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.content.res.Configuration;
import android.graphics.Color;
import android.widget.*;
import android.view.inputmethod.EditorInfo;
import androidx.core.graphics.Insets;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowCompat;
import androidx.core.view.WindowInsetsCompat;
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
    private Button updates;
    private TextView status, title;
    private LinearLayout savedDesktop;
    private int ink, muted, paper, surface, rule, ripple, primaryInk;
    private Updates.Release permissionPending;
    private int dp(int value) { return Math.round(value * getResources().getDisplayMetrics().density); }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        if (state != null && state.containsKey("pendingRelease")) {
            try { permissionPending = new Updates.Release(new org.json.JSONObject(state.getString("pendingRelease"))); }
            catch (Exception ignored) { permissionPending = null; }
        }
        prefs = getSharedPreferences("desktop", MODE_PRIVATE);
        boolean dark = (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
                == Configuration.UI_MODE_NIGHT_YES;
        surface = Color.parseColor(dark ? "#15151A" : "#F3F2F5");
        paper = Color.parseColor(dark ? "#232329" : "#FFFFFF");
        ink = Color.parseColor(dark ? "#EFEDF2" : "#24242B");
        muted = Color.parseColor(dark ? "#B6B4BE" : "#60616C");
        rule = Color.parseColor(dark ? "#3C3B43" : "#E1DFE7");
        ripple = Color.parseColor(dark ? "#25FFFFFF" : "#1624242B");
        primaryInk = Color.parseColor(dark ? "#232329" : "#FFFFFF");

        WindowCompat.setDecorFitsSystemWindows(getWindow(), false);
        getWindow().setStatusBarColor(Color.TRANSPARENT);
        getWindow().setNavigationBarColor(Color.TRANSPARENT);
        WindowCompat.getInsetsController(getWindow(), getWindow().getDecorView()).setAppearanceLightStatusBars(!dark);
        WindowCompat.getInsetsController(getWindow(), getWindow().getDecorView()).setAppearanceLightNavigationBars(!dark);
        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.setBackgroundColor(surface);
        LinearLayout home = new LinearLayout(this);
        home.setOrientation(LinearLayout.VERTICAL);
        home.setPadding(dp(20), dp(14), dp(20), dp(20));
        home.setFocusableInTouchMode(true);
        FrameLayout canvas = new FrameLayout(this);
        canvas.addView(home, new FrameLayout.LayoutParams(-1, -2, Gravity.TOP | Gravity.CENTER_HORIZONTAL));
        canvas.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> {
            int width = Math.min(r - l, dp(460));
            if (home.getLayoutParams().width != width) {
                home.getLayoutParams().width = width;
                home.requestLayout();
            }
        });
        scroll.addView(canvas);
        ViewCompat.setOnApplyWindowInsetsListener(scroll, (view, insets) -> {
            int bars = WindowInsetsCompat.Type.systemBars() | WindowInsetsCompat.Type.displayCutout();
            Insets safe = insets.getInsets(bars);
            int bottom = Math.max(safe.bottom, insets.getInsets(WindowInsetsCompat.Type.ime()).bottom);
            view.setPadding(safe.left, safe.top, safe.right, bottom);
            return new WindowInsetsCompat.Builder(insets).setInsets(bars, Insets.NONE).build();
        });
        setContentView(scroll);
        ViewCompat.requestApplyInsets(scroll);

        LinearLayout heading = new LinearLayout(this);
        heading.setGravity(Gravity.CENTER_VERTICAL);
        LinearLayout.LayoutParams headingLayout = new LinearLayout.LayoutParams(-1, -2);
        headingLayout.bottomMargin = dp(18);
        home.addView(heading, headingLayout);

        ImageView mark = new ImageView(this);
        mark.setImageResource(R.mipmap.con_launcher);
        mark.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        heading.addView(mark, new LinearLayout.LayoutParams(dp(44), dp(44)));

        LinearLayout headingCopy = new LinearLayout(this);
        headingCopy.setOrientation(LinearLayout.VERTICAL);
        LinearLayout.LayoutParams copyLayout = new LinearLayout.LayoutParams(0, -2, 1);
        copyLayout.setMarginStart(dp(12));
        heading.addView(headingCopy, copyLayout);
        title = text(headingCopy, "Connect a desktop", 24, ink);
        title.setTypeface(Typeface.DEFAULT, Typeface.BOLD);
        title.setAccessibilityHeading(true);
        title.setIncludeFontPadding(false);
        TextView instructions = text(headingCopy, "In con on your desktop, click the phone icon.", 14, muted);
        instructions.setPadding(0, dp(3), 0, 0);

        savedDesktop = card(home);
        saved = button(savedDesktop, "", v -> connect(prefs.getString("origin", "")));
        saved.setTypeface(Typeface.DEFAULT, Typeface.BOLD);
        Button browser = button(savedDesktop, "Open in browser for alerts", v -> {
            try { startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(prefs.getString("origin", "")))); }
            catch (android.content.ActivityNotFoundException e) { status.setText("No browser available."); }
        });
        browser.setTextColor(muted);
        updateSaved();

        LinearLayout pairing = card(home);
        boolean hasCamera = getPackageManager().hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY);
        if (hasCamera) {
            Button scan = button(pairing, "Scan pairing code", v -> scanPairingCode());
            scan.setBackground(touchSurface(ink, 12));
            scan.setTextColor(primaryInk);
            scan.setGravity(Gravity.CENTER);
            scan.setTypeface(Typeface.DEFAULT, Typeface.BOLD);
            scan.setMinHeight(dp(48));
        }

        TextView link = text(pairing, "Pairing link or desktop address", 13, muted);
        link.setPadding(dp(2), dp(hasCamera ? 14 : 2), 0, dp(5));
        address = new EditText(this);
        address.setId(View.generateViewId());
        link.setLabelFor(address.getId());
        address.setTextSize(15);
        address.setTextColor(ink);
        address.setHintTextColor(muted);
        address.setMinHeight(dp(46));
        address.setMinimumHeight(dp(46));
        address.setPadding(dp(12), dp(8), dp(12), dp(8));
        address.setSingleLine();
        address.setHint("https://");
        address.setInputType(android.text.InputType.TYPE_CLASS_TEXT | android.text.InputType.TYPE_TEXT_VARIATION_URI);
        address.setImeOptions(EditorInfo.IME_ACTION_GO);
        address.setOnEditorActionListener((view, action, event) -> {
            if (action != EditorInfo.IME_ACTION_GO) return false;
            connect(address.getText().toString());
            return true;
        });
        address.setBackground(material(surface, 11, rule));
        address.setSaveEnabled(false);
        LinearLayout linkRow = new LinearLayout(this);
        linkRow.setGravity(Gravity.CENTER_VERTICAL);
        linkRow.addView(address, new LinearLayout.LayoutParams(0, -2, 1));
        pairing.addView(linkRow);
        if (Intent.ACTION_SEND.equals(getIntent().getAction())) {
            address.setText(getIntent().getStringExtra(Intent.EXTRA_TEXT));
            setIntent(new Intent());
        }
        Button connect = button(linkRow, "Connect", v -> connect(address.getText().toString()));
        connect.setGravity(Gravity.CENTER);
        connect.setBackground(touchSurface(surface, 11));
        connect.setMinHeight(dp(46));
        connect.setMinimumHeight(dp(46));
        LinearLayout.LayoutParams connectLayout = new LinearLayout.LayoutParams(-2, -2);
        connectLayout.setMarginStart(dp(6));
        connect.setLayoutParams(connectLayout);

        updates = button(home, "Check for updates", v -> check(true));
        updates.setTextColor(muted);
        status = text(home, "", 13, muted);
        status.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        boolean distributionBuild = getPackageName().equals("co.nowledge.terminal.mobile");
        updates.setVisibility(distributionBuild ? View.VISIBLE : View.GONE);
        if (distributionBuild && permissionPending == null && System.currentTimeMillis() - prefs.getLong("checked", 0) >= 6 * 3600_000L) check(false);
    }

    private void scanPairingCode() {
        ScanOptions options = new ScanOptions();
        options.setDesiredBarcodeFormats(ScanOptions.QR_CODE);
        options.setPrompt("Scan the pairing code on your desktop");
        options.setOrientationLocked(false);
        options.setBeepEnabled(false);
        startActivityForResult(options.createScanIntent(this), SCAN_PAIRING_CODE);
    }

    private GradientDrawable material(int color, int radius, int border) {
        GradientDrawable drawable = new GradientDrawable();
        drawable.setColor(color);
        drawable.setCornerRadius(dp(radius));
        if (border != Color.TRANSPARENT) drawable.setStroke(dp(1), border);
        return drawable;
    }

    private RippleDrawable touchSurface(int color, int radius) {
        return new RippleDrawable(ColorStateList.valueOf(ripple), material(color, radius, Color.TRANSPARENT),
                material(Color.WHITE, radius, Color.TRANSPARENT));
    }

    private LinearLayout card(LinearLayout parent) {
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setPadding(dp(10), dp(10), dp(10), dp(10));
        card.setBackground(material(paper, 17, rule));
        LinearLayout.LayoutParams layout = new LinearLayout.LayoutParams(-1, -2);
        layout.bottomMargin = dp(9);
        parent.addView(card, layout);
        return card;
    }

    private TextView text(LinearLayout parent, String label, int size, int color) {
        TextView view = new TextView(this);
        view.setText(label);
        view.setTextSize(size);
        view.setTextColor(color);
        parent.addView(view);
        return view;
    }

    private Button button(LinearLayout parent, String label, View.OnClickListener click) {
        Button button = new Button(this, null, android.R.attr.borderlessButtonStyle);
        button.setText(label);
        button.setTextColor(ink);
        button.setTextSize(14);
        button.setAllCaps(false);
        button.setGravity(Gravity.START | Gravity.CENTER_VERTICAL);
        button.setPadding(dp(12), dp(5), dp(12), dp(5));
        button.setMinHeight(dp(44));
        button.setBackground(touchSurface(Color.TRANSPARENT, 11));
        button.setOnClickListener(click);
        parent.addView(button, new LinearLayout.LayoutParams(-1, -2));
        return button;
    }

    private void updateSaved() {
        String origin = prefs.getString("origin", "");
        savedDesktop.setVisibility(origin.isEmpty() ? View.GONE : View.VISIBLE);
        title.setText(origin.isEmpty() ? "Connect a desktop" : "Desktops");
        saved.setText(Uri.parse(origin).getHost());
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
