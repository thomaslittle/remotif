package com.gathin.tvhome.design.widgets;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BlurMaskFilter;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Picture;
import android.graphics.RadialGradient;
import android.graphics.RectF;
import android.graphics.Shader;
import android.view.View;

import com.gathin.tvhome.core.canvas.CanvasProgram;
import com.gathin.tvhome.core.canvas.CanvasProgram.Op;
import com.gathin.tvhome.core.canvas.CanvasProgram.Val;
import com.gathin.tvhome.core.canvas.Expr;
import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DesignWidget;
import com.gathin.tvhome.design.Style;
import com.gathin.tvhome.design.WidgetDiagnostics;
import com.gathin.tvhome.design.audio.AudioSpectrum;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.time.LocalDateTime;
import java.util.HashMap;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;

/**
 * {@code canvas}: a widget an agent or person defines entirely in the design document. Its
 * {@code props.draw} list (rect, circle, arc, line, path, text, group, repeat, if, let) is compiled
 * once by {@link CanvasProgram} and executed every frame against the clock, its own animation time and
 * live JSON ({@code props.data}); coordinates are canvas units relative to the widget's rect.
 * Documented in docs/designs.md "Canvas widgets".
 *
 * <p>Speed: ops that draw the same every frame ({@link Op#invariant}: nothing they read changes with
 * time, data or a loop index) are recorded once into a {@link Picture} per run and replayed, so a
 * widget pays per frame only for what moves, and its paths keep the identity the GPU caches by.
 *
 * <p>Safety: expressions have no loops or side effects; one frame executes at most {@link #BUDGET} ops
 * and a {@code repeat} at most {@link #MAX_REPEAT}; data fetches go through {@code DesignNet}, which
 * accepts only HTTPS on public hosts. A program with errors still draws the ops that parsed, and every
 * problem is reported to {@code files/diagnostics/widgets.json} for {@code read_shader_diagnostics}.
 */
final class CanvasWidget implements DesignWidget {
    static final int BUDGET = 20_000;
    static final int MAX_REPEAT = 4_000;

    static DesignWidget create(WidgetNode node, Style style, DesignContext ctx) {
        return new CanvasWidget(node, style, ctx);
    }

    private final WidgetNode node;
    private final Style style;
    private final DesignContext ctx;
    private final CanvasProgram program;
    private final CanvasView view;
    /** Immutable between updates: the poll thread publishes a new copy, the draw thread only reads. */
    private volatile JsonObject dataSnap = new JsonObject();
    private final Map<String, JsonObject> dataStatus = new HashMap<>();
    private final Map<String, Bitmap> artwork = new HashMap<>();
    private final java.util.Set<String> artworkSubscribed = new java.util.HashSet<>();
    private final java.util.List<Runnable> feedStops=new java.util.ArrayList<>();
    private final Map<String,com.gathin.tvhome.core.feed.FeedStore.Snapshot> feedSnapshots=new HashMap<>();
    private final Map<String,Long> feedGoodAt=new HashMap<>();
    private final java.util.Set<String> feedParseErrors=new java.util.HashSet<>();
    private boolean started;
    private final boolean audioEnabled;
    private AudioSpectrum.Handle audioHandle;
    private volatile JsonObject audioSnap = AudioSpectrum.json();
    private int generation;
    private long startNanos, lastNanos;
    private long frame;
    private boolean overran;

    private CanvasWidget(WidgetNode node, Style style, DesignContext ctx) {
        this.node = node;
        this.style = style;
        this.ctx = ctx;
        JsonObject props = new JsonObject();
        for (Map.Entry<String, JsonElement> e : com.gathin.tvhome.design.TvOptions.props(ctx.android(), node.typeName(), node.props()).entrySet()) {
            props.add(e.getKey(), e.getValue());
        }
        this.program = CanvasProgram.parse(props);
        this.audioEnabled = style.prop("audio", false);
        JsonObject inline = new JsonObject();
        for (CanvasProgram.Data d : program.data.values()) {
            if (d.value != null) inline.add(d.id, d.value);
        }
        this.dataSnap = inline;
        this.view = new CanvasView(ctx.android());
        report();
    }

