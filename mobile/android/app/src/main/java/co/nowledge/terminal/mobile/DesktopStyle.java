package co.nowledge.terminal.mobile;

import android.animation.ValueAnimator;
import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.graphics.drawable.StateListDrawable;
import android.view.Gravity;
import android.view.View;
import android.view.animation.DecelerateInterpolator;
import android.widget.Button;
import android.widget.ImageView;
import java.io.IOException;
import java.io.InputStream;

/** Native surfaces visible before the workspace loads. */
final class DesktopStyle {
    private final Context context;
    final int canvas, paper, ink, muted, rule, wash;
    static final Typeface MEDIUM = Typeface.create("sans-serif-medium", Typeface.NORMAL);

    DesktopStyle(Context context) {
        this.context = context;
        canvas = context.getColor(R.color.canvas);
        paper = context.getColor(R.color.paper);
        ink = context.getColor(R.color.ink);
        muted = context.getColor(R.color.muted);
        rule = context.getColor(R.color.rule);
        wash = context.getColor(R.color.wash);
    }

    int dp(int value) {
        return Math.round(value * context.getResources().getDisplayMetrics().density);
    }

    ImageView emblem() {
        ImageView view = new ImageView(context);
        try (InputStream artwork = context.getAssets().open("terminal/session-terminal.webp")) {
            view.setImageDrawable(Drawable.createFromStream(artwork, null));
        } catch (IOException ignored) { }
        if (view.getDrawable() == null) {
            view.setImageResource(R.drawable.mobile_terminal);
            view.setColorFilter(ink);
        }
        view.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        return view;
    }

    GradientDrawable face(int color, int radius) {
        GradientDrawable drawable = new GradientDrawable();
        drawable.setColor(color);
        drawable.setCornerRadius(dp(radius));
        return drawable;
    }

    Drawable focusableFace(int color, int radius, boolean primary) {
        StateListDrawable states = new StateListDrawable();
        if (primary) states.addState(new int[]{-android.R.attr.state_enabled}, face(wash, radius));
        GradientDrawable focus = face(color, radius);
        focus.setStroke(dp(2), context.getColor(R.color.accent));
        states.addState(new int[]{android.R.attr.state_focused}, focus);
        states.addState(new int[]{}, face(color, radius));
        return states;
    }

    Button action(String label, boolean primary, View.OnClickListener click) {
        Button button = new Button(context, null, android.R.attr.borderlessButtonStyle);
        button.setText(label);
        button.setTextSize(15);
        button.setTypeface(MEDIUM);
        button.setLetterSpacing(0);
        button.setAllCaps(false);
        button.setGravity(Gravity.CENTER);
        button.setPadding(dp(16), dp(8), dp(16), dp(8));
        button.setMinHeight(dp(46));
        button.setMinimumHeight(dp(46));
        button.setTextColor(new ColorStateList(
                new int[][]{{-android.R.attr.state_enabled}, {}}, new int[]{muted, primary ? canvas : ink}));
        int ripple = primary ? (canvas & 0x00ffffff) | 0x44000000 : rule;
        button.setBackground(new RippleDrawable(ColorStateList.valueOf(ripple),
                focusableFace(primary ? ink : Color.TRANSPARENT, 13, primary), face(Color.WHITE, 13)));
        button.setOnClickListener(click);
        return button;
    }

    void enter(View view) {
        if (!ValueAnimator.areAnimatorsEnabled()) return;
        view.setTranslationY(dp(8));
        view.setAlpha(0f);
        view.animate().translationY(0).alpha(1f).setDuration(180)
                .setInterpolator(new DecelerateInterpolator()).start();
    }
}
