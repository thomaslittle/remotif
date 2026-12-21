package com.gathin.tvhome.panel;

import android.app.Activity;
import android.content.ComponentName;
import android.Manifest;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.text.Editable;
import android.text.TextWatcher;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;

import com.gathin.tvhome.R;
import com.gathin.tvhome.WeatherLocationActivity;
import com.gathin.tvhome.TemplatePickerActivity;
import com.gathin.tvhome.TvType;
import com.gathin.tvhome.SystemActions;
import com.gathin.tvhome.companion.CompanionActivity;
import com.gathin.tvhome.design.TvOptions;
import com.gathin.tvhome.core.alerts.AlertEvent;
import com.gathin.tvhome.core.alerts.AlertPreferences;
import com.gathin.tvhome.design.alerts.AlertLayer;
import com.gathin.tvhome.design.alerts.AlertPreferenceStore;
import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.Executors;

/**
 * The Remotif panel (docs/omarchytv-implementation.md, P0 identity/storage and P1 search): find an
 * installed app or a TV action by name with the remote, and see what this TV is really set to.
 * Opened from a design's Search button or the remote's Search key; Back returns to Home with its
 * focus intact. Every action says what it does; nothing here applies a design, changes a default or
 * clears data. "Choose default Home…" opens Android's own Home-app screen where the TV has one and
 * reports the actual result when you come back.
 */
public class PanelActivity extends Activity {
    // Meridian: deep ink, warm ivory, a mint focus accent and brass for anything that needs you.
    private static final int BG = 0xFF0B1118, SURFACE = 0xFF121B26, INK = 0xFFF3EDE2,
            SOFT = 0xFFD5DCE4, MUTED = 0xFF98A4B2, MINT = 0xFF7FE8C8, BRASS = 0xFFE3C690, LINE = 0x1FF3EDE2;

    private final Handler main = new Handler(Looper.getMainLooper());
    private Typeface outfit;
    private Typeface outfitBold;
    private EditText query;
    private LinearLayout results;
    private TextView audioDetail, audioAction;
    private com.gathin.tvhome.design.performance.PerformanceHud performanceHud;
    private AlertLayer alertLayer;
    private Step homeStep, saverStep, legacyStep, spaceStep;
    private TextView allSet, weatherValue;
    private TextView footnote;
    private String legacyPackage;
    /** Core actions shown before any search; installed apps follow. */
    private int actionCount;
    private final List<Entry> entries = new ArrayList<>();
    private boolean awaitingHome;

    /** One searchable thing: an installed app or a fixed action, with its consequence. */
    private static final class Entry implements PanelSearch.Labeled {
        final String label, hint;
        final Drawable icon;
        final Runnable run;

        Entry(String label, String hint, Drawable icon, Runnable run) {
            this.label = label;
            this.hint = hint;
            this.icon = icon;
            this.run = run;
        }

        @Override
        public String label() {
            return label;
        }
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        outfit = TvType.regular(this);
        outfitBold = TvType.bold(this);
        setContentView(build());
        applyPerformanceHud();
        loadEntries();
        render("");
        query.requestFocus();
    }

    /** The HUD is a local TV setting: the panel toggles it here, no desktop review or grant. */
    private void applyPerformanceHud() {
        if (performanceHud != null) {
            performanceHud.detach();
            performanceHud = null;
        }
        if (TvOptions.PERFORMANCE_HUD_VALUES[1].equals(
                TvOptions.get(this, TvOptions.PERFORMANCE_HUD, "off"))) {
            performanceHud = com.gathin.tvhome.design.performance.PerformanceHud.attach(
                    this, findViewById(android.R.id.content), true);
        }
    }

    @Override
    protected void onDestroy() {
        if (performanceHud != null) performanceHud.detach();
        if (alertLayer != null) alertLayer.clear();
        super.onDestroy();
    }

    @Override
    protected void onResume() {
        super.onResume();
        loadEntries();
        if (query != null) render(query.getText().toString());
        // Android drops the Home button service when the app is force-stopped or updated.
        com.gathin.tvhome.HomeButtonGuard.ensureOn(this);
        if (weatherValue != null) weatherValue.setText(weatherSummary());
        refreshAudio();
        refreshFacts();
    }

    // ---- layout -------------------------------------------------------------------------------