    @Override
    public boolean backdropDecoration() {
        return style.prop("backdrop", false);
    }

    @Override
    public View view() {
        return view;
    }

    @Override
    public void start() {
        started = true;
        generation++;
        if (audioEnabled) audioHandle = AudioSpectrum.acquire(ctx.android());
        startNanos = lastNanos = System.nanoTime();
        java.util.Set<String> ids = new java.util.HashSet<>();
        artworkIds(program.draw, ids);
        for (String id : ids) {
            if (Artwork.LUNAR_NEARSIDE.equals(id)) {
                Bitmap bitmap = Artwork.builtin(ctx.android(), id);
                if (bitmap != null) artwork.put(id, bitmap);
            } else if (artworkSubscribed.add(id) && ctx.document().sources().stream().anyMatch(source -> id.equals(source.id()))) {
                ctx.observeSource(id, (bitmap, title, credit) -> {
                    if (started && bitmap != null) { artwork.put(id, bitmap); view.recorded.clear(); report(); view.invalidate(); }
                });
            }
        }

        for (CanvasProgram.Data d : program.data.values()) {
            if ("local_ai_usage".equals(d.source)) {
                readUsage(d);
                ctx.onSecond(() -> { if (started) readUsage(d); });
            }
            if (d.url != null) observeFeed(d, generation);
        }
        report();
        final int rate = program.fps > 0 ? program.fps : (audioEnabled ? 10 : 0);
        if (rate > 0) {
            final int gen = generation;
            ctx.onFrame(rate, () -> {
                if (!started || gen != generation) return;
                if (audioEnabled) {
                    AudioSpectrum.recheck();
                    audioSnap = AudioSpectrum.json();
                }
                view.invalidate();
            });
        } else {
            ctx.onSecond(() -> {
                if (started) view.invalidate();
            });
        }
        view.invalidate();
    }

    @Override
    public void stop() {
        started = false;
        generation++;
        if (audioHandle != null) {
            audioHandle.close();
            audioHandle = null;
        }
        for(Runnable close:feedStops)close.run();
        feedStops.clear();
    }

    private static void artworkIds(List<Op> ops, java.util.Set<String> out) {
        for (Op op : ops) {
            if (op.kind.equals("image") && op.arg("src") != null && op.arg("src").constant instanceof String id) out.add(id);
            artworkIds(op.body, out);
            artworkIds(op.orElse, out);
        }
    }

    // ---- data ---------------------------------------------------------------------------------

    private final Map<String, String> lastUsage = new HashMap<>();
    private void readUsage(CanvasProgram.Data d) {
        String raw = android.provider.Settings.Global.getString(ctx.android().getContentResolver(), "remotif_ai_usage");
        if (java.util.Objects.equals(raw, lastUsage.get(d.id)) && dataSnap.has(d.id)) return;
        lastUsage.put(d.id, raw);
        JsonObject next = dataSnap.deepCopy();
        JsonObject value = new JsonObject();
        try {
            if (raw != null && raw.length() <= 16384) {
                JsonElement parsed = JsonParser.parseString(raw);
                if (parsed.isJsonObject() && parsed.getAsJsonObject().has("schemaVersion") && parsed.getAsJsonObject().get("schemaVersion").getAsInt() == 1) value = parsed.getAsJsonObject();
            }
        } catch (RuntimeException ignored) { /* absent/invalid snapshot means unavailable */ }
        next.add(d.id, value);
        dataSnap = next;
        JsonObject status = new JsonObject();
        status.addProperty("source", "local_ai_usage");
        status.addProperty("ok", value.has("fetchedAt"));
        dataStatus.put(d.id, status);
        report();
        view.invalidate();
    }

