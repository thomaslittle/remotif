package com.gathin.tvhome.design.alerts;

import android.content.Context;
import android.os.Handler;
import android.os.SystemClock;
import android.provider.Settings;
import android.view.ViewGroup;

import com.gathin.tvhome.core.alerts.AlertDetectors;
import com.gathin.tvhome.core.alerts.AlertEngine;
import com.gathin.tvhome.core.alerts.AlertEvent;
import com.gathin.tvhome.core.alerts.AlertLedger;
import com.gathin.tvhome.core.alerts.AlertPreferences;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.widgets.Astro;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.time.Instant;
import java.time.LocalDate;
import java.time.ZoneId;
import java.util.List;
import java.util.Optional;
import java.util.function.Consumer;

/**
 * One alert runtime per visible Remotif surface. It owns the single presentation lease, the
 * bounded queue policy, the sanitized source adapters and the ledger hand-off; the layer owns
 * pixels. Only a visible Home, screensaver or Remotif settings surface may hold the lease, and a
 * new surface cancels the previous one before showing anything.
 *
 * <p>Events observed while hidden, disabled or quiet are dropped by {@link AlertEngine} and never
 * replayed. Adapters reuse the host's existing minute tick and the existing sanitized usage
 * snapshot; this class starts no poller, fetcher or frame loop.
 */
public final class AlertRuntime {
    public static final String USAGE_SETTING = "remotif_ai_usage";
    private static final String[] USAGE_PROVIDERS = {"codex", "claude_code", "opencode_go"};
    private static final String[] USAGE_WINDOWS = {"session", "weekly", "rolling", "monthly"};
    private static final long HOLD_OFF_MS = 10_000L;

    public interface Layer {
        void show(AlertEvent event, AlertPreferences preferences, Runnable onFinished);
        void clear();
    }

    public interface Scheduler {
        long wallMs();
        long monoMs();
        void postDelayed(Runnable task, long delayMs);
        void cancel(Runnable task);
    }

    public interface LedgerStore {
        String read();
        void write(String json);
    }

    private static AlertRuntime active;
    private static long epochCounter;

    private final AlertLedger ledger;
    private final AlertDetectors detectors;
    private final AlertEngine engine;
    private final Layer layer;
    private final Scheduler scheduler;
    private final LedgerStore store;
    private final DesignContext design;

    private AlertPreferences preferences;
    private long epoch = Long.MIN_VALUE;
    private boolean started;
    private boolean primed;
    private long lastStartMono = Long.MIN_VALUE;
    private final Runnable pumpTask = this::pump;

    public AlertRuntime(AlertPreferences preferences, AlertLedger ledger, Layer layer,
                        Scheduler scheduler, LedgerStore store) {
        this(null, preferences, ledger, layer, scheduler, store);
    }

    private AlertRuntime(DesignContext design, AlertPreferences preferences, AlertLedger ledger,
                         Layer layer, Scheduler scheduler, LedgerStore store) {
        this.design = design;
        this.preferences = preferences;
        this.ledger = ledger;
        this.detectors = new AlertDetectors(ledger);
        this.engine = new AlertEngine(preferences, ledger);
        this.layer = layer;
        this.scheduler = scheduler;
        this.store = store;
    }

    /** Wires one design surface: shared minute tick, sanitized usage and app-private ledger. */
    public static AlertRuntime attach(DesignContext design, ViewGroup parent) {
        Context context = design.android();
        Scheduler scheduler = new Scheduler() {
            private final Handler main = design.main();
            @Override public long wallMs() { return System.currentTimeMillis(); }
            @Override public long monoMs() { return SystemClock.uptimeMillis(); }
            @Override public void postDelayed(Runnable task, long delayMs) { main.postDelayed(task, delayMs); }
            @Override public void cancel(Runnable task) { main.removeCallbacks(task); }
        };
        LedgerStore store = new LedgerStore() {
            private final File file = new File(new File(context.getFilesDir(), "alerts"), "ledger.json");
            private final java.util.concurrent.Executor io = design.io();
            @Override public String read() {
                try {
                    if (!file.isFile() || file.length() > 131_072) return null;
                    return new String(Files.readAllBytes(file.toPath()), StandardCharsets.UTF_8);
                } catch (Exception unreadable) {
                    return null;
                }
            }
            @Override public void write(String json) {
                io.execute(() -> {
                    try {
                        //noinspection ResultOfMethodCallIgnored
                        file.getParentFile().mkdirs();
                        File temp = new File(file.getPath() + ".tmp");
                        Files.write(temp.toPath(), json.getBytes(StandardCharsets.UTF_8));
                        if (!temp.renameTo(file)) //noinspection ResultOfMethodCallIgnored
                            temp.delete();
                    } catch (Exception ignored) { }
                });
            }
        };
        AlertPreferences preferences = AlertPreferenceStore.read(context).preferences();
        AlertLedger ledger = AlertLedger.decode(store.read(), System.currentTimeMillis());
        AlertLayer layer = new AlertLayer(context, parent, AlertLayer.designStyle(design));
        return new AlertRuntime(design, preferences, ledger, layer, scheduler, store);
    }

