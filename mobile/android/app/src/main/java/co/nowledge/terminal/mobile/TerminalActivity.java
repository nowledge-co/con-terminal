package co.nowledge.terminal.mobile;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.webkit.*;
import android.widget.FrameLayout;

/** The desktop supplies the terminal renderer. Android owns the window and its back stack. */
public final class TerminalActivity extends Activity {
    private WebView page;
    private ValueCallback<Uri[]> picker;
    private Uri desktop;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        desktop = getIntent().getData();
        if (desktop == null || !"https".equalsIgnoreCase(desktop.getScheme()) || desktop.getHost() == null) {
            finish();
            return;
        }
        FrameLayout frame = new FrameLayout(this);
        frame.setOnApplyWindowInsetsListener((v, insets) -> {
            v.setPadding(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(),
                insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
            return insets;
        });
        page = new WebView(this);
        frame.addView(page);
        setContentView(frame);
        WebSettings settings = page.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        page.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                return !"https".equalsIgnoreCase(request.getUrl().getScheme());
            }
            @Override public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
                if (request.isForMainFrame() && !isFinishing()) {
                    new AlertDialog.Builder(TerminalActivity.this).setTitle("Desktop unavailable")
                        .setMessage(desktop.getHost())
                        .setPositiveButton("Try again", (d,w) -> view.reload())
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