    private JsonElement decodeFeed(CanvasProgram.Data d,String body) {
        if(body==null)return null;
        try {JsonElement value=JsonParser.parseString(body);JsonElement picked=d.path==null?value:pick(value,d.path);return picked==null || picked.isJsonNull()?null:picked;}
        catch(RuntimeException invalid){return null;}
    }
    private void observeFeed(CanvasProgram.Data d,int gen) {
        final long[] version={0};
        feedStops.add(ctx.observeFeed(d.url,d.everySeconds*1000L,"canvas:"+d.url.hashCode(),
                body->decodeFeed(d,body)!=null,snapshot->{
            long token=++version[0];
            ctx.io().execute(()-> {
                JsonElement picked=decodeFeed(d,snapshot.body);
                ctx.main().post(()-> {
                    if(!started || gen!=generation || token!=version[0])return;
                    feedSnapshots.put(d.id,snapshot);
                    if(picked!=null) {
                        JsonObject next=dataSnap.deepCopy();next.add(d.id,picked);dataSnap=next;
                        feedGoodAt.put(d.id,snapshot.checkedAt);feedParseErrors.remove(d.id);
                    } else if(snapshot.body!=null)feedParseErrors.add(d.id);
                    reportFeed(d);report();view.invalidate();
                });
            });
        }));
    }
    private String feedState(CanvasProgram.Data d) {
        var snapshot=feedSnapshots.get(d.id);
        if(snapshot==null)return "unavailable";
        if(feedParseErrors.contains(d.id))return feedGoodAt.containsKey(d.id)?"stale":"unavailable";
        return snapshot.state(System.currentTimeMillis(),d.everySeconds*1000L);
    }
    private void reportFeed(CanvasProgram.Data d) {
        var snapshot=feedSnapshots.get(d.id);if(snapshot==null)return;
        JsonObject status=new JsonObject();String state=feedState(d);
        status.addProperty("url",d.url);status.addProperty("ok","fresh".equals(state));status.addProperty("state",state);
        status.addProperty("checkedAt",feedGoodAt.getOrDefault(d.id,0L));status.addProperty("attemptedAt",snapshot.attemptedAt);
        if(snapshot.error!=null)status.addProperty("error",snapshot.error);
        if(feedParseErrors.contains(d.id))status.addProperty("error","Source returned invalid data");
        dataStatus.put(d.id,status);
    }
    private void drawFeedStatus(Canvas c,float w,float h) {
        String state="fresh";long checked=Long.MAX_VALUE;
        for(CanvasProgram.Data d:program.data.values())if(d.url!=null) {
            String next=feedState(d);if("unavailable".equals(next))state=next;
            else if(!"unavailable".equals(state) && "stale".equals(next))state=next;
            checked=Math.min(checked,feedGoodAt.getOrDefault(d.id,0L));
        }
        FeedFreshness.draw(c,w,h,1,ctx,style.font2,style.muted,state,checked==Long.MAX_VALUE?0:checked);
    }

    /** {@code a.b[0].c} into a parsed document; null when it does not lead anywhere. */
    static JsonElement pick(JsonElement root, String path) {
        JsonElement cur = root;
        for (String part : path.split("\\.")) {
            if (part.isEmpty()) continue;
            int bracket = part.indexOf('[');
            String name = bracket >= 0 ? part.substring(0, bracket) : part;
            if (!name.isEmpty()) {
                if (cur == null || !cur.isJsonObject() || !cur.getAsJsonObject().has(name)) return null;
                cur = cur.getAsJsonObject().get(name);
            }
            while (bracket >= 0) {
                int close = part.indexOf(']', bracket);
                if (close < 0) return null;
                try {
                    int i = Integer.parseInt(part.substring(bracket + 1, close).trim());
                    if (cur == null || !cur.isJsonArray() || i < 0 || i >= cur.getAsJsonArray().size()) return null;
                    cur = cur.getAsJsonArray().get(i);
                } catch (NumberFormatException e) {
                    return null;
                }
                bracket = part.indexOf('[', close);
            }
        }
        return cur;
    }

