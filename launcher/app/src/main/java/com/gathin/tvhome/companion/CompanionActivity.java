package com.gathin.tvhome.companion;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.view.View;
import android.widget.TextView;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
import android.graphics.Color;
import android.widget.Toast;

import com.gathin.tvhome.R;
import com.gathin.tvhome.design.AppliedDesign;

import java.text.DateFormat;
import java.util.Date;
import java.util.List;

/**
 * The screen that makes the companion usable from the couch: on/off, the LAN address, the pairing
 * code, the permission status and the list of paired phones. It is deliberately plain; the phone
 * gets the design editor.
 */
public class CompanionActivity extends Activity {
    private static volatile boolean visible;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private TextView stateView;
    private TextView urlView;
    private TextView codeView;
    private TextView codeExpiry;
    private TextView helpView;
    private TextView permissionsView;
    private TextView devicesView;
    private TextView toggle;
    private TextView codeAction;
    private TextView revoke;

    private void styleAction(TextView view) {
        view.setTypeface(com.gathin.tvhome.TvType.bold(this));
        view.setTextSize(17);
        view.setTextColor(0xFFF4ECDF);
        StateListDrawable states = new StateListDrawable();
        GradientDrawable focus = new GradientDrawable();
        focus.setColor(0xFF1C1712);
        focus.setCornerRadius(dp(12));
        focus.setStroke(dp(2), 0xFFF0B45C);
        states.addState(new int[]{android.R.attr.state_focused}, focus);
        GradientDrawable pressed = new GradientDrawable();
        pressed.setColor(0xFF2B2E34);
        pressed.setCornerRadius(dp(12));
        states.addState(new int[]{android.R.attr.state_pressed}, pressed);
        GradientDrawable base = new GradientDrawable();
        base.setColor(0xFF1E2025);
        base.setCornerRadius(dp(12));
        states.addState(new int[]{}, base);
        view.setBackground(states);
        view.setPadding(dp(24), 0, dp(24), 0);
        view.setMinHeight(dp(52));
    }

    private int dp(float value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    private final Runnable tick = new Runnable() {
        @Override
        public void run() {
            refresh();
            handler.postDelayed(this, 1000);
        }
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        visible = true;
        setContentView(R.layout.activity_companion);
        stateView = findViewById(R.id.companionState);
        urlView = findViewById(R.id.companionUrl);
        codeView = findViewById(R.id.companionCode);
        codeExpiry = findViewById(R.id.companionCodeExpiry);
        helpView = findViewById(R.id.companionHelp);
        permissionsView = findViewById(R.id.companionPermissions);
        devicesView = findViewById(R.id.companionDevices);
        toggle = findViewById(R.id.companionToggle);
        codeAction = findViewById(R.id.companionCodeAction);
        revoke = findViewById(R.id.companionRevoke);

        toggle.setOnClickListener(view -> {
            if (CompanionRuntime.running()) {
                CompanionService.stop(this);
                CompanionRuntime.setEnabled(this, false);
            } else {
                CompanionRuntime.setEnabled(this, true);
                CompanionService.start(this);
            }
            handler.postDelayed(this::refresh, 350);
        });
        codeAction.setOnClickListener(view -> {
            CompanionSessions.rotate(this);
            Toast.makeText(this, "New pairing code", Toast.LENGTH_SHORT).show();
            refresh();
        });
        TextView accessibility = findViewById(R.id.companionAccessibility);
        accessibility.setOnClickListener(view -> {
            try {
                startActivity(new Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS));
            } catch (RuntimeException e) {
                Toast.makeText(this, "This TV has no accessibility settings screen.", Toast.LENGTH_SHORT).show();
            }
        });
        revoke.setOnClickListener(view -> {
            int count = CompanionSessions.revokeAll(this);
            Toast.makeText(this, count == 0 ? "No phones paired" : count + " phone(s) revoked",
                    Toast.LENGTH_SHORT).show();
            refresh();
        });
        styleAction(toggle);
        styleAction(codeAction);
        styleAction(revoke);
        styleAction(accessibility);
        toggle.requestFocus();
        toggle.post(toggle::requestFocus);
        // A killed service with the preference still on comes back when this screen opens.
        if (CompanionRuntime.enabled(this) && !CompanionRuntime.running()) {
            CompanionService.start(this);
        }
        render();
    }

    @Override
    protected void onStart() {
        super.onStart();
        visible = true;
    }

    @Override
    protected void onResume() {
        super.onResume();
        visible = true;
        handler.removeCallbacks(tick);
        handler.post(tick);
    }

    @Override
    protected void onPause() {
        handler.removeCallbacks(tick);
        super.onPause();
    }

    @Override
    protected void onStop() {
        visible = false;
        super.onStop();
    }

    /** True while this screen is in front; the Home button watcher must not pull it away. */
    public static boolean isVisible() {
        return visible;
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) toggle.post(toggle::requestFocus);
    }

    private void refresh() {
        render();
    }

    private void render() {
        boolean running = CompanionRuntime.running();
        boolean enabled = CompanionRuntime.enabled(this);
        stateView.setText(running
                ? "Listening on your network. Only paired phones can ask it anything."
                : enabled
                ? "Starting…"
                : "Off. Nothing is listening; Home and the remote keep working as usual.");
        toggle.setText(running ? "Turn off" : "Turn on");
        urlView.setText(CompanionRuntime.baseUrl(this));
        codeView.setText(readable(CompanionSessions.currentCode(this).code));
        long expires = CompanionSessions.currentCode(this).expiresAtMs;
        long minutes = Math.max(0, (expires - System.currentTimeMillis()) / 60000L);
        codeExpiry.setText(running
                ? "Valid for another " + minutes + " min · " + DateFormat.getTimeInstance(DateFormat.SHORT)
                .format(new Date(expires))
                : "The code only works while the companion is on.");
        helpView.setText("Open " + CompanionRuntime.baseUrl(this)
                + " on your phone and enter this code once.");

        boolean writes = AppliedDesign.canWriteSettings(this);
        boolean accessibility = com.gathin.tvhome.HomeKeyService.available();
        permissionsView.setText((writes ? "Writes Settings.Global" : "Stores designs on the TV")
                + " · Back/Home/Recents "
                + (accessibility ? "on" : "off. Turn on Remotif in Accessibility."));

        List<CompanionSessions.Session> sessions = CompanionSessions.list(this);
        if (sessions.isEmpty()) {
            devicesView.setText("No phone paired yet.");
        } else {
            String label = sessions.get(0).label == null ? "phone" : sessions.get(0).label;
            devicesView.setText(sessions.size() + (sessions.size() == 1 ? " phone paired · " : " phones paired · ") + label);
        }
        codeAction.setVisibility(running ? View.VISIBLE : View.GONE);
        revoke.setVisibility(sessions.isEmpty() ? View.GONE : View.VISIBLE);
    }

    private static String readable(String code) {
        return code.length() == 6 ? code.substring(0, 3) + " " + code.substring(3) : code;
    }
}
