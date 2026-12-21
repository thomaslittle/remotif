package com.gathin.tvhome;

import android.app.Activity;
import android.app.Dialog;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
import android.view.Gravity;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowManager;
import android.widget.LinearLayout;
import android.widget.TextView;

/** A Remotif-styled TV dialog: same surfaces, type and amber focus as the panel. */
public final class RemotifDialog {
    private RemotifDialog() {
    }

    public static void show(Activity activity, String title, String message,
                            String negative, String positive, Runnable onPositive) {
        Dialog dialog = new Dialog(activity);
        dialog.requestWindowFeature(Window.FEATURE_NO_TITLE);
        LinearLayout box = new LinearLayout(activity);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(activity, 32), dp(activity, 26), dp(activity, 32), dp(activity, 22));
        GradientDrawable background = new GradientDrawable();
        background.setColor(0xFF1C1712);
        background.setCornerRadius(dp(activity, 18));
        background.setStroke(dp(activity, 1), 0x33F4ECDF);
        box.setBackground(background);

        TextView heading = new TextView(activity);
        heading.setText(title);
        heading.setTextSize(26);
        heading.setTextColor(0xFFF4ECDF);
        heading.setTypeface(TvType.bold(activity));
        box.addView(heading);

        TextView body = new TextView(activity);
        body.setText(message);
        body.setTextSize(17);
        body.setTextColor(0xFFC8BBA8);
        body.setTypeface(TvType.regular(activity));
        body.setPadding(0, dp(activity, 12), 0, dp(activity, 22));
        body.setLineSpacing(dp(activity, 3), 1f);
        box.addView(body);

        LinearLayout actions = new LinearLayout(activity);
        actions.setGravity(Gravity.END);
        actions.setOrientation(LinearLayout.HORIZONTAL);
        TextView cancel = action(activity, negative, false);
        cancel.setOnClickListener(v -> dialog.dismiss());
        TextView confirm = action(activity, positive, true);
        confirm.setOnClickListener(v -> {
            dialog.dismiss();
            onPositive.run();
        });
        actions.addView(cancel);
        actions.addView(confirm);
        box.addView(actions);

        dialog.setContentView(box);
        Window window = dialog.getWindow();
        if (window != null) {
            window.setBackgroundDrawableResource(android.R.color.transparent);
            window.addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
            WindowManager.LayoutParams params = window.getAttributes();
            params.dimAmount = 0.6f;
            window.setAttributes(params);
            window.setLayout(Math.min(dp(activity, 900),
                    activity.getResources().getDisplayMetrics().widthPixels - dp(activity, 160)),
                    ViewGroup.LayoutParams.WRAP_CONTENT);
        }
        confirm.requestFocus();
        dialog.show();
    }

    private static TextView action(Activity activity, String label, boolean primary) {
        TextView view = new TextView(activity);
        view.setText(label);
        view.setTextSize(18);
        view.setTypeface(TvType.bold(activity));
        view.setTextColor(primary ? 0xFF181206 : 0xFFF4ECDF);
        view.setGravity(Gravity.CENTER);
        view.setPadding(dp(activity, 26), 0, dp(activity, 26), 0);
        view.setMinHeight(dp(activity, 54));
        view.setFocusable(true);
        StateListDrawable states = new StateListDrawable();
        states.addState(new int[]{android.R.attr.state_focused}, shape(activity, primary ? 0xFFFFC85A : 0xFF2B2E34, true));
        states.addState(new int[]{android.R.attr.state_pressed}, shape(activity, primary ? 0xFFD99B25 : 0xFF23262B, false));
        states.addState(new int[]{}, shape(activity, primary ? 0xFFE8A31A : 0xFF1E2025, false));
        view.setBackground(states);
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, dp(activity, 54));
        params.leftMargin = dp(activity, 10);
        view.setLayoutParams(params);
        return view;
    }

    private static GradientDrawable shape(Activity activity, int color, boolean focus) {
        GradientDrawable drawable = new GradientDrawable();
        drawable.setColor(color);
        drawable.setCornerRadius(dp(activity, 12));
        if (focus) drawable.setStroke(dp(activity, 2), 0xFFFFE0A3);
        return drawable;
    }

    private static int dp(Activity activity, float value) {
        return Math.round(value * activity.getResources().getDisplayMetrics().density);
    }
}