    private void report() {
        JsonObject status = new JsonObject();
        status.addProperty("type", "canvas");
        status.addProperty("ok", program.errors.isEmpty() && !overran);
        com.google.gson.JsonArray errors = new com.google.gson.JsonArray();
        for (String e : program.errors) errors.add(e);
        if (overran) errors.add("frame budget of " + BUDGET + " ops exceeded; drawing was cut short");
        status.add("errors", errors);
        JsonObject data = new JsonObject();
        for (Map.Entry<String, JsonObject> e : dataStatus.entrySet()) data.add(e.getKey(), e.getValue());
        status.add("data", data);
        java.util.Set<String> imageIds = new java.util.HashSet<>();
        artworkIds(program.draw, imageIds);
        JsonObject images = new JsonObject();
        for (String id : imageIds) {
            JsonObject imageStatus = new JsonObject();
            Bitmap bitmap = artwork.get(id);
            imageStatus.addProperty("state", bitmap != null && !bitmap.isRecycled() ? "available" : "unavailable");
            images.add(id, imageStatus);
        }
        status.add("artwork", images);
        if (!imageIds.isEmpty() && artwork.size() < imageIds.size()) status.addProperty("ok", false);
        status.addProperty("ops", program.draw.size());
        WidgetDiagnostics.put(ctx.android(), node.id(), status);
    }

    // ---- drawing ------------------------------------------------------------------------------

    /** Variables of one frame. Loop and {@code let} bindings live in {@link #scope}. */
    private final class Frame implements Expr.Env {
        final Map<String, Object> scope = new HashMap<>();
        double w, h, t, dt;
        LocalDateTime now = LocalDateTime.now();
        long frame;

        @Override
        public Object get(String name) {
            Object bound = scope.get(name);
            if (bound != null) return bound;
            switch (name) {
                case "w": return w;
                case "h": return h;
                case "t": return t;
                case "dt": return dt;
                case "frame": return (double) frame;
                case "pi": return Math.PI;
                case "tau": return Math.PI * 2;
                case "clockFormat": return ctx.clockFormat();
                case "now": return (double) (System.currentTimeMillis() / 1000L);
                case "hour": return (double) now.getHour();
                case "minute": return (double) now.getMinute();
                case "second": return (double) now.getSecond();
                case "ms": return now.getSecond() + now.getNano() / 1e9;
                case "day": return (double) now.getDayOfMonth();
                case "month": return (double) now.getMonthValue();
                case "year": return (double) now.getYear();
                case "weekday": return (double) now.getDayOfWeek().getValue();
                case "doy": return (double) now.getDayOfYear();
                case "dayProgress": return (now.getHour() * 3600 + now.getMinute() * 60 + now.getSecond()) / 86400.0;
                case "yearProgress": return (now.getDayOfYear() - 1 + (now.getHour() / 24.0)) / (now.toLocalDate().isLeapYear() ? 366.0 : 365.0);
                case "data": return dataSnap;
                case "audio": return audioSnap;
                case "dataMeta": {JsonObject meta=new JsonObject();for(var e:dataStatus.entrySet())meta.add(e.getKey(),e.getValue());return meta;}
                default: return null;
            }
        }
    }

    private final class CanvasView extends View {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final RectF rect = new RectF();
        private final Frame env = new Frame();
        private final Map<String, Integer> colors = new HashMap<>();
        /** Recorded runs of invariant ops, keyed by the first op of the run. */
        private final Map<Op, Picture> recorded = new IdentityHashMap<>();
        /** Gradients whose every value is constant, built once. */
        private final Map<CanvasProgram.Paint, Shader> gradients = new IdentityHashMap<>();
        private boolean recording;
        private int executed;
        private double alpha = 1.0;

        CanvasView(Context context) {
            super(context);
            setWillNotDraw(false);
        }

