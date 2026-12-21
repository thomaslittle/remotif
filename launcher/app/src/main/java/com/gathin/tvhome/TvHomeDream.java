package com.gathin.tvhome;

import android.content.Intent;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.service.dreams.DreamService;
import android.util.Log;
import android.widget.TextView;

import com.gathin.tvhome.core.doc.ThemeDocument;
import com.gathin.tvhome.design.AppliedDesign;
import com.gathin.tvhome.design.DesignHost;
import com.gathin.tvhome.design.DesignSurface;

/**
 * Screensaver. Shows the same weather and Claude/Codex usage panels as the home screen, next to a
 * large clock, on black.
 *
 * <p>This replaces Google's Ambient mode: the TV starts whichever dream
 * {@code secure screensaver_components} names, and this app is set there. It is not interactive,
 * so any remote key wakes the TV as usual.
 *
 * <p>When it ends, it brings Remotif back to the front if Remotif was what you were looking at
 * when it started. That way waking the TV lands on Remotif even if Android has switched the Home
 * button service off. If you were in another app, you go back to that app as usual. It also uses
 * its turn on screen to switch the Home button service back on if it fell off.
 *
 * <p>When a Home 5 design is active it renders the design's {@code screensaver} surface instead
 * (or its home background with a clock when the design has none), with the same renderer.
 */
public class TvHomeDream extends DreamService {

    private static final long GREETING_MS = 5 * 60 * 1000L;

    private final Handler handler = new Handler(Looper.getMainLooper());

    private WeatherPanel weather;
    private UsagePanel usage;
    private NasaBackdrop backdrop;
    private TextView greeting;
    private DesignHost design;
    private boolean returnHome;
    private boolean broughtHome;

    private final Runnable tickGreeting = new Runnable() {
        @Override
        public void run() {
            greeting.setText(Greeting.now());
            handler.postDelayed(this, GREETING_MS);
        }
    };

    @Override
    public void onAttachedToWindow() {
        super.onAttachedToWindow();
        // Android 11+ shows the screensaver as its own activity, so the launcher pauses just before.
        returnHome = com.gathin.tvhome.core.home.HomeButton.shouldReturnHome(
                LauncherForeground.resumed, LauncherForeground.pausedAt, SystemClock.elapsedRealtime());
        broughtHome = false;
        setInteractive(false);
        setFullscreen(true);
        setScreenBright(false);

        ThemeDocument doc = AppliedDesign.resolve(this);
        if (doc != null) {
            DesignSurface surface = new DesignSurface(this);
            setContentView(surface);
            design = new DesignHost(this, surface);
            design.show(doc, "screensaver", true);
            return;
        }
        setContentView(R.layout.dream);

        greeting = findViewById(R.id.dreamGreeting);
        greeting.setText(Greeting.now());

        weather = new WeatherPanel(findViewById(R.id.weatherCard));
        usage = new UsagePanel(findViewById(R.id.usageCard),
                getString(R.string.usage_host),
                getResources().getInteger(R.integer.usage_port));

        if (getResources().getBoolean(R.bool.show_backdrop)) {
            backdrop = new NasaBackdrop(this,
                    findViewById(R.id.backdropA),
                    findViewById(R.id.backdropB),
                    BackdropConfig.from(this));
        }
    }

    @Override
    public void onDreamingStarted() {
        super.onDreamingStarted();
        HomeButtonGuard.ensureOn(this);
        // Power policies can stop a foreground service while the screensaver is up; the
        // companion is part of what the TV offers, so it comes back with the dream.
        com.gathin.tvhome.companion.CompanionService.startIfEnabled(this);
        if (design != null) {
            design.start();
            return;
        }
        weather.start();
        usage.start();
        if (backdrop != null) backdrop.start();
        handler.removeCallbacks(tickGreeting);
        handler.postDelayed(tickGreeting, GREETING_MS);
    }

    /** Android 13+: called first when a key wakes the screensaver. */
    @Override
    public void onWakeUp() {
        bringHome();
        super.onWakeUp();
    }

    @Override
    public void onDreamingStopped() {
        // Android 12 and older: the only hook on wake. The screensaver window is still ours here,
        // which is what lets a background app start an activity on Android 10+.
        bringHome();
        handler.removeCallbacks(tickGreeting);
        if (design != null) design.stop();
        if (weather != null) weather.stop();
        if (usage != null) usage.stop();
        if (backdrop != null) backdrop.stop();
        super.onDreamingStopped();
    }

    private void bringHome() {
        if (!returnHome || broughtHome) return;
        broughtHome = true;
        Intent i = new Intent(this, MainActivity.class);
        i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK
                | Intent.FLAG_ACTIVITY_SINGLE_TOP
                | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        try {
            startActivity(i);
        } catch (Exception e) {
            Log.w("TvHomeDream", "could not bring Remotif back after the screensaver", e);
        }
    }

    @Override
    public void onDetachedFromWindow() {
        handler.removeCallbacks(tickGreeting);
        if (design != null) design.release();
        design = null;
        if (weather != null) weather.stop();
        if (usage != null) usage.stop();
        if (backdrop != null) backdrop.stop();
        super.onDetachedFromWindow();
    }
}