    /** Takes the process-wide lease; an older surface stops cleanly first. */
    public void start() {
        if (started) return;
        epoch = acquire(this);
        started = true;
        primed = false;
        engine.setVisible(true, epoch);
        if (design != null) design.onMinute(this::tickSources);
    }

    /** Drops pixels, pending work and the lease. Late layer callbacks are fenced by {@code started}. */
    public void stop() {
        deactivate();
        synchronized (AlertRuntime.class) {
            if (active == this) active = null;
        }
    }

    public AlertPreferences preferences() {
        return preferences;
    }

    public synchronized void updatePreferences(AlertPreferences next) {
        boolean wasEnabled = preferences.enabled;
        preferences = next;
        engine.updatePreferences(next);
        if (!next.enabled && wasEnabled) {
            layer.clear();
        }
        if (next.enabled && !wasEnabled && started) {
            seedSources();
        }
    }

    public synchronized AlertEngine.OfferResult offer(AlertEvent event) {
        if (!started) return AlertEngine.OfferResult.HIDDEN;
        long wall = scheduler.wallMs(), mono = scheduler.monoMs();
        AlertEngine.OfferResult result = engine.offer(event, wall, mono, epoch);
        if (result == AlertEngine.OfferResult.ACCEPTED || result == AlertEngine.OfferResult.COALESCED) {
            persistLedger();
            pump();
        }
        return result;
    }

    /** A visibly synthetic banner; never touches the ledger, source baselines or sound. */
    public synchronized void preview(AlertEvent synthetic) {
        if (!started) return;
        layer.show(synthetic, preferences, () -> { });
    }

    public synchronized int waitingCount() {
        return engine.waitingCount();
    }

    // ---- delivery -----------------------------------------------------------------------------

    private void pump() {
        if (!started) return;
        long wall = scheduler.wallMs(), mono = scheduler.monoMs();
        Optional<AlertEvent> next = engine.poll(wall, mono, epoch);
        if (next.isPresent()) {
            lastStartMono = mono;
            persistLedger();
            layer.show(next.get(), preferences, this::finished);
            return;
        }
        if (engine.waitingCount() > 0 && lastStartMono != Long.MIN_VALUE) {
            scheduler.cancel(pumpTask);
            scheduler.postDelayed(pumpTask, Math.max(1, lastStartMono + HOLD_OFF_MS - mono));
        }
    }

    private synchronized void finished() {
        if (!started) return;
        engine.finished(scheduler.monoMs());
        pump();
    }

    private void deactivate() {
        if (!started) return;
        started = false;
        scheduler.cancel(pumpTask);
        layer.clear();
        engine.setVisible(false, epoch);
    }

    private static synchronized long acquire(AlertRuntime runtime) {
        AlertRuntime previous = active;
        active = runtime;
        long epoch = ++epochCounter;
        if (previous != null && previous != runtime) previous.deactivate();
        return epoch;
    }

    // ---- sources ------------------------------------------------------------------------------

    private void tickSources() {
        if (!started || design == null || !preferences.enabled) return;
        List<AlertDetectors.SourceSample> samples = sourceSamples();
        if (!primed) {
            // Start, resume and re-enable seed silently: a past crossing is not replayed.
            for (AlertDetectors.SourceSample sample : samples) detectors.seed(sample);
            primed = true;
            if (ledger.needsReseed()) {
                ledger.markSeeded();
                persistLedger();
            }
            return;
        }
        long wall = scheduler.wallMs();
        for (AlertDetectors.SourceSample sample : samples) deliver(detectors.observe(sample, wall));
    }

    private void seedSources() {
        primed = false;
        tickSources();
    }

    private List<AlertDetectors.SourceSample> sourceSamples() {
        List<AlertDetectors.SourceSample> samples = new java.util.ArrayList<>(2);
        if (preferences.enabledKinds.contains(AlertEvent.SUNSET)) {
            AlertDetectors.SunsetSample sunset = sunsetSample();
            if (sunset != null) samples.add(sunset);
        }
        if (preferences.enabledKinds.contains(AlertEvent.ALLOWANCE_EXHAUSTED)) {
            samples.addAll(allowanceSamples(Settings.Global.getString(
                    design.android().getContentResolver(), USAGE_SETTING), scheduler.wallMs()));
        }
        return samples;
    }