        @Override
        protected void onDraw(Canvas canvas) {
            if (program.draw.isEmpty() || getWidth() == 0 || getHeight() == 0) return;
            float s = ctx.scale();
            long now = System.nanoTime();
            env.w = getWidth() / s;
            env.h = getHeight() / s;
            env.t = (now - startNanos) / 1e9;
            env.dt = (now - lastNanos) / 1e9;
            env.frame = frame++;
            env.now = LocalDateTime.now();
            lastNanos = now;
            executed = 0;
            alpha = 1.0;
            canvas.save();
            canvas.scale(s, s);
            for (Map.Entry<String, Val> v : program.vars.entrySet()) env.scope.put(v.getKey(), v.getValue().eval(env));
            exec(program.draw, canvas);
            drawFeedStatus(canvas,(float)env.w,(float)env.h);
            canvas.restore();
            if (executed > BUDGET && !overran) {
                overran = true;
                report();
            }
        }

        @Override
        protected void onSizeChanged(int w, int h, int oldw, int oldh) {
            recorded.clear();
        }

        private boolean spend() {
            return ++executed <= BUDGET;
        }

        private void exec(List<Op> ops, Canvas c) {
            for (int i = 0; i < ops.size(); i++) {
                Op op = ops.get(i);
                if (op.invariant && !recording) {
                    int end = i + 1;
                    while (end < ops.size() && ops.get(end).invariant) end++;
                    replay(ops, i, end, c);
                    i = end - 1;
                    continue;
                }
                if (!spend()) return;
                run(op, c);
            }
        }

        /** Room for drawing above and left of the widget's origin inside a recording. */
        private static final float ORIGIN = 4096f;

        private void replay(List<Op> ops, int from, int to, Canvas c) {
            Picture picture = recorded.get(ops.get(from));
            if (picture == null) {
                picture = new Picture();
                Canvas rc = picture.beginRecording((int) (ORIGIN * 2), (int) (ORIGIN * 2));
                rc.translate(ORIGIN, ORIGIN);
                recording = true;
                for (int i = from; i < to && spend(); i++) run(ops.get(i), rc);
                recording = false;
                picture.endRecording();
                recorded.put(ops.get(from), picture);
            }
            c.save();
            c.translate(-ORIGIN, -ORIGIN);
            c.drawPicture(picture);
            c.restore();
        }

        private void run(Op op, Canvas c) {
                switch (op.kind) {
                    case "rect" -> {
                        float x = n(op, "x"), y = n(op, "y"), w = n(op, "w"), h = n(op, "h"), r = n(op, "r");
                        draw(op, p -> {
                            if (r > 0) c.drawRoundRect(x, y, x + w, y + h, r, r, p);
                            else c.drawRect(x, y, x + w, y + h, p);
                        });
                    }
                    case "oval" -> {
                        float x = n(op, "x"), y = n(op, "y"), w = n(op, "w"), h = n(op, "h");
                        draw(op, p -> c.drawOval(x, y, x + w, y + h, p));
                    }
                    case "circle" -> {
                        float cx = n(op, "cx"), cy = n(op, "cy"), r = n(op, "r");
                        draw(op, p -> c.drawCircle(cx, cy, Math.max(0, r), p));
                    }
                    case "arc" -> {
                        float cx = n(op, "cx"), cy = n(op, "cy"), r = Math.max(0, n(op, "r"));
                        float from = n(op, "from"), sweep = Math.max(-360, Math.min(360, n(op, "to") - from));
                        rect.set(cx - r, cy - r, cx + r, cy + r);
                        RectF box = new RectF(rect);
                        draw(op, p -> c.drawArc(box, from, sweep, p.getStyle() == Paint.Style.FILL, p));
                    }
                    case "line" -> {
                        float x1 = n(op, "x1"), y1 = n(op, "y1"), x2 = n(op, "x2"), y2 = n(op, "y2");
                        draw(op, p -> c.drawLine(x1, y1, x2, y2, p));
                    }
                    case "path" -> {
                        Path path = new Path();
                        segments(op.body, path);
                        draw(op, p -> c.drawPath(path, p));
                    }
                    case "image" -> image(op, c);
                    case "text" -> text(op, c);
                    case "group" -> group(op, c);
                    case "repeat" -> {
                        int n = (int) Math.max(0, Math.min(MAX_REPEAT, n(op, "n")));
                        Object saved = env.scope.get(op.name);
                        for (int i = 0; i < n && executed <= BUDGET; i++) {
                            env.scope.put(op.name, (double) i);
                            exec(op.body, c);
                        }
                        if (saved == null) env.scope.remove(op.name);
                        else env.scope.put(op.name, saved);
                    }
                    case "if" -> exec(Expr.truthy(op.arg("when").eval(env)) ? op.body : op.orElse, c);
                    case "let" -> env.scope.put(op.name, op.arg("value").eval(env));
                    default -> { }
                }
        }

