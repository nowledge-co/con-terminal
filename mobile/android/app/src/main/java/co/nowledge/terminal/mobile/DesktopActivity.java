package co.nowledge.terminal.mobile;

import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.graphics.drawable.LayerDrawable;
import android.graphics.drawable.Drawable;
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

public class DesktopActivity extends UpdateActivity {
    private static final int SCAN_PAIRING_CODE = 43;
    private static final String PAIR_HELP = "On your desktop, open con and choose Pair a phone.";
    private SharedPreferences prefs;
    private EditText address;
    private Button saved;
    private TextView status;
    private LinearLayout savedDesktop;
    private DesktopStyle style;
    private TextView pairingTitle;
    private int dp(int value) { return Math.round(value * getResources().getDisplayMetrics().density); }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        prefs = getSharedPreferences("desktop", MODE_PRIVATE);
        boolean dark = (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
                == Configuration.UI_MODE_NIGHT_YES;
        style = new DesktopStyle(this);
        int ink = style.ink, muted = style.muted;

        WindowCompat.setDecorFitsSystemWindows(getWindow(), false);
        getWindow().setStatusBarColor(Color.TRANSPARENT);
        getWindow().setNavigationBarColor(Color.TRANSPARENT);
        WindowCompat.getInsetsController(getWindow(), getWindow().getDecorView()).setAppearanceLightStatusBars(!dark);
        WindowCompat.getInsetsController(getWindow(), getWindow().getDecorView()).setAppearanceLightNavigationBars(!dark);
        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.setBackgroundColor(style.canvas);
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

        TextView title = text(home, "Desktops", 17, ink);
        title.setTypeface(DesktopStyle.MEDIUM);
        title.setAccessibilityHeading(true);
        title.setGravity(Gravity.CENTER);
        title.setPadding(0, dp(4), 0, dp(18));

        savedDesktop = card(home);
        saved = button(savedDesktop, "", v -> connect(prefs.getString("origin", "")));
        rowIcon(saved, R.drawable.mobile_terminal, true);
        saved.setSingleLine();
        saved.setEllipsize(android.text.TextUtils.TruncateAt.MIDDLE);
        divider(savedDesktop);
        Button browser = button(savedDesktop, "Open in browser for alerts", v -> {
            try { startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(prefs.getString("origin", "")))); }
            catch (android.content.ActivityNotFoundException e) { showError("No browser available."); }
        });
        rowIcon(browser, R.drawable.mobile_globe, false);

        LinearLayout heading = new LinearLayout(this);
        heading.setGravity(Gravity.CENTER_VERTICAL);
        heading.setPadding(0, dp(8), 0, dp(12));
        heading.addView(style.emblem(), new LinearLayout.LayoutParams(dp(46), dp(46)));
        pairingTitle = text(heading, "", 20, ink);
        pairingTitle.setPaddingRelative(dp(10), 0, 0, 0);
        pairingTitle.setTypeface(DesktopStyle.MEDIUM);
        pairingTitle.setAccessibilityHeading(true);
        home.addView(heading);
        updateSaved();

        LinearLayout pairing = card(home);
        if (getPackageManager().hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)) {
            Button scan = button(pairing, "Scan pairing code", v -> scanPairingCode());
            rowIcon(scan, R.drawable.mobile_phone, true);
            divider(pairing);
        }

        LinearLayout form = new LinearLayout(this);
        form.setOrientation(LinearLayout.VERTICAL);
        form.setPadding(dp(14), dp(14), dp(14), dp(14));
        pairing.addView(form, new LinearLayout.LayoutParams(-1, -2));
        TextView link = text(form, "Pairing link or desktop address", 13, muted);
        link.setPadding(0, 0, 0, dp(9));
        link.setTypeface(DesktopStyle.MEDIUM);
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
        address.setBackground(style.focusableFace(style.wash, 13, false));
        address.setSaveEnabled(false);
        LinearLayout linkRow = new LinearLayout(this);
        Configuration config = getResources().getConfiguration();
        boolean stacked = config.fontScale >= 1.3f || config.screenWidthDp < 310;
        linkRow.setOrientation(stacked ? LinearLayout.VERTICAL : LinearLayout.HORIZONTAL);
        linkRow.setGravity(stacked ? Gravity.END : Gravity.CENTER_VERTICAL);
        linkRow.addView(address, stacked ? new LinearLayout.LayoutParams(-1, -2)
                : new LinearLayout.LayoutParams(0, -2, 1));
        form.addView(linkRow);
        if (Intent.ACTION_SEND.equals(getIntent().getAction())) {
            address.setText(getIntent().getStringExtra(Intent.EXTRA_TEXT));
            setIntent(new Intent());
        }
        Button connect = style.action("Connect", true, v -> connect(address.getText().toString()));
        LinearLayout.LayoutParams connectLayout = new LinearLayout.LayoutParams(-2, -2);
        if (stacked) connectLayout.topMargin = dp(8);
        else connectLayout.setMarginStart(dp(8));
        linkRow.addView(connect, connectLayout);
        status = text(home, PAIR_HELP, 13, muted);
        status.setPadding(dp(12), 0, dp(12), dp(12));
        status.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        Runnable updateConnect = () -> {
            boolean enabled = !address.getText().toString().trim().isEmpty();
            connect.setEnabled(enabled);
            if (!PAIR_HELP.contentEquals(status.getText())) {
                status.setTextColor(muted);
                status.setText(PAIR_HELP);
            }
        };
        address.addTextChangedListener(new android.text.TextWatcher() {
            @Override public void beforeTextChanged(CharSequence value, int start, int count, int after) {}
            @Override public void onTextChanged(CharSequence value, int start, int before, int count) {
                updateConnect.run();
            }
            @Override public void afterTextChanged(android.text.Editable value) {}
        });

        updateConnect.run();
        if (hasAppUpdates()) {
            LinearLayout updateCard = card(home);
            Button updates = button(updateCard, "Check for updates", v -> checkForUpdates(true));
            rowIcon(updates, R.drawable.mobile_refresh, false);
        }
        if (state == null) style.enter(home);
    }

    private void showError(String message) {
        status.setTextColor(getColor(R.color.error));
        status.setText(message);
        status.post(() -> status.requestRectangleOnScreen(
                new android.graphics.Rect(0, 0, status.getWidth(), status.getHeight())));
    }

    private void scanPairingCode() {
        ScanOptions options = new ScanOptions();
        options.setDesiredBarcodeFormats(ScanOptions.QR_CODE);
        options.setPrompt("Scan the pairing code on your desktop");
        options.setOrientationLocked(false);
        options.setBeepEnabled(false);
        startActivityForResult(options.createScanIntent(this), SCAN_PAIRING_CODE);
    }

    private LinearLayout card(LinearLayout parent) {
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setBackground(style.face(style.paper, 20));
        card.setElevation(dp(1));
        card.setClipToOutline(true);
        LinearLayout.LayoutParams layout = new LinearLayout.LayoutParams(-1, -2);
        layout.bottomMargin = dp(12);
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
        Button button = style.action(label, false, click);
        button.setGravity(Gravity.START | Gravity.CENTER_VERTICAL);
        button.setPadding(dp(12), dp(8), dp(12), dp(8));
        button.setMinHeight(dp(54));
        parent.addView(button, new LinearLayout.LayoutParams(-1, -2));
        return button;
    }

    private void divider(LinearLayout parent) {
        View line = new View(this);
        line.setBackgroundColor(style.rule);
        LinearLayout.LayoutParams layout = new LinearLayout.LayoutParams(-1, 1);
        layout.setMarginStart(dp(52));
        layout.setMarginEnd(dp(12));
        parent.addView(line, layout);
    }

    private void rowIcon(Button button, int symbol, boolean disclosure) {
        Drawable leading = getDrawable(symbol).mutate();
        leading.setTint(style.ink);
        LayerDrawable tile = new LayerDrawable(new Drawable[]{style.face(style.wash, 8), leading});
        tile.setLayerSize(1, dp(19), dp(19));
        tile.setLayerGravity(1, Gravity.CENTER);
        tile.setBounds(0, 0, dp(30), dp(30));
        Drawable trailing = disclosure ? getDrawable(R.drawable.mobile_caret).mutate() : null;
        if (trailing != null) {
            trailing.setTint(style.muted);
            trailing.setAutoMirrored(true);
            trailing.setBounds(0, 0, dp(14), dp(14));
        }
        button.setCompoundDrawablePadding(dp(10));
        button.setCompoundDrawablesRelative(tile, null, trailing, null);
    }

    private void updateSaved() {
        String origin = prefs.getString("origin", "");
        savedDesktop.setVisibility(origin.isEmpty() ? View.GONE : View.VISIBLE);
        saved.setText(Uri.parse(origin).getHost());
        pairingTitle.setText(origin.isEmpty() ? "Pair a desktop" : "Pair another desktop");
    }

    private void connect(String text) {
        try {
            URI url = URI.create(text.trim());
            if (!"https".equalsIgnoreCase(url.getScheme()) || url.getHost() == null || url.getUserInfo() != null
                || url.getQuery() != null || !(url.getPath().isEmpty() || url.getPath().equals("/"))) throw new IllegalArgumentException();
            startActivity(new Intent(this, TerminalActivity.class).setData(Uri.parse(url.toASCIIString())));
            prefs.edit().putString("origin", "https://" + url.getRawAuthority()).apply();
            address.setText(""); updateSaved();
        } catch (IllegalArgumentException e) { showError("Use the HTTPS link from your desktop."); }

    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == SCAN_PAIRING_CODE) {
            String code = data == null ? null : data.getStringExtra(Intents.Scan.RESULT);
            if (result == RESULT_OK && code != null) connect(code);
            else if (data != null && data.getBooleanExtra(Intents.Scan.MISSING_CAMERA_PERMISSION, false))
                showError("Allow camera access to scan, or paste the pairing link.");
            return;
        }
    }
}