    private View build() {
        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(BG);
        alertLayer = new AlertLayer(this, root, AlertLayer.panelStyle(this));
        LinearLayout columns = new LinearLayout(this);
        columns.setOrientation(LinearLayout.HORIZONTAL);
        columns.setPadding(dp(60), dp(36), dp(60), dp(24));
        root.addView(columns, new FrameLayout.LayoutParams(-1, -1));

        LinearLayout left = new LinearLayout(this);
        left.setOrientation(LinearLayout.VERTICAL);
        columns.addView(left, new LinearLayout.LayoutParams(0, -1, 1.25f));

        LinearLayout brand = new LinearLayout(this);
        brand.setGravity(Gravity.CENTER_VERTICAL);
        ImageView mark = new ImageView(this);
        mark.setImageResource(R.drawable.brand_mark);
        brand.addView(mark, new LinearLayout.LayoutParams(dp(26), dp(26)));
        TextView word = text("Remotif", 20, INK, Typeface.BOLD);
        word.setPadding(dp(10), 0, 0, 0);
        brand.addView(word);
        left.addView(brand);

        query = new EditText(this);
        query.setTypeface(outfit);
        query.setSingleLine(true);
        query.setHint("Search apps and actions");
        query.setHintTextColor(MUTED);
        query.setTextColor(INK);
        query.setTextSize(TypedValue.COMPLEX_UNIT_SP, 20);
        query.setImeOptions(EditorInfo.IME_ACTION_SEARCH | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        query.setPadding(dp(18), dp(12), dp(18), dp(12));
        query.setBackground(focusable(SURFACE, 14));
        query.setCompoundDrawablePadding(dp(12));
        Drawable lens = getDrawable(R.drawable.ic_search).mutate();
        lens.setTint(MUTED);
        lens.setBounds(0, 0, dp(20), dp(20));
        query.setCompoundDrawables(lens, null, null, null);
        query.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int a, int b, int c) {}
            @Override public void onTextChanged(CharSequence s, int a, int b, int c) {}
            @Override public void afterTextChanged(Editable s) { render(s.toString()); }
        });
        query.setOnEditorActionListener((v, id, e) -> {
            if (results.getChildCount() > 0) results.getChildAt(0).requestFocus();
            return true;
        });
        LinearLayout.LayoutParams qp = new LinearLayout.LayoutParams(-1, -2);
        qp.topMargin = dp(22);
        left.addView(query, qp);

        results = new LinearLayout(this);
        results.setOrientation(LinearLayout.VERTICAL);
        android.widget.ScrollView scroll = new android.widget.ScrollView(this);
        scroll.setVerticalScrollBarEnabled(false);
        scroll.addView(results, new android.widget.FrameLayout.LayoutParams(-1, -2));
        LinearLayout.LayoutParams rp = new LinearLayout.LayoutParams(-1, 0, 1f);
        rp.topMargin = dp(12);
        left.addView(scroll, rp);

        View gap = new View(this);
        columns.addView(gap, new LinearLayout.LayoutParams(dp(44), 1));

        LinearLayout right = new LinearLayout(this);
        right.setOrientation(LinearLayout.VERTICAL);
        android.widget.ScrollView rightScroll = new android.widget.ScrollView(this);
        rightScroll.setVerticalScrollBarEnabled(false);
        rightScroll.addView(right, new FrameLayout.LayoutParams(-1, -2));
        columns.addView(rightScroll, new LinearLayout.LayoutParams(0, -1, 1f));

        right.addView(eyebrow("Widget options"));
        LinearLayout options = card();
        options.addView(optionRow("Temperature", new String[] {"Design", "°F", "°C"},
                () -> indexOf(TvOptions.UNIT_VALUES, TvOptions.get(this, TvOptions.UNITS, "design")),
                i -> TvOptions.set(this, TvOptions.UNITS, TvOptions.UNIT_VALUES[i])));
        options.addView(optionRow("Clock", new String[] {"Design", "12-hour", "24-hour"},
                () -> indexOf(TvOptions.CLOCK_VALUES, TvOptions.get(this, TvOptions.CLOCK, "design")),
                i -> TvOptions.set(this, TvOptions.CLOCK, TvOptions.CLOCK_VALUES[i])));
        weatherValue = text("", 16, SOFT, Typeface.NORMAL);
        options.addView(linkRow("Weather location", weatherValue,
                () -> open(new Intent(this, WeatherLocationActivity.class))));
        options.addView(optionRow("News", TvOptions.NEWS_LABELS,
                () -> indexOf(TvOptions.NEWS_VALUES, TvOptions.get(this, TvOptions.NEWS, "design")),
                i -> TvOptions.set(this, TvOptions.NEWS, TvOptions.NEWS_VALUES[i])));
        options.addView(textRow("Your name", TvOptions.NAME, TvOptions.get(this, TvOptions.NAME, ""), "Design's own",
                name -> name.length() <= 40, "The greeting says ", "The greeting has no name"));
        options.addView(textRow("Local news", TvOptions.NEWS_PLACE, TvOptions.get(this, TvOptions.NEWS_PLACE, ""), "Weather place",
                name -> name.length() <= 60, "Google Local follows ", "Google Local follows the weather place"));
        options.addView(githubRow());
        options.addView(optionRow("GitHub refresh", new String[] {"Design", "1 min", "2 min", "5 min", "15 min"},
                () -> {
                    int every = TvOptions.getInt(this, TvOptions.GITHUB_EVERY, 0);
                    for (int i = 0; i < TvOptions.GITHUB_EVERY_VALUES.length; i++) {
                        if (TvOptions.GITHUB_EVERY_VALUES[i] == every) return i;
                    }
                    return 0;
                },
                i -> TvOptions.setInt(this, TvOptions.GITHUB_EVERY, TvOptions.GITHUB_EVERY_VALUES[i])));
        options.addView(optionRow("UI sounds", new String[] {"Design", "On", "Off"},
                () -> indexOf(TvOptions.SOUNDS_VALUES, TvOptions.get(this, TvOptions.SOUNDS, "design")),
                i -> TvOptions.set(this, TvOptions.SOUNDS, TvOptions.SOUNDS_VALUES[i])));
        options.addView(optionRow("Sound volume", new String[] {"Design", "25%", "50%", "75%", "100%"},
                () -> {
                    int volume = TvOptions.getInt(this, TvOptions.SOUND_VOLUME, 0);
                    for (int i = 0; i < TvOptions.SOUND_VOLUME_VALUES.length; i++) {
                        if (TvOptions.SOUND_VOLUME_VALUES[i] == volume) return i;
                    }
                    return 0;
                },
                i -> TvOptions.setInt(this, TvOptions.SOUND_VOLUME, TvOptions.SOUND_VOLUME_VALUES[i])));
        options.addView(optionRow("Performance HUD", new String[] {"Off", "On"},
                () -> indexOf(TvOptions.PERFORMANCE_HUD_VALUES,
                        TvOptions.get(this, TvOptions.PERFORMANCE_HUD, "off")),
                i -> {
                    TvOptions.set(this, TvOptions.PERFORMANCE_HUD, TvOptions.PERFORMANCE_HUD_VALUES[i]);
                    applyPerformanceHud();
                }));
        TextView note = text("◀ ▶ change  ·  used by Home and the screensaver", 13, MUTED, Typeface.NORMAL);
        note.setSingleLine(true);
        note.setPadding(dp(14), dp(4), dp(8), 0);
        options.addView(note);
        right.addView(options);

        TextView alertsHead = eyebrow("Notifications");
        alertsHead.setPadding(0, dp(12), 0, 0);
        right.addView(alertsHead);
        right.addView(notificationsCard());

        TextView setupHead = eyebrow("Setup");
        setupHead.setPadding(0, dp(12), 0, 0);
        right.addView(setupHead);
        LinearLayout setup = card();
        allSet = text("", 15, SOFT, Typeface.NORMAL);
        allSet.setPadding(dp(4), dp(6), dp(4), dp(6));
        setup.addView(allSet);
        homeStep = step(setup, "Home button opens Remotif", "Turn on", () -> {
            // Remotif can switch its own Home button service back on; Settings only if it can't.
            if (com.gathin.tvhome.HomeButtonGuard.ensureOn(this)) refreshFacts();
            else open(new Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS));
        });
        saverStep = step(setup, "Remotif is the screensaver", "Set",
                () -> open(new Intent(Settings.ACTION_DREAM_SETTINGS)));
        legacyStep = step(setup, "Old Remotif copy removed", "Remove…", this::removeLegacy);
        spaceStep = step(setup, "Space used", "Free up…", this::confirmFreeUp);
        right.addView(setup);

        TextView audioHead = eyebrow("Audio");
        audioHead.setPadding(0, dp(12), 0, 0);
        right.addView(audioHead);
        LinearLayout audio = card();
        audio.addView(text("Audio-reactive visuals", 17, INK, Typeface.BOLD));
        audioDetail = text("Off · analyzes speaker output only; never the microphone and never saved.", 13, MUTED, Typeface.NORMAL);
        audioDetail.setPadding(0, dp(4), 0, dp(8));
        audio.addView(audioDetail);
        audioAction = button("Enable");
        audioAction.setOnClickListener(v -> audioConsent());
        audio.addView(audioAction);
        right.addView(audio);

        footnote = text("", 13, MUTED, Typeface.NORMAL);
        footnote.setPadding(dp(4), dp(12), dp(4), 0);
        right.addView(footnote);

        return root;
    }

    private LinearLayout card() {
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setPadding(dp(12), dp(8), dp(12), dp(8));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(SURFACE);
        bg.setCornerRadius(dp(18));
        bg.setStroke(dp(1), LINE);
        card.setBackground(bg);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.topMargin = dp(8);
        card.setLayoutParams(lp);
        return card;
    }

    private static int indexOf(String[] values, String value) {
        for (int i = 0; i < values.length; i++) if (values[i].equals(value)) return i;
        return 0;
    }

    // ---- notifications ------------------------------------------------------------------------

    private static final String[] ALERT_POSITIONS = {"top_right", "top_left", "bottom_right", "bottom_left"};
    private static final String[] ALERT_POSITION_LABELS = {"Top right", "Top left", "Bottom right", "Bottom left"};
    private static final int[] ALERT_DURATIONS = {4, 6, 8};
    private static final String[] ALERT_DURATION_LABELS = {"4 seconds", "6 seconds", "8 seconds"};
    private static final String[] HALF_HOURS = new String[48];

    static {
        for (int i = 0; i < HALF_HOURS.length; i++) {
            HALF_HOURS[i] = String.format(Locale.ROOT, "%02d:%02d", i / 2, (i % 2) * 30);
        }
    }

    private TextView alertDetail;

    /** Selected-TV alert policy. Every pick is one revision-checked write against the shared record. */
    private View notificationsCard() {
        LinearLayout card = card();
        alertDetail = text("", 13, MUTED, Typeface.NORMAL);
        alertDetail.setPadding(dp(4), 0, dp(4), dp(6));
        card.addView(alertDetail);
        card.addView(alertOptionRow("Alerts", new String[] {"Off", "On"},
                () -> alerts().preferences().enabled ? 1 : 0,
                i -> saveAlerts(o -> o.addProperty("enabled", i == 1))));
        card.addView(alertOptionRow("Allowance exhausted", new String[] {"Off", "On"},
                () -> kindEnabled(AlertEvent.ALLOWANCE_EXHAUSTED) ? 1 : 0,
                i -> saveAlerts(o -> setKind(o, AlertEvent.ALLOWANCE_EXHAUSTED, i == 1))));
        card.addView(alertOptionRow("Sunset", new String[] {"Off", "On"},
                () -> kindEnabled(AlertEvent.SUNSET) ? 1 : 0,
                i -> saveAlerts(o -> setKind(o, AlertEvent.SUNSET, i == 1))));
        card.addView(alertOptionRow("Position", ALERT_POSITION_LABELS,
                () -> indexOf(ALERT_POSITIONS, alerts().preferences().position),
                i -> saveAlerts(o -> o.addProperty("position", ALERT_POSITIONS[i]))));
        card.addView(alertOptionRow("Duration", ALERT_DURATION_LABELS,
                () -> {
                    int seconds = alerts().preferences().durationSeconds;
                    for (int i = 0; i < ALERT_DURATIONS.length; i++) if (ALERT_DURATIONS[i] == seconds) return i;
                    return 1;
                },
                i -> saveAlerts(o -> o.addProperty("durationSeconds", ALERT_DURATIONS[i]))));
        card.addView(alertOptionRow("Quiet hours", new String[] {"Off", "On"},
                () -> quietHours(alerts().preferences().toJson()).get("enabled").getAsBoolean() ? 1 : 0,
                i -> saveAlerts(o -> quietObject(o).addProperty("enabled", i == 1))));
        card.addView(alertOptionRow("Quiet from", HALF_HOURS,
                () -> halfHourIndex(quietHours(alerts().preferences().toJson()), "start"),
                i -> saveAlerts(o -> setQuietTime(o, "start", i))));
        card.addView(alertOptionRow("Quiet until", HALF_HOURS,
                () -> halfHourIndex(quietHours(alerts().preferences().toJson()), "end"),
                i -> saveAlerts(o -> setQuietTime(o, "end", i))));
        TextView note = text("Banners appear only over Remotif Home, the screensaver and this panel — never over "
                + "another app, and never as a system notification. Sound is off in this build.", 13, MUTED, Typeface.NORMAL);
        note.setPadding(dp(4), dp(8), dp(4), dp(4));
        card.addView(note);
        TextView test = button("Test alert");
        test.setOnClickListener(v -> testAlert());
        card.addView(test);
        refreshAlertDetail();
        return card;
    }

    private AlertPreferenceStore.Snapshot alerts() {
        return AlertPreferenceStore.read(this);
    }

    private boolean kindEnabled(String kind) {
        return alerts().preferences().enabledKinds.contains(kind);
    }

    private boolean saveAlerts(java.util.function.Consumer<JsonObject> change) {
        AlertPreferenceStore.Snapshot snapshot = alerts();
        JsonObject object = JsonParser.parseString(snapshot.preferences().toJson()).getAsJsonObject();
        try {
            change.accept(object);
        } catch (RuntimeException invalid) {
            Toast.makeText(this, "That quiet-hours range is empty.", Toast.LENGTH_SHORT).show();
            return false;
        }
        AlertPreferences next;
        try {
            next = AlertPreferences.parse(object.toString());
        } catch (RuntimeException invalid) {
            Toast.makeText(this, "Those notification settings are invalid.", Toast.LENGTH_SHORT).show();
            return false;
        }
        AlertPreferenceStore.Result result = AlertPreferenceStore.compareAndSet(this, snapshot.revision(), next);
        if (!result.ok()) {
            Toast.makeText(this, result.message(), Toast.LENGTH_LONG).show();
            refreshAlertDetail();
            return false;
        }
        refreshAlertDetail();
        return true;
    }

    private void refreshAlertDetail() {
        if (alertDetail == null) return;
        AlertPreferences preferences = alerts().preferences();
        int kinds = preferences.enabledKinds.size();
        alertDetail.setText(preferences.enabled
                ? "On · " + kinds + (kinds == 1 ? " event type" : " event types")
                + " · only while Remotif is visible"
                : "Master off · nothing is queued, fetched or shown");
    }

    private static void setKind(JsonObject object, String kind, boolean on) {
        java.util.TreeSet<String> kinds = new java.util.TreeSet<>();
        JsonArray current = object.has("enabledKinds") ? object.getAsJsonArray("enabledKinds") : new JsonArray();
        for (com.google.gson.JsonElement item : current) if (item.isJsonPrimitive()) kinds.add(item.getAsString());
        if (on) kinds.add(kind); else kinds.remove(kind);
        JsonArray next = new JsonArray();
        for (String value : kinds) next.add(value);
        object.add("enabledKinds", next);
    }

    private static JsonObject quietHours(String canonical) {
        JsonObject object = JsonParser.parseString(canonical).getAsJsonObject();
        com.google.gson.JsonElement quiet = object.get("quietHours");
        if (quiet != null && quiet.isJsonObject()) return quiet.getAsJsonObject();
        JsonObject fallback = new JsonObject();
        fallback.addProperty("enabled", false);
        fallback.addProperty("start", "22:00");
        fallback.addProperty("end", "07:00");
        fallback.addProperty("zone", java.time.ZoneId.systemDefault().getId());
        return fallback;
    }

    private static JsonObject quietObject(JsonObject object) {
        com.google.gson.JsonElement quiet = object.get("quietHours");
        if (quiet != null && quiet.isJsonObject()) return quiet.getAsJsonObject();
        JsonObject created = new JsonObject();
        created.addProperty("enabled", false);
        created.addProperty("start", "22:00");
        created.addProperty("end", "07:00");
        created.addProperty("zone", java.time.ZoneId.systemDefault().getId());
        object.add("quietHours", created);
        return created;
    }

    private static int halfHourIndex(JsonObject quiet, String key) {
        String value = quiet.get(key).getAsString();
        for (int i = 0; i < HALF_HOURS.length; i++) if (HALF_HOURS[i].equals(value)) return i;
        return "end".equals(key) ? 14 : 44;
    }

    private static void setQuietTime(JsonObject object, String key, int halfHour) {
        JsonObject quiet = quietObject(object);
        String other = "start".equals(key) ? quiet.get("end").getAsString() : quiet.get("start").getAsString();
        String next = HALF_HOURS[halfHour];
        if (other.equals(next)) throw new IllegalArgumentException("Empty quiet hours");
        quiet.addProperty(key, next);
    }

    /** Synthetic, visibly labelled, sound-free and independent of the live ledger and baselines. */
    private void testAlert() {
        long now = System.currentTimeMillis();
        AlertPreferences preferences = alerts().preferences();
        AlertEvent preview = new AlertEvent("remotif", "preview", AlertEvent.SUNSET, "preview:" + now,
                now, now, now + AlertEvent.FRESHNESS_MS, 2,
                "Test alert", "Synthetic preview. No real event and no sound.", null);
        if (alertLayer != null) alertLayer.show(preview, preferences, () -> { });
    }

    /** Choice row that updates its value only after the revision-checked save succeeds. */
    private View alertOptionRow(String title, String[] labels, java.util.function.IntSupplier current,
                                java.util.function.IntPredicate pick) {
        LinearLayout row = optionShell(title);
        TextView prev = text("‹", 20, MUTED, Typeface.BOLD);
        TextView value = text(labels[Math.max(0, Math.min(labels.length - 1, current.getAsInt()))],
                16, SOFT, Typeface.BOLD);
        value.setGravity(Gravity.CENTER);
        value.setMinWidth(dp(labelWidth(labels)));
        value.setSingleLine(true);
        TextView next = text("›", 20, MUTED, Typeface.BOLD);
        row.addView(prev);
        row.addView(value, new LinearLayout.LayoutParams(-2, -2));
        row.addView(next);
        java.util.function.IntConsumer move = d -> {
            int index = Math.floorMod(current.getAsInt() + d, labels.length);
            if (pick.test(index)) value.setText(labels[index]);
            else value.setText(labels[Math.max(0, Math.min(labels.length - 1, current.getAsInt()))]);
            com.gathin.tvhome.design.UiSounds.get(this).play("toggle");
        };
        row.setOnClickListener(v -> move.accept(1));
        row.setOnKeyListener((v, keyCode, event) -> {
            if (keyCode != KeyEvent.KEYCODE_DPAD_LEFT && keyCode != KeyEvent.KEYCODE_DPAD_RIGHT) return false;
            if (event.getAction() == KeyEvent.ACTION_DOWN) move.accept(keyCode == KeyEvent.KEYCODE_DPAD_RIGHT ? 1 : -1);
            return true;
        });
        row.setOnFocusChangeListener((v, has) -> {
            prev.setTextColor(has ? MINT : MUTED);
            next.setTextColor(has ? MINT : MUTED);
            value.setTextColor(has ? INK : SOFT);
        });
        return row;
    }

    private int labelWidth(String[] labels) {
        int longest = 0;
        for (String label : labels) longest = Math.max(longest, label.length());
        return Math.min(190, Math.max(92, longest * 9));
    }

    /** A row with a title on the left and its current value on the right. */
    private LinearLayout optionShell(String title) {
        LinearLayout row = new LinearLayout(this);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setFocusable(true);
        row.setPadding(dp(14), dp(6), dp(12), dp(6));
        row.setBackground(focusable(Color.TRANSPARENT, 12));
        TextView label = text(title, 17, INK, Typeface.BOLD);
        label.setSingleLine(true);
        row.addView(label, new LinearLayout.LayoutParams(0, -2, 1f));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.topMargin = dp(2);
        row.setLayoutParams(lp);
        return row;
    }

    /**
     * A choice the remote flips in place: ◀ ▶ step through the values, OK steps forward. Each
     * pick is saved at once; Home re-renders with it when you go back.
     */
    private View optionRow(String title, String[] labels, java.util.function.IntSupplier current,
                           java.util.function.IntConsumer pick) {
        LinearLayout row = optionShell(title);
        TextView prev = text("‹", 20, MUTED, Typeface.BOLD);
        TextView value = text(labels[current.getAsInt()], 16, SOFT, Typeface.BOLD);
        value.setGravity(Gravity.CENTER);
        value.setMinWidth(dp(92));
        value.setSingleLine(true);
        TextView next = text("›", 20, MUTED, Typeface.BOLD);
        row.addView(prev);
        row.addView(value, new LinearLayout.LayoutParams(-2, -2));
        row.addView(next);
        java.util.function.IntConsumer move = d -> {
            int i = Math.floorMod(current.getAsInt() + d, labels.length);
            pick.accept(i);
            value.setText(labels[i]);
            com.gathin.tvhome.design.UiSounds.get(this).play("toggle");
        };
        row.setOnClickListener(v -> move.accept(1));
        row.setOnKeyListener((v, keyCode, event) -> {
            if (keyCode != KeyEvent.KEYCODE_DPAD_LEFT && keyCode != KeyEvent.KEYCODE_DPAD_RIGHT) return false;
            if (event.getAction() == KeyEvent.ACTION_DOWN) move.accept(keyCode == KeyEvent.KEYCODE_DPAD_RIGHT ? 1 : -1);
            return true;
        });
        row.setOnFocusChangeListener((v, has) -> {
            prev.setTextColor(has ? MINT : MUTED);
            next.setTextColor(has ? MINT : MUTED);
            value.setTextColor(has ? INK : SOFT);
        });
        return row;
    }

    /** A row that opens its own screen (OK). */
    private View linkRow(String title, TextView value, Runnable run) {
        LinearLayout row = optionShell(title);
        value.setSingleLine(true);
        value.setEllipsize(android.text.TextUtils.TruncateAt.END);
        value.setMaxWidth(dp(190));
        row.addView(value);
        TextView go = text("  ›", 20, MUTED, Typeface.BOLD);
        row.addView(go);
        row.setOnClickListener(v -> run.run());
        row.setOnFocusChangeListener((v, has) -> go.setTextColor(has ? MINT : MUTED));
        return row;
    }

    /** A free-text option: OK opens the keyboard, Done saves; empty goes back to the default. */
    private View textRow(String title, String key, String current, String hint,
                         java.util.function.Predicate<String> valid, String saved, String savedEmpty) {
        LinearLayout row = optionShell(title);
        row.setFocusable(false);
        row.setBackground(null);
        EditText field = new EditText(this);
        field.setTypeface(outfit);
        field.setSingleLine(true);
        field.setTextSize(TypedValue.COMPLEX_UNIT_SP, 16);
        field.setTextColor(INK);
        field.setHintTextColor(MUTED);
        field.setHint(hint);
        field.setText(current);
        field.setGravity(Gravity.END | Gravity.CENTER_VERTICAL);
        field.setImeOptions(EditorInfo.IME_ACTION_DONE | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        field.setInputType(android.text.InputType.TYPE_CLASS_TEXT | android.text.InputType.TYPE_TEXT_FLAG_CAP_WORDS);
        field.setPadding(dp(14), dp(6), dp(14), dp(6));
        field.setBackground(focusable(0x14F3EDE2, 10));
        field.setOnEditorActionListener((v, id, e) -> {
            String value = field.getText().toString().trim();
            if (!valid.test(value)) {
                Toast.makeText(this, "That doesn't look right.", Toast.LENGTH_SHORT).show();
                return true;
            }
            TvOptions.set(this, key, value);
            Toast.makeText(this, value.isEmpty() ? savedEmpty : saved + value, Toast.LENGTH_SHORT).show();
            return false;
        });
        row.addView(field, new LinearLayout.LayoutParams(dp(210), -2));
        row.setPadding(dp(14), dp(4), dp(0), dp(4));
        return row;
    }

    /** Whose public GitHub activity the design shows: OK opens the keyboard, Done saves. */
    private View githubRow() {
        LinearLayout row = optionShell("GitHub user");
        row.setFocusable(false);
        row.setBackground(null);
        EditText user = new EditText(this);
        user.setTypeface(outfit);
        user.setSingleLine(true);
        user.setTextSize(TypedValue.COMPLEX_UNIT_SP, 16);
        user.setTextColor(INK);
        user.setHintTextColor(MUTED);
        user.setHint("Design's own");
        user.setText(TvOptions.get(this, TvOptions.GITHUB_USER, ""));
        user.setGravity(Gravity.END | Gravity.CENTER_VERTICAL);
        user.setImeOptions(EditorInfo.IME_ACTION_DONE | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        user.setInputType(android.text.InputType.TYPE_CLASS_TEXT | android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        user.setPadding(dp(14), dp(6), dp(14), dp(6));
        user.setBackground(focusable(0x14F3EDE2, 10));
        user.setOnEditorActionListener((v, id, e) -> {
            String name = user.getText().toString().trim();
            if (!name.isEmpty() && !TvOptions.validGithubUser(name)) {
                Toast.makeText(this, "That isn't a GitHub username.", Toast.LENGTH_SHORT).show();
                return true;
            }
            TvOptions.set(this, TvOptions.GITHUB_USER, name);
            Toast.makeText(this, name.isEmpty() ? "GitHub follows the design again" : "GitHub shows " + name,
                    Toast.LENGTH_SHORT).show();
            return false;
        });
        row.addView(user, new LinearLayout.LayoutParams(dp(210), -2));
        row.setPadding(dp(14), dp(4), dp(0), dp(4));
        return row;
    }

    /** One setup row: a status mark, a title, one line of detail and at most one action. */
    private final class Step {
        final TextView mark, title, detail, action;
        boolean done;

        Step(TextView mark, TextView title, TextView detail, TextView action) {
            this.mark = mark;
            this.title = title;
            this.detail = detail;
            this.action = action;
        }

        void set(boolean done, String detailText, boolean actionable) {
            this.done = done;
            ((View) title.getParent().getParent()).setVisibility(done ? View.GONE : View.VISIBLE);
            mark.setText(done ? "✓" : "!");
            mark.setTextColor(done ? MINT : BRASS);
            detail.setText(detailText);
            action.setVisibility(actionable ? View.VISIBLE : View.GONE);
        }
    }

    private Step step(LinearLayout card, String titleText, String actionText, Runnable run) {
        LinearLayout row = new LinearLayout(this);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(0, dp(7), 0, dp(7));
        TextView mark = text("·", 18, MUTED, Typeface.BOLD);
        mark.setGravity(Gravity.CENTER);
        row.addView(mark, new LinearLayout.LayoutParams(dp(26), -2));
        LinearLayout words = new LinearLayout(this);
        words.setOrientation(LinearLayout.VERTICAL);
        TextView title = text(titleText, 19, INK, Typeface.BOLD);
        TextView detail = text("…", 15, MUTED, Typeface.NORMAL);
        words.addView(title);
        words.addView(detail);
        row.addView(words, new LinearLayout.LayoutParams(0, -2, 1f));
        TextView action = button(actionText);
        action.setOnClickListener(v -> run.run());
        action.setVisibility(View.GONE);
        row.addView(action);
        card.addView(row);
        return new Step(mark, title, detail, action);
    }

    private TextView fact(LinearLayout card, String name) {
        LinearLayout row = new LinearLayout(this);
        row.setPadding(0, dp(3), 0, dp(3));
        TextView k = text(name, 15, MUTED, Typeface.BOLD);
        row.addView(k, new LinearLayout.LayoutParams(dp(124), -2));
        TextView v = text("…", 17, INK, Typeface.NORMAL);
        v.setSingleLine(true);
        v.setEllipsize(android.text.TextUtils.TruncateAt.END);
        row.addView(v, new LinearLayout.LayoutParams(0, -2, 1f));
        card.addView(row);
        return v;
    }

    private TextView eyebrow(String s) {
        TextView t = text(s.toUpperCase(Locale.ROOT), 13, MINT, Typeface.BOLD);
        t.setLetterSpacing(0.14f);
        return t;
    }

    private TextView button(String s) {
        TextView b = text(s, 14, INK, Typeface.BOLD);
        b.setFocusable(true);
        b.setPadding(dp(16), dp(8), dp(16), dp(8));
        b.setBackground(focusable(0x26F4ECDF, 999));
        return b;
    }

    private TextView text(String s, int sp, int color, int style) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTypeface(TvType.of(this, style));
        t.setTextColor(color);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp);
        return t;
    }

    /** Fill at rest; mint ring and tint when focused. */
    private StateListDrawable focusable(int rest, int radiusDp) {
        GradientDrawable focused = new GradientDrawable();
        focused.setColor(0x2A7FE8C8);
        focused.setCornerRadius(dp(radiusDp));
        focused.setStroke(dp(2), MINT);
        GradientDrawable normal = new GradientDrawable();
        normal.setColor(rest);
        normal.setCornerRadius(dp(radiusDp));
        StateListDrawable s = new StateListDrawable();
        s.addState(new int[]{android.R.attr.state_focused}, focused);
        s.addState(new int[]{}, normal);
        return s;
    }

    private int dp(float v) {
        return Math.round(v * getResources().getDisplayMetrics().density);
    }

    // ---- entries ------------------------------------------------------------------------------

    /** The design showing now, so the picker row is informative. */
    private String templateSummary() {
        com.gathin.tvhome.design.AppliedDesign.State state =
                com.gathin.tvhome.design.AppliedDesign.state(this);
        if (state.applied != null) {
            try {
                com.google.gson.JsonObject meta = com.google.gson.JsonParser
                        .parseString(state.applied).getAsJsonObject().getAsJsonObject("meta");
                if (meta != null && meta.has("name")) {
                    return "Showing " + meta.get("name").getAsString();
                }
            } catch (RuntimeException ignored) {
            }
        }
        return "Choose a Home from the bundled designs";
    }

    private void audioConsent() {
        if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) {
            open(new Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                    Uri.parse("package:" + getPackageName())));
        } else {
            requestPermissions(new String[]{Manifest.permission.RECORD_AUDIO}, 44);
        }
    }

    @Override
    public void onRequestPermissionsResult(int request, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(request, permissions, results);
        if (request == 44) refreshAudio();
    }

    private void refreshAudio() {
        if (audioDetail == null || audioAction == null) return;
        boolean granted = checkSelfPermission(Manifest.permission.RECORD_AUDIO)
                == PackageManager.PERMISSION_GRANTED;
        audioDetail.setText(granted
                ? "On · output-mix spectrum only; no microphone recording and no audio files."
                : "Off · enable output-mix analysis. Remotif never opens the microphone, records or uploads audio.");
        audioAction.setText(granted ? "Settings" : "Enable");
    }

    /** The saved place, so the row proves the setting took effect. */
    private String weatherSummary() {
        com.gathin.tvhome.core.home.HomeLayout layout = com.gathin.tvhome.core.home.HomeLayout.decode(
                android.provider.Settings.Global.getString(getContentResolver(),
                        com.gathin.tvhome.core.home.HomeLayout.SETTING));
        com.gathin.tvhome.core.home.HomeLayout.Weather weather = layout == null ? null : layout.weather;
        if (weather == null || !weather.enabled) return "Not set";
        return weather.place.isEmpty() ? String.format(java.util.Locale.getDefault(), "%.2f, %.2f",
                weather.latitude, weather.longitude) : weather.place;
    }

    private void loadEntries() {
        entries.clear();
        entries.add(action("Templates", templateSummary(), R.drawable.ic_settings,
                () -> open(new Intent(this, TemplatePickerActivity.class))));
        entries.add(action("Inputs", "Choose an HDMI input", R.drawable.ic_input,
                () -> SystemActions.showInputs(this, query)));
        entries.add(action("Wi-Fi", "Network settings", R.drawable.ic_wifi,
                () -> SystemActions.openWifi(this)));
        entries.add(action("TV settings", "Opens TV settings", R.drawable.ic_settings,
                () -> SystemActions.openSettings(this)));
        entries.add(action("Screensaver", "Opens TV screensaver settings", R.drawable.ic_settings,
                () -> open(new Intent(Settings.ACTION_DREAM_SETTINGS))));
        entries.add(new Entry("Default Home", "Choose the Android Home app",
                getDrawable(R.drawable.brand_mark), this::chooseHome));
        entries.add(new Entry("Phone companion", "Pair a phone with this TV",
                getDrawable(R.drawable.brand_mark), () -> open(new Intent(this, CompanionActivity.class))));
        actionCount = entries.size();
        PackageManager pm = getPackageManager();
        Intent launcher = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LEANBACK_LAUNCHER);
        for (ResolveInfo ri : pm.queryIntentActivities(launcher, 0)) {
            if (getPackageName().equals(ri.activityInfo.packageName)) continue;
            String label = ri.loadLabel(pm).toString();
            ComponentName cn = new ComponentName(ri.activityInfo.packageName, ri.activityInfo.name);
            entries.add(new Entry(label, "App", ri.loadIcon(pm), () -> {
                Intent i = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LEANBACK_LAUNCHER)
                        .setComponent(cn).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                open(i);
            }));
        }
    }

    private Entry action(String label, String hint, int icon, Runnable run) {
        Drawable d = getDrawable(icon).mutate();
        d.setTint(SOFT);
        return new Entry(label, hint, d, run);
    }

    private void render(String q) {
        results.removeAllViews();
        // The first screen is the small set of Remotif actions, not every app.
        // Typing searches both, so app launching stays one query away.
        List<Entry> shown = PanelSearch.normalize(q).isEmpty()
                ? new ArrayList<>(entries.subList(0, Math.min(actionCount, entries.size())))
                : PanelSearch.rank(entries, q);
        if (shown.isEmpty()) {
            TextView none = text("Nothing matches “" + q.trim() + "”. Try an app name or “settings”.",
                    16, MUTED, Typeface.NORMAL);
            none.setPadding(dp(18), dp(14), 0, 0);
            results.addView(none);
            return;
        }
        for (Entry e : shown) results.addView(row(e));
    }

    private View row(Entry e) {
        LinearLayout row = new LinearLayout(this);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setFocusable(true);
        row.setPadding(dp(14), dp(6), dp(16), dp(6));
        row.setBackground(focusable(Color.TRANSPARENT, 14));
        ImageView icon = new ImageView(this);
        icon.setImageDrawable(e.icon);
        icon.setScaleType(ImageView.ScaleType.FIT_CENTER);
        row.addView(icon, new LinearLayout.LayoutParams(dp(e.hint.equals("App") ? 40 : 22), dp(22)));
        TextView label = text(e.label, 20, INK, Typeface.BOLD);
        label.setPadding(dp(16), 0, dp(12), 0);
        label.setSingleLine(true);
        label.setEllipsize(android.text.TextUtils.TruncateAt.END);
        row.addView(label, new LinearLayout.LayoutParams(0, -2, 1f));
        TextView hint = text(e.hint, 16, MUTED, Typeface.NORMAL);
        hint.setSingleLine(true);
        row.addView(hint);
        row.setOnClickListener(v -> e.run.run());
        row.setOnFocusChangeListener((v, has) -> v.setAlpha(has ? 1f : 0.96f));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.topMargin = dp(4);
        row.setLayoutParams(lp);
        return row;
    }

    private void open(Intent intent) {
        try {
            startActivity(intent);
        } catch (RuntimeException err) {
            Toast.makeText(this, "This TV can't open that screen.", Toast.LENGTH_SHORT).show();
        }
    }

    // ---- facts --------------------------------------------------------------------------------

    private void chooseHome() {
        if (getPackageManager().resolveActivity(TvFacts.chooseHomeIntent(), 0) == null) {
            Toast.makeText(this, "This TV has no Home-app screen.", Toast.LENGTH_LONG).show();
            return;
        }
        awaitingHome = true;
        open(TvFacts.chooseHomeIntent());
    }

    private void refreshFacts() {
        Executors.newSingleThreadExecutor().execute(() -> {
            TvFacts f = TvFacts.read(this);
            TvFacts.Storage s = TvFacts.storage(this);
            TvFacts.Motif m = TvFacts.motif(this);
            main.post(() -> {
                show(f, s);
            });
        });
    }

    private void show(TvFacts f, TvFacts.Storage s) {
        boolean homeOk = f.homeStatus.serviceConnected || f.remotifIsHome;
        homeStep.set(homeOk, homeOk
                ? f.homeStatus.routing()
                : (f.homeKeyService ? "Service enabled · connection pending" : "Home opens " + f.defaultHome + " · turn on Remotif under Accessibility"), !homeOk);
        saverStep.set(f.remotifIsScreensaver, f.remotifIsScreensaver ? "Remotif shows when the TV is idle"
                : "Now: " + f.screensaver, !f.remotifIsScreensaver);
        legacyPackage = f.legacyPackage;
        legacyStep.set(f.legacy == null, f.legacy == null ? "No old copy is installed"
                : "Home 2.0 is an old copy that does nothing", f.legacy != null);
        long freeable = s.downloads + s.scene;
        spaceStep.set(freeable < 10_000_000L, mb(s.apk + s.dataTotal())
                + (freeable >= 1_000_000L ? "  ·  " + mb(freeable) + " can go" : ""), freeable >= 10_000_000L);
        boolean all = homeStep.done && saverStep.done && legacyStep.done && spaceStep.done;
        allSet.setVisibility(all ? View.VISIBLE : View.GONE);
        allSet.setText("✓  All set  ·  Home button, screensaver and storage are ready  ·  " + mb(s.apk + s.dataTotal()) + " used");
        allSet.setTextColor(SOFT);
        footnote.setText(f.homeStatus.selection() + " · HOME role: " + f.homeRoleStatus
                + "\n" + f.homeStatus.details() + "\nRemotif " + f.version + (f.debuggable ? " (dev build)" : ""));
        if (awaitingHome) {
            awaitingHome = false;
            Toast.makeText(this, f.homeStatus.receipt(), Toast.LENGTH_LONG).show();
        }
    }

    private void removeLegacy() {
        if (legacyPackage == null) return;
        open(new Intent(Intent.ACTION_DELETE, android.net.Uri.parse("package:" + legacyPackage)));
    }

    private void confirmFreeUp() {
        com.gathin.tvhome.RemotifDialog.show(this, "Free up space?",
                "Removes downloaded design images and old experiment files. Your design, Undo, phone pairing and apps are kept.",
                "Cancel", "Free up", () -> Executors.newSingleThreadExecutor().execute(() -> {
                    long before = TvFacts.storage(this).dataTotal();
                    TvFacts.clearDownloads(this);
                    TvFacts.clearSceneLeftovers(this);
                    long freed = before - TvFacts.storage(this).dataTotal();
                    main.post(() -> {
                        Toast.makeText(this, "Freed " + mb(Math.max(0, freed)), Toast.LENGTH_LONG).show();
                        refreshFacts();
                    });
                }));
    }

    private static String mb(long bytes) {
        return String.format(Locale.ROOT, "%.1f MB", bytes / 1_000_000.0);
    }

    @Override
    public boolean onKeyDown(int keyCode, KeyEvent event) {
        if (keyCode == KeyEvent.KEYCODE_SEARCH) {
            query.requestFocus();
            return true;
        }
        return super.onKeyDown(keyCode, event);
    }

    /** Opens the panel from Home or a design button. */
    public static void open(android.content.Context context) {
        Intent i = new Intent(context, PanelActivity.class);
        if (!(context instanceof Activity)) i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        context.startActivity(i);
    }
}
