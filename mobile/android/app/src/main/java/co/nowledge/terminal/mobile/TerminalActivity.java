package co.nowledge.terminal.mobile;

import android.app.AlertDialog;
import android.content.res.ColorStateList;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.view.Gravity;
import android.view.View;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.content.pm.PackageInfo;
import android.content.res.Configuration;
import android.graphics.Color;
import androidx.core.graphics.Insets;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowCompat;
import androidx.core.view.WindowInsetsCompat;
import android.webkit.*;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.TextView;
import java.io.IOException;
import java.util.Collections;

/** The desktop supplies the terminal renderer. Android owns the window and its back stack. */
public final class TerminalActivity extends UpdateActivity {
    private static final String UPDATE_ACTION = "con-mobile://updates";
    private static final String UPDATE_SETTINGS_ROW = "(() => {"
            + "const settings = document.getElementById('mobile-settings');"
            + "if (!settings || document.getElementById('android-app-updates')) return;"
            + "const group = settings.querySelector('.settings-device') || settings.querySelector('.preference-group');"
            + "if (!group) return;"
            + "const row = document.createElement('a');"
            + "row.id = 'android-app-updates'; row.className = 'settings-row settings-link';"
            + "row.href = 'con-mobile://updates';"
            + "row.innerHTML = '<span class=setting-symbol><span class=icon aria-hidden=true "
            + "style=\"--symbol:url(/assets/arrow-clockwise-bold.svg)\"></span></span>"
            + "<span class=setting-name>Check for updates</span>"
            + "<span class=\"icon setting-caret\" aria-hidden=true></span>';"
            + "group.append(row);"
            + "})()";

    private WebView page;
    private ValueCallback<Uri[]> picker;
    private Uri desktop;
    private boolean legacySafeArea;
    private boolean pageHandlesBottom;
    private int navigationInset = -1;

    private boolean isPairedOrigin(String url) {
        if (url == null) return false;
        Uri uri = Uri.parse(url);
        return "https".equalsIgnoreCase(uri.getScheme()) && desktop.getHost().equalsIgnoreCase(uri.getHost())
                && (uri.getPort() == -1 ? 443 : uri.getPort()) == (desktop.getPort() == -1 ? 443 : desktop.getPort());
    }