        private void segments(List<Op> ops, Path path) {
            for (Op op : ops) {
                if (!spend()) return;
                switch (op.kind) {
                    case "M" -> path.moveTo(n(op, "x"), n(op, "y"));
                    case "L" -> path.lineTo(n(op, "x"), n(op, "y"));
                    case "Q" -> path.quadTo(n(op, "x1"), n(op, "y1"), n(op, "x"), n(op, "y"));
                    case "C" -> path.cubicTo(n(op, "x1"), n(op, "y1"), n(op, "x2"), n(op, "y2"), n(op, "x"), n(op, "y"));
                    case "Z" -> path.close();
                    case "repeat" -> {
                        int n = (int) Math.max(0, Math.min(MAX_REPEAT, n(op, "n")));
                        Object saved = env.scope.get(op.name);
                        for (int i = 0; i < n && executed <= BUDGET; i++) {
                            env.scope.put(op.name, (double) i);
                            segments(op.body, path);
                        }
                        if (saved == null) env.scope.remove(op.name);
                        else env.scope.put(op.name, saved);
                    }
                    case "if" -> segments(Expr.truthy(op.arg("when").eval(env)) ? op.body : op.orElse, path);
                    case "let" -> env.scope.put(op.name, op.arg("value").eval(env));
                    default -> { }
                }
            }
        }

        private void image(Op op, Canvas c) {
            if (op.arg("src") == null) return;
            Bitmap bitmap = artwork.get(op.arg("src").string(env));
            if (bitmap == null || bitmap.isRecycled()) return;
            float x=n(op,"x"), y=n(op,"y"), w=n(op,"w"), h=n(op,"h");
            if (w <= 0 || h <= 0) return;
            String fit = op.arg("fit") == null ? "cover" : op.arg("fit").string(env);
            float dw=w, dh=h;
            if (!"stretch".equals(fit)) {
                float scale = "contain".equals(fit) ? Math.min(w/bitmap.getWidth(), h/bitmap.getHeight()) : Math.max(w/bitmap.getWidth(), h/bitmap.getHeight());
                dw=bitmap.getWidth()*scale; dh=bitmap.getHeight()*scale;
            }
            float opacity = (float) (alpha * (op.arg("alpha") == null ? 1 : clamp01(op.arg("alpha").number(env))));
            Paint p = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
            p.setAlpha(Math.round(opacity * 255));
            c.save(); c.clipRect(x,y,x+w,y+h);
            c.drawBitmap(bitmap, null, new RectF(x+(w-dw)/2,y+(h-dh)/2,x+(w+dw)/2,y+(h+dh)/2), p);
            c.restore();
        }

        private void group(Op op, Canvas c) {
            c.save();
            float px = n(op, "px"), py = n(op, "py");
            c.translate(n(op, "tx"), n(op, "ty"));
            float rot = n(op, "rot");
            if (rot != 0) c.rotate(rot, px, py);
            Val sx = op.arg("sx"), sy = op.arg("sy");
            if (sx != null || sy != null) {
                c.scale(sx == null ? 1f : (float) sx.number(env), sy == null ? 1f : (float) sy.number(env), px, py);
            }
            if (op.clip != null) {
                float x = (float) op.clip[0].number(env), y = (float) op.clip[1].number(env);
                float w=(float) op.clip[2].number(env), h=(float) op.clip[3].number(env);
                if (op.arg("clipKind") != null && "oval".equals(op.arg("clipKind").string(env))) {
                    Path clip = new Path(); clip.addOval(x,y,x+w,y+h,Path.Direction.CW); c.clipPath(clip);
                } else c.clipRect(x, y, x+w, y+h);
            }
            double before = alpha;
            if (op.arg("alpha") != null) alpha *= clamp01(op.arg("alpha").number(env));
            exec(op.body, c);
            alpha = before;
            c.restore();
        }