    private AlertDetectors.SunsetSample sunsetSample() {
        DesignContext.Place place = design.place();
        if (place == null) return null;
        long wall = scheduler.wallMs();
        ZoneId zone = ZoneId.systemDefault();
        LocalDate date = LocalDate.now(zone);
        int offsetMinutes = zone.getRules().getOffset(Instant.ofEpochMilli(wall)).getTotalSeconds() / 60;
        Astro.SunDay day = Astro.sun(date, place.latitude, place.longitude, offsetMinutes);
        Long sunset = day.kind == Astro.SunDay.NORMAL ? day.sunset : null;
        String location = String.format(java.util.Locale.ROOT, "%.3f,%.3f", place.latitude, place.longitude);
        String generation = hash(location, zone.getId());
        return new AlertDetectors.SunsetSample("sun", generation, location, date, zone,
                sunset, wall, scheduler.monoMs(), true);
    }

    /** Parses the existing sanitized projection; an entry without an opaque generation is skipped. */
    private List<AlertDetectors.SourceSample> allowanceSamples(String raw, long wallMs) {
        if (raw == null || raw.isEmpty() || raw.length() > 65_536) return List.of();
        JsonObject root;
        try {
            JsonElement parsed = JsonParser.parseString(raw);
            if (!parsed.isJsonObject()) return List.of();
            root = parsed.getAsJsonObject();
        } catch (RuntimeException invalid) {
            return List.of();
        }
        long fetchedAt = seconds(root, "fetchedAt");
        if (fetchedAt < 0 || fetchedAt > wallMs + 60_000 || wallMs - fetchedAt > AlertEvent.FRESHNESS_MS) {
            return List.of();
        }
        List<AlertDetectors.SourceSample> samples = new java.util.ArrayList<>(4);
        for (String provider : USAGE_PROVIDERS) {
            JsonElement rawEntry = root.get(provider);
            if (rawEntry == null || !rawEntry.isJsonObject()) continue;
            JsonObject entry = rawEntry.getAsJsonObject();
            String generation = text(entry, "generation");
            if (generation == null || generation.isBlank() || generation.length() > 256) continue;
            for (String window : USAGE_WINDOWS) {
                JsonElement rawWindow = entry.get(window);
                if (rawWindow == null || !rawWindow.isJsonObject()) continue;
                JsonObject value = rawWindow.getAsJsonObject();
                if (!"fresh".equals(text(value, "state"))) continue;
                long observedAt = seconds(value, "observedAt");
                long resetsAt = seconds(value, "resetsAt");
                JsonElement used = value.get("usedPercent");
                if (observedAt < 0 || resetsAt <= wallMs || used == null
                        || !used.isJsonPrimitive() || !used.getAsJsonPrimitive().isNumber()) continue;
                double usedPercent = used.getAsDouble();
                if (!Double.isFinite(usedPercent) || usedPercent < 0 || usedPercent > 100) continue;
                long validUntil = Math.min(resetsAt, observedAt + AlertEvent.FRESHNESS_MS);
                if (validUntil <= wallMs) continue;
                samples.add(new AlertDetectors.AllowanceSample(provider, provider + "/" + window,
                        hash(provider, generation), provider + "/" + window, resetsAt, usedPercent,
                        observedAt, validUntil, true));
            }
        }
        return samples;
    }

    /** Test seam: one sanitized projection goes through the same detectors as the minute tick. */
    void observeAllowance(String raw, long wallMs, long monoMs) {
        for (AlertDetectors.SourceSample sample : allowanceSamples(raw, wallMs)) {
            deliver(detectors.observe(sample, wallMs));
        }
    }

    private void deliver(List<AlertEvent> events) {
        for (AlertEvent event : events) offer(event);
    }

    private void persistLedger() {
        if (store == null) return;
        try {
            store.write(ledger.encode(scheduler.wallMs()));
        } catch (RuntimeException ignored) { }
    }

    /** Opaque, non-secret binding identity; never a raw account or pool id. */
    static String hash(String... parts) {
        try {
            java.security.MessageDigest digest = java.security.MessageDigest.getInstance("SHA-256");
            for (String part : parts) {
                digest.update(part.getBytes(StandardCharsets.UTF_8));
                digest.update((byte) 0);
            }
            StringBuilder out = new StringBuilder(64);
            for (byte value : digest.digest()) out.append(String.format(java.util.Locale.ROOT, "%02x", value & 255));
            return out.toString();
        } catch (java.security.NoSuchAlgorithmException impossible) {
            throw new IllegalStateException(impossible);
        }
    }

    private static String text(JsonObject object, String key) {
        JsonElement value = object.get(key);
        return value != null && value.isJsonPrimitive() && value.getAsJsonPrimitive().isString()
                ? value.getAsString() : null;
    }

    private static long seconds(JsonObject object, String key) {
        JsonElement value = object.get(key);
        if (value == null || !value.isJsonPrimitive() || !value.getAsJsonPrimitive().isNumber()) return -1;
        try {
            long seconds = value.getAsBigDecimal().longValueExact();
            return seconds < 0 ? -1 : seconds * 1000;
        } catch (RuntimeException invalid) {
            return -1;
        }
    }
}