    private void sendNavigationInset() {
        float cssPixels = Math.max(0, navigationInset) / getResources().getDisplayMetrics().density;
        page.evaluateJavascript("document.documentElement.style.setProperty('--con-android-bottom','"
                + cssPixels + "px')", null);
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    private View connectionCover(int background, boolean dark) {
        int ink = Color.parseColor(dark ? "#EFEDF2" : "#24242B");
        int muted = Color.parseColor(dark ? "#B6B4BE" : "#555660");
        FrameLayout cover = new FrameLayout(this);
        cover.setBackgroundColor(background);
        LinearLayout content = new LinearLayout(this);
        content.setGravity(Gravity.CENTER);
        content.setOrientation(LinearLayout.VERTICAL);
        content.setPadding(dp(24), dp(12), dp(24), dp(12));
        cover.addView(content, new FrameLayout.LayoutParams(-1, -2, Gravity.CENTER));

        FrameLayout marker = new FrameLayout(this);
        GradientDrawable face = new GradientDrawable();
        face.setColor(Color.parseColor(dark ? "#232329" : "#FFFFFF"));
        face.setCornerRadius(dp(14));
        marker.setBackground(face);
        content.addView(marker, new LinearLayout.LayoutParams(dp(46), dp(46)));
        ProgressBar progress = new ProgressBar(this, null, android.R.attr.progressBarStyleSmall);
        progress.setIndeterminateTintList(ColorStateList.valueOf(muted));
        progress.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        marker.addView(progress, new FrameLayout.LayoutParams(dp(20), dp(20), Gravity.CENTER));

        TextView title = new TextView(this);
        title.setText("Connecting to desktop");
        title.setTextSize(16);
        title.setTextColor(ink);
        title.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        title.setGravity(Gravity.CENTER);
        title.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        title.setPadding(0, dp(12), 0, dp(2));
        content.addView(title);

        TextView host = new TextView(this);
        host.setText(desktop.getHost());
        host.setTextSize(13);
        host.setTextColor(muted);
        host.setGravity(Gravity.CENTER);
        host.setMaxLines(2);
        host.setEllipsize(android.text.TextUtils.TruncateAt.MIDDLE);
        content.addView(host);
        return cover;
    }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        desktop = getIntent().getData();
        if (desktop == null || !"https".equalsIgnoreCase(desktop.getScheme()) || desktop.getHost() == null) {
            finish();
            return;
        }
        WindowCompat.setDecorFitsSystemWindows(getWindow(), false);
        getWindow().setStatusBarColor(Color.TRANSPARENT);
        getWindow().setNavigationBarColor(Color.TRANSPARENT);
        FrameLayout frame = new FrameLayout(this);
        page = new WebView(this);
        boolean dark = (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
                == Configuration.UI_MODE_NIGHT_YES;
        WindowCompat.getInsetsController(getWindow(), getWindow().getDecorView()).setAppearanceLightStatusBars(!dark);
        WindowCompat.getInsetsController(getWindow(), getWindow().getDecorView()).setAppearanceLightNavigationBars(!dark);
        int background = Color.parseColor(dark ? "#15151A" : "#F3F2F5");
        frame.setBackgroundColor(background);
        page.setBackgroundColor(background);
        PackageInfo provider = WebView.getCurrentWebViewPackage();
        int milestone = 0;
        if (provider != null && provider.versionName != null) {
            try { milestone = Integer.parseInt(provider.versionName.split("\\.", 2)[0]); }
            catch (NumberFormatException ignored) { /* Keep controls inset on unknown providers. */ }
        }
        legacySafeArea = milestone < 144;
        boolean webKeyboard = milestone >= 139;
        ViewCompat.setOnApplyWindowInsetsListener(frame, (v, insets) -> {
            Insets bars = insets.getInsets(WindowInsetsCompat.Type.systemBars()
                    | WindowInsetsCompat.Type.displayCutout());
            Insets ime = insets.getInsets(WindowInsetsCompat.Type.ime());
            // Current WebView exposes the overlapping bottom edge through CSS
            // safe-area-inset-bottom. Keep one owner for that edge and the IME.
            int bottom = legacySafeArea && !pageHandlesBottom ? bars.bottom : 0;
            int nav = ime.bottom > bars.bottom ? 0 : bars.bottom;
            if (navigationInset != nav) {
                navigationInset = nav;
                if (pageHandlesBottom) sendNavigationInset();
            }
            if (!webKeyboard) bottom = Math.max(bottom, ime.bottom);
            v.setPadding(bars.left, bars.top, bars.right, bottom);

            // The native frame owns top and side space. Keep sending inset
            // updates to WebView, with those already applied edges zeroed.
            int systemBars = WindowInsetsCompat.Type.systemBars();
            int cutout = WindowInsetsCompat.Type.displayCutout();
            int navigationBars = WindowInsetsCompat.Type.navigationBars();
            int webBottom = legacySafeArea ? 0 : insets.getInsets(navigationBars).bottom;
            int webCutout = legacySafeArea ? 0 : insets.getInsets(cutout).bottom;
            WindowInsetsCompat.Builder webInsets = new WindowInsetsCompat.Builder(insets)
                    .setInsets(systemBars, Insets.NONE)
                    .setInsets(navigationBars, Insets.of(0, 0, 0, webBottom))
                    .setInsets(cutout, Insets.of(0, 0, 0, webCutout));
            if (!webKeyboard) webInsets.setInsets(WindowInsetsCompat.Type.ime(), Insets.NONE);
            return webInsets.build();
        });
        frame.addView(page);
        View connectionCover = connectionCover(background, dark);
        frame.addView(connectionCover, new FrameLayout.LayoutParams(-1, -1));
        page.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        setContentView(frame);
        WebSettings settings = page.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        page.setWebViewClient(new WebViewClient() {
            @Override public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
                Uri resource = request.getUrl();
                if (request.isForMainFrame() || !"GET".equals(request.getMethod())
                        || !"https".equals(resource.getScheme()) || resource.getHost() == null
                        || !desktop.getHost().equalsIgnoreCase(resource.getHost())
                        || resource.getPort() != desktop.getPort()
                        || resource.getPathSegments().size() != 2
                        || !"assets".equals(resource.getPathSegments().get(0))) return null;
                String name = resource.getLastPathSegment();
                if (name == null || !name.matches("[a-z0-9][a-z0-9_.-]*")) return null;
                String type;
                if (name.endsWith(".woff2")) type = "font/woff2";
                else if (name.endsWith(".svg")) type = "image/svg+xml";
                else if (name.endsWith(".png")) type = "image/png";
                else if (name.endsWith(".webp")) type = "image/webp";
                else return null;
                try {
                    return new WebResourceResponse(type, null, 200, "OK", Collections.emptyMap(),
                            getAssets().open("terminal/" + name));
                } catch (IOException missing) {
                    return new WebResourceResponse(type, null, 404, "Not Found", Collections.emptyMap(), null);
                }
            }

            @Override public void onPageStarted(WebView view, String url, android.graphics.Bitmap icon) {
                pageHandlesBottom = false;
                ViewCompat.requestApplyInsets(frame);
            }
            @Override public void onPageCommitVisible(WebView view, String url) {
                if (isFinishing() || isDestroyed()) return;
                connectionCover.setVisibility(View.GONE);
                view.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_AUTO);
            }
            @Override public void onPageFinished(WebView view, String url) {
                if (hasAppUpdates() && url.equals(view.getUrl()) && isPairedOrigin(url)) {
                    view.evaluateJavascript(UPDATE_SETTINGS_ROW, null);
                }
                if (!legacySafeArea) return;
                // Older WebView cannot expose CSS safe areas itself. Older desktop
                // pages that do not consume the hint keep the native safe inset.
                view.evaluateJavascript("Boolean(getComputedStyle(document.documentElement)"
                        + ".getPropertyValue('--safe-bottom').trim())", supported -> {
                    if (!url.equals(view.getUrl()) || isDestroyed()) return;
                    pageHandlesBottom = "true".equals(supported);
                    if (pageHandlesBottom) sendNavigationInset();
                    ViewCompat.requestApplyInsets(frame);
                });
            }
            @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                if (UPDATE_ACTION.equals(request.getUrl().toString())) {
                    if (request.isForMainFrame() && request.hasGesture() && isPairedOrigin(view.getUrl())) {
                        checkForUpdates(true);
                    }
                    return true;
                }
                return !"https".equalsIgnoreCase(request.getUrl().getScheme());
            }
            @Override public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
                if (request.isForMainFrame() && !isFinishing()) {
                    new AlertDialog.Builder(TerminalActivity.this).setTitle("Desktop unavailable")
                        .setMessage(desktop.getHost())
                        .setPositiveButton("Try again", (d,w) -> {
                            connectionCover.setVisibility(View.VISIBLE);
                            view.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
                            view.reload();
                        })
                        .setNegativeButton("Back to desktops", (d,w) -> finish()).show();
                }
            }
        });
        page.setWebChromeClient(new WebChromeClient() {
            @Override public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> result,
                                                       FileChooserParams params) {
                if (picker != null) picker.onReceiveValue(null);
                picker = result;
                Intent image = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                    .setType("image/*");
                try { startActivityForResult(image, 1); }
                catch (android.content.ActivityNotFoundException e) { picker.onReceiveValue(null); picker = null; }
                return true;
            }
        });
        if (state == null || page.restoreState(state) == null) page.loadUrl(desktop.toString());
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != 1 || picker == null) return;
        Uri item = result == RESULT_OK && data != null ? data.getData() : null;
        picker.onReceiveValue(item != null && "content".equals(item.getScheme()) ? new Uri[]{item} : null);
        picker = null;
    }

    @Override protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        if (page != null) page.saveState(state);
    }

    @Override public void onDestroy() {
        if (picker != null) picker.onReceiveValue(null);
        if (page != null) {
            ((FrameLayout)page.getParent()).removeView(page);
            page.destroy();
        }
        super.onDestroy();
    }
}