        private void text(Op op, Canvas c) {
            String text = op.arg("text") == null ? "" : op.arg("text").string(env);
            if (text.isEmpty()) return;
            DesignContext.Font font = op.arg("font") != null ? ctx.font(op.arg("font").string(env)) : style.font;
            float size = op.arg("size") != null ? n(op, "size") : style.font.sizePx / ctx.scale();
            if (size <= 0) return;
            String shown = font.apply(text);
            Paint p = paint;
            p.reset();
            p.setAntiAlias(true);
            p.setStyle(Paint.Style.FILL);
            p.setTypeface(font.typeface);
            p.setTextSize(size);
            p.setLetterSpacing(font.tracking);
            float maxw = n(op, "maxw");
            if (maxw > 0) {
                float width = p.measureText(shown);
                if (width > maxw) p.setTextSize(Math.max(1f, size * maxw / width));
            }
            String align = op.arg("align") == null ? "start" : op.arg("align").string(env);
            p.setTextAlign("center".equals(align) ? Paint.Align.CENTER : "end".equals(align) ? Paint.Align.RIGHT : Paint.Align.LEFT);
            float y = n(op, "y");
            String baseline = op.arg("baseline") == null ? "alphabetic" : op.arg("baseline").string(env);
            Paint.FontMetrics m = p.getFontMetrics();
            if ("middle".equals(baseline)) y -= (m.ascent + m.descent) / 2f;
            else if ("top".equals(baseline)) y -= m.ascent;
            else if ("bottom".equals(baseline)) y -= m.descent;
            applyPaint(p, op.fill, op, true);
            float blur = n(op, "blur");
            if (blur > 0) p.setMaskFilter(new BlurMaskFilter(blur, BlurMaskFilter.Blur.NORMAL));
            c.drawText(shown, n(op, "x"), y, p);
        }

        private interface Shape {
            void draw(Paint p);
        }

        /**
         * Draws a shape with the op's fill, then its stroke. A glow ({@code blur}) on a recorded op is
         * a true Gaussian mask, made once; on an op that moves it is a halo of widening strokes, which
         * the GPU draws directly instead of a mask rasterized on the CPU every frame.
         */
        private void draw(Op op, Shape shape) {
            float blur = n(op, "blur");
            if (blur > 0 && !recording) {
                halo(op, shape, blur);
                blur = 0;
            }
            if (op.fill != null) {
                Paint p = paint;
                p.reset();
                p.setAntiAlias(true);
                p.setStyle(Paint.Style.FILL);
                applyPaint(p, op.fill, op, false);
                if (blur > 0) p.setMaskFilter(new BlurMaskFilter(blur, BlurMaskFilter.Blur.NORMAL));
                shape.draw(p);
            }
            if (op.stroke != null) {
                Paint p = paint;
                p.reset();
                p.setAntiAlias(true);
                p.setStyle(Paint.Style.STROKE);
                p.setStrokeWidth(Math.max(0, op.arg("sw") == null ? 1f : n(op, "sw")));
                String cap = op.arg("cap") == null ? "butt" : op.arg("cap").string(env);
                p.setStrokeCap("round".equals(cap) ? Paint.Cap.ROUND : "square".equals(cap) ? Paint.Cap.SQUARE : Paint.Cap.BUTT);
                p.setStrokeJoin(Paint.Join.ROUND);
                applyPaint(p, op.stroke, op, false);
                if (blur > 0) p.setMaskFilter(new BlurMaskFilter(blur, BlurMaskFilter.Blur.NORMAL));
                shape.draw(p);
            }
        }

