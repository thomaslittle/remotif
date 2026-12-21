package com.gathin.tvhome.design;

import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioManager;
import android.media.SoundPool;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.util.Log;

import com.gathin.tvhome.core.doc.ThemeDocument;
import com.gathin.tvhome.core.doc.SoundBindings;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonPrimitive;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.HashMap;
import java.util.Map;
import java.util.Random;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Per-design UI sounds (docs/designs.md "UI sounds"). A design's root {@code sounds} object names a
 * recipe per event; recipes are synthesized here, written once to the cache as WAV, and preloaded
 * into one {@link SoundPool} on the sonification stream, so they follow the TV's volume and mute.
 * A recipe with {@code file} plays that staged sound from the media folder instead (stage_media),
 * falling back to the recipe's other fields, else the default set, when the file is missing. The TV's own options ({@link TvOptions#SOUNDS}, {@link TvOptions#SOUND_VOLUME})
 * override the design's on/off and volume.
 */
public final class UiSounds {
    public static final String[] EVENTS = {"focus", "select", "launch", "open", "close", "toggle"};
    /** Built-in recipes by name; a recipe object may start from one with {@code preset}. */
    static final Map<String, String> PRESETS = new java.util.LinkedHashMap<>();
    /** The default set: event to preset. */
    static final Map<String, String> DEFAULT_SET = new HashMap<>();

    static {
        PRESETS.put("tick", "{wave:'sine',pitch:2600,pitchEnd:2000,ms:32,gain:0.32,layers:[{wave:'noise',bright:0.95,ms:7,gain:0.16}]}");
        PRESETS.put("softtick", "{wave:'sine',pitch:1900,pitchEnd:1650,ms:42,attackMs:2,gain:0.22,layers:[{wave:'noise',bright:0.7,ms:6,gain:0.06}]}");
        PRESETS.put("click", "{wave:'triangle',pitch:1500,pitchEnd:1100,ms:55,gain:0.5,layers:[{wave:'noise',bright:1,ms:12,gain:0.3}]}");
        PRESETS.put("crisp", "{wave:'sine',pitch:2400,pitchEnd:2250,ms:85,gain:0.42,echo:0.12,layers:[{wave:'triangle',pitch:1200,ms:60,gain:0.25},{wave:'noise',bright:1,ms:9,gain:0.42}]}");
        PRESETS.put("pop", "{wave:'sine',pitch:650,pitchEnd:1150,ms:70,gain:0.5}");
        PRESETS.put("blip", "{wave:'square',pitch:880,pitchEnd:1320,ms:60,gain:0.22}");
        PRESETS.put("thud", "{wave:'sine',pitch:170,pitchEnd:55,ms:170,gain:0.75}");
        PRESETS.put("chime", "{wave:'glass',pitch:1320,grains:1,ms:650,gain:0.45,echo:0.2}");
        PRESETS.put("whoosh", "{wave:'noise',bright:0.08,brightEnd:0.55,ms:420,attackMs:170,gain:0.5,layers:[{wave:'sine',pitch:300,pitchEnd:720,ms:380,attackMs:150,gain:0.18}]}");
        PRESETS.put("whooshdown", "{wave:'noise',bright:0.5,brightEnd:0.05,ms:360,attackMs:25,gain:0.45,layers:[{wave:'sine',pitch:780,pitchEnd:320,ms:320,attackMs:20,gain:0.15}]}");
        PRESETS.put("shatter", "{wave:'noise',bright:0.85,brightEnd:0.3,ms:260,attackMs:2,gain:0.45,layers:[{wave:'glass',pitch:3200,grains:18,ms:760,gain:0.5,echo:0.3},{wave:'noise',bright:0.06,brightEnd:0.4,ms:620,attackMs:240,gain:0.3}]}");
        DEFAULT_SET.put("focus", "tick");
        DEFAULT_SET.put("select", "click");
        DEFAULT_SET.put("launch", "whoosh");
        DEFAULT_SET.put("open", "shatter");
        DEFAULT_SET.put("close", "whooshdown");
        DEFAULT_SET.put("toggle", "blip");
    }

    private static final String TAG = "RemotifSound";
    private static final int RATE = 44100;
    /** stage_media's limit for a sound; bigger files are ignored. */
    private static final long MAX_FILE = 512 * 1024;
    private static UiSounds instance;

    public static synchronized UiSounds get(Context context) {
        if (instance == null) instance = new UiSounds(context.getApplicationContext());
        return instance;
    }

    private final Context app;
    private final AudioManager audio;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final ExecutorService worker = Executors.newSingleThreadExecutor(r -> new Thread(r, "remotif-sounds"));
    /** The design's root sounds object, or null when the design has none. */
    private JsonObject design;
    private SoundPool pool;
    private String loadedKey;
    private final Map<String, Integer> samples = new HashMap<>();
    private final Map<Integer, Boolean> ready = new HashMap<>();
    /** Per-event volume for staged files (their recipe's gain); synthesized sounds bake gain in. */
    private final Map<String, Float> gains = new HashMap<>();
    private long lastFocus;

    private UiSounds(Context app) {
        this.app = app;
        this.audio = (AudioManager) app.getSystemService(Context.AUDIO_SERVICE);
    }

    /** The active design's sounds; preloads them when they are on. Main thread. */
    public void configure(ThemeDocument doc) {
        JsonElement raw = doc == null ? null : doc.extra().get("sounds");
        design = raw != null && raw.isJsonObject() ? raw.getAsJsonObject() : null;
        if (enabled()) load(); else release();
    }

    /** On: the TV option when set, else the design's {@code sounds} (absent means off). */
    public boolean enabled() {
        String option = TvOptions.get(app, TvOptions.SOUNDS, "design");
        if (option.equals("on")) return true;
        if (option.equals("off")) return false;
        return design != null && DetailSpec.bool(design, "enabled", true);
    }

    /** 0-1: the TV option when set, else the design's {@code volume} (default 0.6). */
    public float volume() {
        int option = TvOptions.getInt(app, TvOptions.SOUND_VOLUME, 0);
        if (option > 0) return Math.min(100, option) / 100f;
        double v = design == null || !design.has("volume") || !design.get("volume").isJsonPrimitive()
                ? 0.6 : design.get("volume").getAsDouble();
        return (float) Math.max(0, Math.min(1, v));
    }

    /** Plays {@code event} from the active set (main thread). */
    public void play(String event) { play(event, null); }

    public boolean suppressSelect(String widget) { return SoundBindings.suppressSelect(design, widget); }

    /** Widget/action overrides resolve before the design-wide event. */
    public void play(String event, String widget) {
        if (!enabled()) return;
        if (pool == null || !key().equals(loadedKey)) {
            load();
            return;
        }
        long now = SystemClock.uptimeMillis();
        if (event.equals("focus")) {
            // Held d-pad: at most one tick per 45 ms.
            if (now - lastFocus < 45) return;
            lastFocus = now;
        }
        String binding = SoundBindings.hasOverride(design, event, widget) ? SoundBindings.key(event, widget) : event;
        Integer id = samples.get(binding);
        if (id == null || !Boolean.TRUE.equals(ready.get(id))) return;
        if (muted()) {
            Log.i(TAG, "muted: skip " + event);
            return;
        }
        Float gain = gains.get(binding);
        float v = volume() * (gain == null ? 1f : gain);
        int stream = pool.play(id, v, v, 1, 0, 1f);
        Log.i(TAG, "play " + binding + (gain == null ? "" : " (file)") + " vol=" + v + " stream=" + stream);
    }

    /**
     * Plays a recipe (or the active set's {@code event} when recipe is null) once without changing
     * anything; MCP preview_sound. Ignores the on/off switch so a preview is always heard.
     */
    public void preview(String event, JsonElement recipe) { preview(event, recipe, null); }

    public void preview(String event, JsonElement recipe, String widget) {
        JsonObject r = recipe != null ? resolve(recipe) : event != null ? resolve(SoundBindings.entry(design, event, widget, fallbacks())) : null;
        if (r == null) {
            Log.i(TAG, "preview: nothing to play");
            return;
        }
        worker.execute(() -> {
            Source src = source(event, r);
            if (src == null) {
                Log.i(TAG, "preview: nothing to play");
                return;
            }
            File f = src.file;
            float v = volume() * src.gain;
            main.post(() -> {
                SoundPool p = new SoundPool.Builder().setMaxStreams(1).setAudioAttributes(attributes()).build();
                p.setOnLoadCompleteListener((sp, id, status) -> {
                    int stream = status == 0 ? sp.play(id, v, v, 1, 0, 1f) : 0;
                    Log.i(TAG, "preview " + (event == null ? "recipe" : event) + " " + src.what + " vol=" + v
                            + " stream=" + stream + (muted() ? " (TV muted)" : ""));
                    main.postDelayed(sp::release, 3000);
                });
                p.load(f.getPath(), 1);
            });
        });
    }

    public void release() {
        if (pool != null) pool.release();
        pool = null;
        loadedKey = null;
        samples.clear();
        ready.clear();
        gains.clear();
    }

    private boolean muted() {
        return audio != null && (audio.isStreamMute(AudioManager.STREAM_MUSIC) || audio.isStreamMute(AudioManager.STREAM_SYSTEM)
                || audio.getStreamVolume(AudioManager.STREAM_SYSTEM) == 0);
    }

    private static AudioAttributes attributes() {
        return new AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_ASSISTANCE_SONIFICATION)
                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                .build();
    }

    private Map<String, String> fallbacks() {
        return SoundBindings.fallbacks(design, "on".equals(TvOptions.get(app, TvOptions.SOUNDS, "design")), DEFAULT_SET);
    }

    /** A preset name or a recipe object (optionally starting from {@code preset}); null for none. */
    static JsonObject resolve(JsonElement e) {
        if (e == null || e.isJsonNull()) return null;
        if (e.isJsonPrimitive()) {
            String name = e.getAsString();
            String json = PRESETS.get(name);
            return json == null ? null : com.google.gson.JsonParser.parseString(json).getAsJsonObject();
        }
        if (!e.isJsonObject()) return null;
        JsonObject o = e.getAsJsonObject();
        JsonObject base = o.has("preset") ? resolve(o.get("preset")) : null;
        JsonObject out = base == null ? new JsonObject() : base;
        for (Map.Entry<String, JsonElement> m : o.entrySet()) {
            if (!m.getKey().equals("preset")) out.add(m.getKey(), m.getValue());
        }
        return out;
    }

    /** Changes when the set or a staged file it names changes (staged later, replaced, deleted). */
    private String key() {
        StringBuilder b = new StringBuilder();
        for (Map.Entry<String, JsonElement> binding : SoundBindings.entries(design, fallbacks()).entrySet()) {
            JsonElement e = binding.getValue();
            b.append(binding.getKey()).append('=').append(e);
            if (e.isJsonObject() && e.getAsJsonObject().has("file")) {
                File f = staged(DetailSpec.str(e.getAsJsonObject(), "file", ""));
                if (f != null) b.append('@').append(f.length()).append(':').append(f.lastModified());
            }
            b.append('|');
        }
        return b.toString();
    }

    /** A staged sound in the media folder, or null when the name is invalid or the file absent or too big. */
    private File staged(String name) {
        if (!name.matches("[a-z0-9][a-z0-9._-]{0,63}\\.(wav|ogg|mp3)")) return null;
        File dir = app.getExternalFilesDir(null);
        File f = new File(dir == null ? new File(app.getFilesDir(), "media") : new File(dir, "media"), name);
        return f.isFile() && f.length() > 0 && f.length() <= MAX_FILE ? f : null;
    }

    /** What one event plays: a file, its volume factor, and how it was chosen (for the log). */
    private static final class Source {
        final File file;
        final float gain;
        final String what;
        Source(File file, float gain, String what) {
            this.file = file;
            this.gain = gain;
            this.what = what;
        }
    }

    /**
     * The staged file when the recipe names one that is present, else the synthesized recipe
     * without it, else (a bare file entry) the default set's sound for the event. Worker thread.
     */
    private Source source(String event, JsonObject r) {
        if (!r.has("file")) return new Source(file(r), 1f, "synth");
        String name = DetailSpec.str(r, "file", "");
        File f = staged(name);
        if (f != null) return new Source(f, (float) num(r, "gain", 1, 0, 1), "file " + name);
        JsonObject rest = r.deepCopy();
        rest.remove("file");
        rest.remove("gain");
        JsonObject fallback = rest.size() > 0 ? r.deepCopy() : event == null ? null : resolve(new JsonPrimitive(DEFAULT_SET.get(event)));
        if (fallback == null) {
            Log.w(TAG, "sound file " + name + " is not staged");
            return null;
        }
        fallback.remove("file");
        Log.w(TAG, "sound file " + name + " is not staged; " + (event == null ? "the preview" : event) + " plays its synthesized fallback");
        return new Source(file(fallback), 1f, "fallback for " + name);
    }

    private void load() {
        String k = key();
        if (pool != null && k.equals(loadedKey)) return;
        release();
        loadedKey = k;
        SoundPool p = new SoundPool.Builder().setMaxStreams(4).setAudioAttributes(attributes()).build();
        pool = p;
        long started = SystemClock.uptimeMillis();
        p.setOnLoadCompleteListener((sp, id, status) -> {
            if (sp != pool) return;
            ready.put(id, status == 0);
            if (ready.size() == samples.size()) {
                Log.i(TAG, "loaded " + samples.size() + " sounds in " + (SystemClock.uptimeMillis() - started)
                        + " ms, volume " + volume());
            }
        });
        Map<String, JsonObject> recipes = new HashMap<>();
        for (Map.Entry<String, JsonElement> binding : SoundBindings.entries(design, fallbacks()).entrySet()) {
            JsonObject r = resolve(binding.getValue());
            if (r != null) recipes.put(binding.getKey(), r);
        }
        worker.execute(() -> {
            Map<String, Source> sources = new HashMap<>();
            for (Map.Entry<String, JsonObject> e : recipes.entrySet()) {
                Source src = source(SoundBindings.event(e.getKey()), e.getValue());
                if (src != null) sources.put(e.getKey(), src);
            }
            main.post(() -> {
                if (p != pool) return;
                for (Map.Entry<String, Source> e : sources.entrySet()) {
                    samples.put(e.getKey(), p.load(e.getValue().file.getPath(), 1));
                    if (e.getValue().what.startsWith("file")) {
                        gains.put(e.getKey(), e.getValue().gain);
                        Log.i(TAG, e.getKey() + " uses " + e.getValue().what);
                    }
                }
            });
        });
    }

    // ---- synthesis ----------------------------------------------------------------------------

    /** The recipe's WAV in the cache, rendered once per distinct recipe. Worker thread. */
    private File file(JsonObject recipe) {
        File dir = new File(app.getCacheDir(), "ui-sounds");
        if (!dir.isDirectory() && !dir.mkdirs()) Log.w(TAG, "no cache dir");
        File f = new File(dir, hash(recipe.toString()) + ".wav");
        if (f.isFile()) return f;
        float[] pcm = render(recipe, new Random(recipe.toString().hashCode()));
        try (FileOutputStream out = new FileOutputStream(f)) {
            out.write(wav(pcm));
        } catch (IOException e) {
            Log.w(TAG, "could not write " + f, e);
        }
        return f;
    }

    private static String hash(String s) {
        try {
            byte[] d = MessageDigest.getInstance("SHA-1").digest(s.getBytes(java.nio.charset.StandardCharsets.UTF_8));
            StringBuilder b = new StringBuilder();
            for (int i = 0; i < 10; i++) b.append(String.format("%02x", d[i]));
            return b.toString();
        } catch (NoSuchAlgorithmException e) {
            return Integer.toHexString(s.hashCode());
        }
    }

    private static double num(JsonObject o, String key, double fallback, double min, double max) {
        JsonElement e = o.get(key);
        double v = e != null && e.isJsonPrimitive() && e.getAsJsonPrimitive().isNumber() ? e.getAsDouble() : fallback;
        return Double.isFinite(v) ? Math.max(min, Math.min(max, v)) : fallback;
    }

    /** One recipe and its layers mixed, soft-clipped. */
    static float[] render(JsonObject r, Random random) {
        float[] out = new float[(int) (RATE * 2.0)];
        int used = layer(r, out, random);
        JsonElement layers = r.get("layers");
        if (layers != null && layers.isJsonArray()) {
            int n = 0;
            for (JsonElement l : layers.getAsJsonArray()) {
                if (l.isJsonObject() && n++ < 6) used = Math.max(used, layer(l.getAsJsonObject(), out, random));
            }
        }
        float[] trimmed = new float[used];
        for (int i = 0; i < used; i++) trimmed[i] = (float) Math.tanh(out[i] * 1.2) / (float) Math.tanh(1.2);
        return trimmed;
    }

    /** Adds one layer into {@code out}; returns the samples it covers. */
    private static int layer(JsonObject r, float[] out, Random random) {
        String wave = DetailSpec.str(r, "wave", "sine");
        double ms = num(r, "ms", 60, 4, 1500);
        double attack = num(r, "attackMs", 1, 0, ms * 0.9) / 1000.0;
        double dur = ms / 1000.0;
        double gain = num(r, "gain", 0.5, 0, 1);
        double pitch = num(r, "pitch", 1000, 30, 12000);
        double pitchEnd = num(r, "pitchEnd", pitch, 30, 12000);
        double bright = num(r, "bright", 0.6, 0, 1);
        double brightEnd = num(r, "brightEnd", bright, 0, 1);
        double echo = num(r, "echo", 0, 0, 0.8);
        int grains = (int) num(r, "grains", 12, 1, 40);
        int n = Math.min(out.length, (int) (dur * RATE));
        double decay = Math.log(1000) / Math.max(0.004, dur - attack);
        float[] buf = new float[n];
        if (wave.equals("glass")) {
            // Struck glass: grains of inharmonic partials at random pitches, scattered over the first third.
            for (int g = 0; g < grains; g++) {
                double start = grains == 1 ? 0 : random.nextDouble() * dur * 0.35;
                double f = grains == 1 ? pitch : pitch * (0.6 + random.nextDouble() * 1.6);
                double len = grains == 1 ? dur : 0.06 + random.nextDouble() * 0.22;
                double amp = (grains == 1 ? 1 : 0.35 + random.nextDouble() * 0.65) / Math.sqrt(grains);
                int s0 = (int) (start * RATE), s1 = Math.min(n, s0 + (int) (len * RATE));
                double k = Math.log(1000) / len;
                for (int i = s0; i < s1; i++) {
                    double t = (i - s0) / (double) RATE;
                    double env = Math.exp(-k * t) * Math.min(1, t / 0.0015);
                    double w = 2 * Math.PI * f * t;
                    buf[i] += (float) (amp * env * (Math.sin(w) + 0.5 * Math.sin(2.76 * w) + 0.25 * Math.sin(5.4 * w) + 0.12 * Math.sin(8.93 * w)) / 1.87);
                }
            }
        } else {
            double phase = 0, lp = 0;
            for (int i = 0; i < n; i++) {
                double t = i / (double) RATE, u = t / dur;
                double env = t < attack ? t / attack : Math.exp(-decay * (t - attack));
                double f = pitch * Math.pow(pitchEnd / pitch, u);
                phase += 2 * Math.PI * f / RATE;
                double s;
                switch (wave) {
                    case "triangle" -> s = 2 / Math.PI * Math.asin(Math.sin(phase));
                    case "square" -> s = Math.tanh(3 * Math.sin(phase)) * 0.7;
                    case "noise" -> {
                        double b = bright + (brightEnd - bright) * u;
                        double c = Math.max(0.005, b * b);
                        lp += c * ((random.nextDouble() * 2 - 1) - lp);
                        s = lp * (1.2 / Math.sqrt(c + 0.02));
                    }
                    default -> s = Math.sin(phase);
                }
                buf[i] = (float) (s * env);
            }
        }
        int total = n;
        if (echo > 0) {
            // Two short taps read as a small glassy room.
            int d1 = (int) (0.037 * RATE), d2 = (int) (0.061 * RATE);
            total = Math.min(out.length, n + d2 * 4);
            float[] wet = new float[total];
            for (int i = 0; i < total; i++) {
                float dry = i < n ? buf[i] : 0;
                float w = dry;
                if (i >= d1) w += (float) (echo * 0.6 * wet[i - d1]);
                if (i >= d2) w += (float) (echo * 0.4 * wet[i - d2]);
                wet[i] = w;
            }
            buf = wet;
        }
        for (int i = 0; i < Math.min(total, buf.length); i++) out[i] += (float) (gain * buf[i]);
        return Math.min(total, buf.length);
    }

    /** 16-bit mono PCM WAV. */
    private static byte[] wav(float[] pcm) {
        ByteBuffer b = ByteBuffer.allocate(44 + pcm.length * 2).order(ByteOrder.LITTLE_ENDIAN);
        b.put("RIFF".getBytes()).putInt(36 + pcm.length * 2).put("WAVE".getBytes());
        b.put("fmt ".getBytes()).putInt(16).putShort((short) 1).putShort((short) 1).putInt(RATE).putInt(RATE * 2)
                .putShort((short) 2).putShort((short) 16);
        b.put("data".getBytes()).putInt(pcm.length * 2);
        for (float v : pcm) b.putShort((short) Math.round(Math.max(-1, Math.min(1, v)) * 32000));
        return b.array();
    }
}
