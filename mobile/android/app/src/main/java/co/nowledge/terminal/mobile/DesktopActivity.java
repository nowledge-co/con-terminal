package co.nowledge.terminal.mobile;

import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.graphics.Typeface;
import android.content.res.ColorStateList;
import android.graphics.drawable.Drawable;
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

public class DesktopActivity extends UpdateActivity {
    private static final int SCAN_PAIRING_CODE = 43;
    private SharedPreferences prefs;
    private EditText address;
    private Button saved;
    private TextView status;
    private LinearLayout savedDesktop;
    private int ink, muted, paper, surface, rule, ripple;
    private int dp(int value) { return Math.round(value * getResources().getDisplayMetrics().density); }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        prefs = getSharedPreferences("desktop", MODE_PRIVATE);
        boolean dark = (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
                == Configuration.UI_MODE_NIGHT_YES;
        surface = Color.parseColor(dark ? "#151517" : "#F4F4F6");
        paper = Color.parseColor(dark ? "#222225" : "#FFFFFF");
        ink = Color.parseColor(dark ? "#EFEDF2" : "#24242B");
        muted = Color.parseColor(dark ? "#B6B4BE" : "#60616C");
        rule = Color.parseColor(dark ? "#3C3B43" : "#E1DFE7");
        ripple = Color.parseColor(dark ? "#25FFFFFF" : "#1624242B");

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

        TextView title = text(home, "Desktops", 17, ink);
        title.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        title.setAccessibilityHeading(true);
        title.setPadding(dp(12), dp(4), dp(12), dp(14));

        savedDesktop = card(home);
        saved = button(savedDesktop, "", v -> connect(prefs.getString("origin", "")));
        rowIcon(saved, R.drawable.mobile_terminal, true);
        saved.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        divider(savedDesktop, 46);
        Button browser = button(savedDesktop, "Open in browser for alerts", v -> {
            try { startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(prefs.getString("origin", "")))); }
            catch (android.content.ActivityNotFoundException e) { status.setText("No browser available."); }
        });
        browser.setTextColor(muted);
        updateSaved();

        LinearLayout pairing = card(home);
        if (getPackageManager().hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)) {
            Button scan = button(pairing, "Scan pairing code", v -> scanPairingCode());
            rowIcon(scan, R.drawable.mobile_phone, true);
            scan.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
            divider(pairing, 46);
        }

        LinearLayout form = new LinearLayout(this);
        form.setOrientation(LinearLayout.VERTICAL);
        form.setPadding(dp(12), dp(10), dp(12), dp(12));
        pairing.addView(form, new LinearLayout.LayoutParams(-1, -2));
        TextView link = text(form, "Pairing link or desktop address", 13, muted);
        link.setPadding(dp(2), 0, 0, dp(6));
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
        address.setBackground(material(surface, 10, Color.TRANSPARENT));
        address.setSaveEnabled(false);
        LinearLayout linkRow = new LinearLayout(this);
        boolean stacked = getResources().getConfiguration().fontScale >= 1.3f;
        linkRow.setOrientation(stacked ? LinearLayout.VERTICAL : LinearLayout.HORIZONTAL);
        linkRow.setGravity(stacked ? Gravity.END : Gravity.CENTER_VERTICAL);
        linkRow.addView(address, stacked ? new LinearLayout.LayoutParams(-1, -2)
                : new LinearLayout.LayoutParams(0, -2, 1));
        form.addView(linkRow);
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
        if (stacked) connectLayout.topMargin = dp(8);
        else connectLayout.setMarginStart(dp(8));
        connect.setLayoutParams(connectLayout);
        Runnable updateConnect = () -> {
            boolean enabled = !address.getText().toString().trim().isEmpty();
            connect.setEnabled(enabled);
            connect.setAlpha(enabled ? 1f : .5f);
        };
        address.addTextChangedListener(new android.text.TextWatcher() {
            @Override public void beforeTextChanged(CharSequence value, int start, int count, int after) {}
            @Override public void onTextChanged(CharSequence value, int start, int before, int count) {
                updateConnect.run();
            }
            @Override public void afterTextChanged(android.text.Editable value) {}
        });
        updateConnect.run();

        TextView instructions = text(home, "On your desktop, open con and choose Pair a phone.", 13, muted);
        instructions.setPadding(dp(12), dp(1), dp(12), dp(12));
        if (hasAppUpdates()) {
            LinearLayout updateCard = card(home);
            Button updates = button(updateCard, "Check for updates", v -> checkForUpdates(true));
            rowIcon(updates, R.drawable.mobile_refresh, false);
        }
        status = text(home, "", 13, muted);
        status.setPadding(dp(12), 0, dp(12), 0);
        status.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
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
        card.setBackground(material(paper, 16, rule));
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
        Button button = new Button(this, null, android.R.attr.borderlessButtonStyle);
        button.setText(label);
        button.setTextColor(ink);
        button.setTextSize(14);
        button.setAllCaps(false);
        button.setGravity(Gravity.START | Gravity.CENTER_VERTICAL);
        button.setPadding(dp(12), dp(5), dp(12), dp(5));
        button.setMinHeight(dp(48));
        button.setBackground(touchSurface(Color.TRANSPARENT, 11));
        button.setOnClickListener(click);
        parent.addView(button, new LinearLayout.LayoutParams(-1, -2));
        return button;
    }

    private void divider(LinearLayout parent, int inset) {
        View line = new View(this);
        line.setBackgroundColor(rule);
        LinearLayout.LayoutParams layout = new LinearLayout.LayoutParams(-1, 1);
        layout.setMarginStart(dp(inset));
        layout.setMarginEnd(dp(12));
        parent.addView(line, layout);
    }

    private void rowIcon(Button button, int symbol, boolean disclosure) {
        Drawable leading = getDrawable(symbol).mutate();
        leading.setTint(ink);
        Drawable trailing = disclosure ? getDrawable(R.drawable.mobile_caret).mutate() : null;
        if (trailing != null) trailing.setTint(muted);
        button.setCompoundDrawablePadding(dp(10));
        button.setCompoundDrawablesRelativeWithIntrinsicBounds(leading, null, trailing, null);
    }

    private void updateSaved() {
        String origin = prefs.getString("origin", "");
        savedDesktop.setVisibility(origin.isEmpty() ? View.GONE : View.VISIBLE);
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

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == SCAN_PAIRING_CODE) {
            String code = data == null ? null : data.getStringExtra(Intents.Scan.RESULT);
            if (result == RESULT_OK && code != null) connect(code);
            else if (data != null && data.getBooleanExtra(Intents.Scan.MISSING_CAMERA_PERMISSION, false))
                status.setText("Allow camera access to scan, or paste the pairing link.");
            return;
        }
    }
}