        private void halo(Op op, Shape shape, float blur) {
            boolean stroked = op.stroke != null;
            CanvasProgram.Paint spec = stroked ? op.stroke : op.fill;
            float base = stroked ? Math.max(0, op.arg("sw") == null ? 1f : n(op, "sw")) : 0f;
            int rings = 5;
            // Widest first; each ring adds the falloff between its reach and the next one in.
            for (int k = rings; k >= 1; k--) {
                float t = k / (float) rings, inner = (k - 1) / (float) rings;
                float step = (float) (Math.exp(-inner * inner * 3.0) - Math.exp(-t * t * 3.0));
                Paint p = paint;
                p.reset();
                p.setAntiAlias(true);
                p.setStyle(Paint.Style.STROKE);
                p.setStrokeWidth(base + 2f * blur * t);
                String cap = op.arg("cap") == null ? "round" : op.arg("cap").string(env);
                p.setStrokeCap("butt".equals(cap) && stroked ? Paint.Cap.BUTT : Paint.Cap.ROUND);
                p.setStrokeJoin(Paint.Join.ROUND);
                applyPaint(p, spec, op, false);
                p.setAlpha(Math.round(p.getAlpha() * 0.55f * step));
                shape.draw(p);
            }
        }

        private void applyPaint(Paint p, CanvasProgram.Paint spec, Op op, boolean fallbackToWidget) {
            double a = alpha * (op.arg("alpha") == null || op.kind.equals("group") ? 1.0 : clamp01(op.arg("alpha").number(env)));
            if (spec == null) {
                p.setColor(withAlpha(style.color, a));
                return;
            }
            if (!spec.gradient()) {
                p.setColor(withAlpha(color(spec.color.string(env)), a));
                return;
            }
            boolean constant = a == 1.0 && constant(spec);
            if (constant && gradients.containsKey(spec)) {
                p.setShader(gradients.get(spec));
                p.setAlpha(255);
                return;
            }
            int n = spec.stopColors.length;
            int[] cols = new int[n];
            float[] pos = new float[n];
            float last = 0;
            for (int i = 0; i < n; i++) {
                cols[i] = withAlpha(color(spec.stopColors[i].string(env)), a);
                last = Math.max(last, (float) clamp01(spec.stopPositions[i].number(env)));
                pos[i] = last;
            }
            Val[] g = spec.geometry;
            Shader shader = spec.radial
                    ? new RadialGradient((float) g[0].number(env), (float) g[1].number(env), Math.max(0.001f, (float) g[2].number(env)), cols, pos, Shader.TileMode.CLAMP)
                    : new LinearGradient((float) g[0].number(env), (float) g[1].number(env), (float) g[2].number(env), (float) g[3].number(env), cols, pos, Shader.TileMode.CLAMP);
            if (constant) gradients.put(spec, shader);
            p.setShader(shader);
            p.setAlpha(255);
        }

        private boolean constant(CanvasProgram.Paint spec) {
            for (Val[] group : new Val[][]{spec.geometry, spec.stopPositions, spec.stopColors}) {
                for (Val v : group) if (!v.isConstant()) return false;
            }
            return true;
        }

        private int color(String token) {
            Integer hit = colors.get(token);
            if (hit == null) {
                hit = ctx.color(token, Color.WHITE);
                if (colors.size() < 256) colors.put(token, hit);
            }
            return hit;
        }

        private float n(Op op, String key) {
            Val v = op.arg(key);
            return v == null ? 0f : (float) v.number(env);
        }
    }

    private static double clamp01(double v) {
        return Math.max(0, Math.min(1, v));
    }

    private static int withAlpha(int color, double a) {
        int base = Color.alpha(color);
        return (color & 0x00FFFFFF) | ((int) Math.round(base * clamp01(a)) << 24);
    }
}
