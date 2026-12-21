package com.gathin.tvhome.core.canvas;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * The parsed program of a {@code canvas} widget: its constants ({@code props.vars}), its live data
 * ({@code props.data}) and the draw list ({@code props.draw}), with every expression compiled and
 * every name checked. Parsing never throws: problems are collected in {@link #errors} with a
 * path such as {@code draw[3].rect.x}, so a widget with one bad op can still draw the rest and the
 * author can read exactly what to fix. Pure Java, so it is unit-tested without Android.
 *
 * <p>Value fields come in two kinds. <b>Numeric</b> fields ({@code x}, {@code w}, {@code r}, {@code n},
 * {@code from}, ...) take a number or an expression string. <b>Colour and text</b> fields ({@code fill},
 * {@code stroke}, {@code text}, {@code font}, ...) take a literal string (a colour token, {@code #RRGGBB[AA]}
 * or plain text) unless it starts with {@code =}, which makes the rest an expression. Numeric fields also
 * accept a leading {@code =}.
 */
public final class CanvasProgram {
    /** Names every expression can read besides {@code vars}, {@code data} ids and loop variables. */
    public static final List<String> GLOBALS = List.of(
            "w", "h", "t", "dt", "frame", "pi", "tau", "now", "hour", "minute", "second", "ms",
            "day", "month", "year", "weekday", "doy", "dayProgress", "yearProgress", "data", "dataMeta", "audio", "clockFormat");

    public static final int MAX_OPS = 600;
    public static final int MAX_DEPTH = 8;
    public static final int MAX_DATA = 6;

    private static final Set<String> NUMERIC = Set.of(
            "x", "y", "w", "h", "r", "cx", "cy", "x1", "y1", "x2", "y2", "from", "to", "sw", "alpha", "blur",
            "size", "maxw", "tx", "ty", "rot", "sx", "sy", "px", "py", "n");
    private static final Set<String> LITERAL = Set.of("font", "align", "baseline", "cap", "text", "as", "name", "src", "fit", "clipKind");

    private static final Map<String, Set<String>> ALLOWED = new LinkedHashMap<>();
    private static final Map<String, Set<String>> REQUIRED = new LinkedHashMap<>();

    static {
        shape("rect", "x y w h r sw alpha blur fill stroke", "x y w h");
        shape("oval", "x y w h sw alpha blur fill stroke", "x y w h");
        shape("circle", "cx cy r sw alpha blur fill stroke", "cx cy r");
        shape("arc", "cx cy r from to sw cap alpha blur fill stroke", "cx cy r from to");
        shape("line", "x1 y1 x2 y2 sw cap alpha blur stroke", "x1 y1 x2 y2");
        shape("path", "sw alpha blur fill stroke do", "");
        shape("text", "text x y size font align baseline maxw alpha blur fill", "text x y");
        shape("image", "src x y w h alpha fit", "src x y w h");
        shape("group", "tx ty rot sx sy px py alpha clip clipKind do", "do");
        shape("repeat", "n as do", "n do");
        shape("if", "when do else", "when do");
        shape("let", "name value", "name value");
        // Path segments.
        shape("M", "x y", "x y");
        shape("L", "x y", "x y");
        shape("Q", "x1 y1 x y", "x1 y1 x y");
        shape("C", "x1 y1 x2 y2 x y", "x1 y1 x2 y2 x y");
        shape("Z", "", "");
    }

    private static void shape(String kind, String allowed, String required) {
        ALLOWED.put(kind, new HashSet<>(Arrays.asList(("op " + allowed).trim().split("\\s+"))));
        REQUIRED.put(kind, required.isBlank() ? Set.of() : new HashSet<>(Arrays.asList(required.trim().split("\\s+"))));
    }

    private final Set<String> artworkSources = new HashSet<>();

    private static final Set<String> PATH_SEGMENTS = Set.of("M", "L", "Q", "C", "Z", "repeat", "if", "let");

    /** A numeric/colour/text field: a constant or a compiled expression. */
    public static final class Val {
        public final Expr expr;
        public final Object constant;

        Val(Expr expr, Object constant) {
            this.expr = expr;
            this.constant = constant;
        }

        public Object eval(Expr.Env env) {
            return expr != null ? expr.eval(env) : constant;
        }

        public double number(Expr.Env env) {
            return Expr.num(eval(env));
        }

        public String string(Expr.Env env) {
            return Expr.str(eval(env));
        }

        public boolean isConstant() {
            return expr == null || (expr.identifiers.isEmpty() && !expr.readsClock);
        }
    }

    /** A fill or stroke: a colour, or a linear/radial gradient. */
    public static final class Paint {
        public final Val color;
        public final boolean radial;
        public final Val[] geometry;
        public final Val[] stopPositions;
        public final Val[] stopColors;

        Paint(Val color) {
            this.color = color;
            this.radial = false;
            this.geometry = null;
            this.stopPositions = null;
            this.stopColors = null;
        }

        Paint(boolean radial, Val[] geometry, Val[] positions, Val[] colors) {
            this.color = null;
            this.radial = radial;
            this.geometry = geometry;
            this.stopPositions = positions;
            this.stopColors = colors;
        }

        public boolean gradient() {
            return color == null;
        }
    }

    public static final class Op {
        public final String kind;
        public final String path;
        public final Map<String, Val> args = new LinkedHashMap<>();
        public Paint fill, stroke;
        public Val[] clip;
        public List<Op> body = List.of();
        public List<Op> orElse = List.of();
        /** The variable a {@code repeat} or {@code let} defines. */
        public String name;
        /**
         * Draws exactly the same thing every time its list runs: nothing it reads changes with time,
         * data, or the index of an enclosing {@code repeat}. Runs of such ops are recorded once and
         * replayed. Never set on {@code let}, which must always bind.
         */
        public boolean invariant;

        Op(String kind, String path) {
            this.kind = kind;
            this.path = path;
        }

        public Val arg(String key) {
            return args.get(key);
        }
    }

    /** A live data source: fetched JSON, or an inline value. */
    public static final class Data {
        public final String id;
        public final String url;
        public String source;
        public final int everySeconds;
        public final String path;
        public final JsonElement value;

        Data(String id, String url, int everySeconds, String path, JsonElement value) {
            this.id = id;
            this.url = url;
            this.everySeconds = everySeconds;
            this.path = path;
            this.value = value;
        }
    }

    public final Map<String, Val> vars = new LinkedHashMap<>();
    public final Map<String, Data> data = new LinkedHashMap<>();
    public List<Op> draw = List.of();
    public final List<String> errors = new ArrayList<>();
    public int fps = 30;
    private int opCount;

    private CanvasProgram() {}

    public static CanvasProgram parse(JsonObject props) {
        CanvasProgram p = new CanvasProgram();
        if (props == null) {
            p.errors.add("props: missing");
            return p;
        }
        if (props.has("fps") && props.get("fps").isJsonPrimitive()) {
            p.fps = (int) Math.max(0, Math.min(60, Expr.num(Expr.norm(props.get("fps")))));
        }
        Set<String> scope = new HashSet<>(GLOBALS);
        JsonElement dataEl = props.get("data");
        if (dataEl != null && dataEl.isJsonObject()) {
            for (Map.Entry<String, JsonElement> e : dataEl.getAsJsonObject().entrySet()) {
                p.parseData(e.getKey(), e.getValue());
            }
            // Sources are read as data.<id>; a bare id is reported as an unknown name.
        } else if (dataEl != null) {
            p.errors.add("data: must be an object of id -> {url, every} or {value}");
        }
        JsonElement vars = props.get("vars");
        if (vars != null && vars.isJsonObject()) {
            for (Map.Entry<String, JsonElement> e : vars.getAsJsonObject().entrySet()) {
                String path = "vars." + e.getKey();
                if (!validName(e.getKey())) p.errors.add(path + ": not a valid name");
                p.vars.put(e.getKey(), p.value(e.getValue(), path, true, false, scope));
                scope.add(e.getKey());
            }
        } else if (vars != null) {
            p.errors.add("vars: must be an object of name -> value");
        }
        JsonElement draw = props.get("draw");
        if (draw == null || !draw.isJsonArray()) {
            p.errors.add("draw: an array of ops is required");
        } else {
            p.draw = p.ops(draw.getAsJsonArray(), "draw", scope, 0, false);
        }
        p.markInvariant();
        return p;
    }

    // ---- invariance -----------------------------------------------------------------------------

    /** Names whose value changes from frame to frame. {@code w} and {@code h} change only with the size. */
    private static final Set<String> VARYING = Set.of("t", "dt", "frame", "now", "hour", "minute", "second", "ms",
            "day", "month", "year", "weekday", "doy", "dayProgress", "yearProgress", "data", "dataMeta", "audio", "clockFormat");

    private void markInvariant() {
        Set<String> varying = new HashSet<>(VARYING);
        for (Map.Entry<String, Val> v : vars.entrySet()) {
            if (varies(v.getValue(), varying)) varying.add(v.getKey());
        }
        mark(draw, varying, false);
    }

    private static boolean varies(Val v, Set<String> varying) {
        if (v == null || v.expr == null) return false;
        if (v.expr.readsClock) return true;
        for (String name : v.expr.identifiers) if (varying.contains(name)) return true;
        return false;
    }

    private static boolean varies(Paint paint, Set<String> varying) {
        if (paint == null) return false;
        if (!paint.gradient()) return varies(paint.color, varying);
        for (Val[] group : new Val[][]{paint.geometry, paint.stopPositions, paint.stopColors}) {
            for (Val v : group) if (varies(v, varying)) return true;
        }
        return false;
    }

    private static boolean container(Op op) {
        return switch (op.kind) {
            case "group", "repeat", "if", "let" -> true;
            default -> false;
        };
    }

    /** Whether every op of a list draws the same each time the list runs under {@code varying}. */
    private static boolean fixed(List<Op> ops, Set<String> varying, boolean alphaVaries) {
        Set<String> v = varying;
        for (Op op : ops) {
            if (op.kind.equals("let")) {
                if (varies(op.arg("value"), v)) {
                    v = new HashSet<>(v);
                    v.add(op.name);
                }
                continue;
            }
            if (!fixed(op, v, alphaVaries)) return false;
        }
        return true;
    }

    private static boolean fixed(Op op, Set<String> varying, boolean alphaVaries) {
        if (alphaVaries && !container(op)) return false;
        for (Val v : op.args.values()) if (varies(v, varying)) return false;
        if (varies(op.fill, varying) || varies(op.stroke, varying)) return false;
        if (op.clip != null) for (Val v : op.clip) if (varies(v, varying)) return false;
        // A repeat's own index is not varying for the op as a whole: every pass is part of it.
        return fixed(op.body, varying, alphaVaries) && fixed(op.orElse, varying, alphaVaries);
    }

    /**
     * Sets {@link Op#invariant} for caching inside each list. Inside a {@code repeat} the index
     * varies between passes, and under a group whose alpha varies everything drawn varies.
     */
    private static void mark(List<Op> ops, Set<String> varying, boolean alphaVaries) {
        Set<String> v = varying;
        for (Op op : ops) {
            if (op.kind.equals("let")) {
                op.invariant = false;
                if (varies(op.arg("value"), v)) {
                    v = new HashSet<>(v);
                    v.add(op.name);
                }
                continue;
            }
            op.invariant = fixed(op, v, alphaVaries);
            switch (op.kind) {
                case "repeat" -> {
                    Set<String> inner = new HashSet<>(v);
                    if (op.name != null) inner.add(op.name);
                    mark(op.body, inner, alphaVaries);
                }
                case "if" -> {
                    mark(op.body, v, alphaVaries);
                    mark(op.orElse, v, alphaVaries);
                }
                case "group" -> mark(op.body, v, alphaVaries || varies(op.arg("alpha"), v));
                default -> { }
            }
        }
    }

    private static boolean validName(String s) {
        if (s.isEmpty() || !(Character.isLetter(s.charAt(0)) || s.charAt(0) == '_')) return false;
        for (int i = 1; i < s.length(); i++) {
            if (!(Character.isLetterOrDigit(s.charAt(i)) || s.charAt(i) == '_')) return false;
        }
        return !GLOBALS.contains(s) && !s.equals("true") && !s.equals("false") && !s.equals("null");
    }

    private void parseData(String id, JsonElement spec) {
        String path = "data." + id;
        if (!validName(id)) errors.add(path + ": not a valid name");
        if (data.size() >= MAX_DATA) {
            errors.add(path + ": at most " + MAX_DATA + " data sources per widget");
            return;
        }
        if (!spec.isJsonObject()) {
            errors.add(path + ": must be an object");
            return;
        }
        JsonObject o = spec.getAsJsonObject();
        if (o.has("source")) {
            if (!o.get("source").isJsonPrimitive() || !"local_ai_usage".equals(o.get("source").getAsString()) || o.size() != 1) {
                errors.add(path + ".source: use only {source:local_ai_usage}; no URL, inline value or credentials");
                return;
            }
            Data d = new Data(id, null, 0, null, null);
            d.source = "local_ai_usage";
            data.put(id, d);
            return;
        }
        if (o.has("value")) {
            data.put(id, new Data(id, null, 0, null, o.get("value")));
            return;
        }
        String url = o.has("url") && o.get("url").isJsonPrimitive() ? o.get("url").getAsString() : "";
        if (!url.startsWith("https://") || url.length() > 2000) {
            errors.add(path + ".url: an https:// URL is required (public hosts only, no credentials)");
            return;
        }
        int every = o.has("every") ? (int) Expr.num(Expr.norm(o.get("every"))) : 300;
        if (every < 5 || every > 86_400) {
            errors.add(path + ".every: 5 to 86400 seconds");
            every = Math.max(5, Math.min(86_400, every));
        }
        String pick = o.has("path") && o.get("path").isJsonPrimitive() ? o.get("path").getAsString() : null;
        data.put(id, new Data(id, url, every, pick, null));
    }

    private List<Op> ops(JsonArray array, String path, Set<String> scope, int depth, boolean inPath) {
        List<Op> out = new ArrayList<>();
        if (depth > MAX_DEPTH) {
            errors.add(path + ": nested deeper than " + MAX_DEPTH);
            return out;
        }
        Set<String> local = new HashSet<>(scope);
        for (int i = 0; i < array.size(); i++) {
            JsonElement el = array.get(i);
            String here = path + "[" + i + "]";
            if (!el.isJsonObject()) {
                errors.add(here + ": must be an object");
                continue;
            }
            Op op = op(el.getAsJsonObject(), here, local, depth, inPath);
            if (op == null) continue;
            out.add(op);
            if (op.kind.equals("let") && op.name != null) local.add(op.name);
        }
        return out;
    }

    private Op op(JsonObject o, String path, Set<String> scope, int depth, boolean inPath) {
        String kind = o.has("op") && o.get("op").isJsonPrimitive() ? o.get("op").getAsString() : "";
        if (!ALLOWED.containsKey(kind)) {
            errors.add(path + ".op: \"" + kind + "\" is not an op (" + String.join(", ", ALLOWED.keySet()) + ")");
            return null;
        }
        if (inPath && !PATH_SEGMENTS.contains(kind)) {
            errors.add(path + ": " + kind + " cannot appear inside a path (use M L Q C Z, repeat, if, let)");
            return null;
        }
        if (++opCount > MAX_OPS) {
            if (opCount == MAX_OPS + 1) errors.add(path + ": more than " + MAX_OPS + " ops in one widget");
            return null;
        }
        String id = path + "." + kind;
        if (kind.equals("image")) {
            String src = o.has("src") && o.get("src").isJsonPrimitive() && o.get("src").getAsJsonPrimitive().isString() ? o.get("src").getAsString() : "";
            if (!src.equals("artwork:lunar-nearside") && !src.matches("[A-Za-z0-9_-]{1,64}")) errors.add(id + ".src: use a declared source id or artwork:lunar-nearside");
            if (artworkSources.add(src) && artworkSources.size() > 6) errors.add(id + ".src: at most 6 artwork sources per canvas");
            if (o.has("fit") && (!o.get("fit").isJsonPrimitive() || !o.get("fit").getAsJsonPrimitive().isString() || !Set.of("cover", "contain", "stretch").contains(o.get("fit").getAsString()))) errors.add(id + ".fit: cover, contain or stretch");
        }
        if (kind.equals("group") && o.has("clipKind") && (!o.get("clipKind").isJsonPrimitive() || !o.get("clipKind").getAsJsonPrimitive().isString() || !Set.of("rect", "oval").contains(o.get("clipKind").getAsString()))) errors.add(id + ".clipKind: rect or oval");

        Op op = new Op(kind, path);
        Set<String> allowed = ALLOWED.get(kind);
        for (String key : o.keySet()) {
            if (!allowed.contains(key)) errors.add(id + "." + key + ": unknown field for " + kind);
        }
        for (String required : REQUIRED.get(kind)) {
            if (!o.has(required)) errors.add(id + ": missing \"" + required + "\"");
        }
        for (Map.Entry<String, JsonElement> e : o.entrySet()) {
            String key = e.getKey();
            if (key.equals("op") || !allowed.contains(key)) continue;
            switch (key) {
                case "fill" -> op.fill = paint(e.getValue(), id + ".fill", scope);
                case "stroke" -> op.stroke = paint(e.getValue(), id + ".stroke", scope);
                case "clip" -> op.clip = clip(e.getValue(), id + ".clip", scope);
                case "do", "else" -> { /* below */ }
                case "name" -> op.name = literal(e.getValue());
                case "as" -> op.name = literal(e.getValue());
                case "value" -> op.args.put(key, value(e.getValue(), id + ".value", true, false, scope));
                case "when" -> op.args.put(key, value(e.getValue(), id + ".when", true, false, scope));
                default -> {
                    boolean numeric = NUMERIC.contains(key);
                    op.args.put(key, value(e.getValue(), id + "." + key, numeric, !numeric && LITERAL.contains(key), scope));
                }
            }
        }
        if (kind.equals("repeat")) {
            String var = op.name == null ? "i" : op.name;
            if (!validName(var)) errors.add(id + ".as: not a valid name");
            Set<String> inner = new HashSet<>(scope);
            inner.add(var);
            op.name = var;
            op.body = body(o, "do", id, inner, depth, inPath);
        } else if (kind.equals("let")) {
            if (op.name == null || !validName(op.name)) errors.add(id + ".name: not a valid name");
        } else if (kind.equals("if")) {
            op.body = body(o, "do", id, scope, depth, inPath);
            op.orElse = body(o, "else", id, scope, depth, inPath);
        } else if (kind.equals("group")) {
            op.body = body(o, "do", id, scope, depth, inPath);
        } else if (kind.equals("path")) {
            op.body = body(o, "do", id, scope, depth, true);
        }
        return op;
    }

    private List<Op> body(JsonObject o, String key, String id, Set<String> scope, int depth, boolean inPath) {
        JsonElement e = o.get(key);
        if (e == null) return List.of();
        if (!e.isJsonArray()) {
            errors.add(id + "." + key + ": must be an array of ops");
            return List.of();
        }
        return ops(e.getAsJsonArray(), id + "." + key, scope, depth + 1, inPath);
    }

    private static String literal(JsonElement e) {
        return e.isJsonPrimitive() ? e.getAsString() : null;
    }

    private Val[] clip(JsonElement e, String path, Set<String> scope) {
        if (!e.isJsonArray() || e.getAsJsonArray().size() != 4) {
            errors.add(path + ": [x, y, w, h]");
            return null;
        }
        Val[] out = new Val[4];
        for (int i = 0; i < 4; i++) out[i] = value(e.getAsJsonArray().get(i), path + "[" + i + "]", true, false, scope);
        return out;
    }

    private Paint paint(JsonElement e, String path, Set<String> scope) {
        if (e.isJsonPrimitive()) return new Paint(value(e, path, false, true, scope));
        if (!e.isJsonObject()) {
            errors.add(path + ": a colour or a {linear|radial, stops} gradient");
            return null;
        }
        JsonObject o = e.getAsJsonObject();
        boolean radial = o.has("radial");
        JsonElement geo = radial ? o.get("radial") : o.get("linear");
        if (geo == null || !geo.isJsonArray() || geo.getAsJsonArray().size() != (radial ? 3 : 4)) {
            errors.add(path + ": linear is [x1, y1, x2, y2], radial is [cx, cy, r]");
            return null;
        }
        Val[] g = new Val[geo.getAsJsonArray().size()];
        for (int i = 0; i < g.length; i++) g[i] = value(geo.getAsJsonArray().get(i), path + ".geometry[" + i + "]", true, false, scope);
        JsonElement stops = o.get("stops");
        if (stops == null || !stops.isJsonArray() || stops.getAsJsonArray().size() < 2 || stops.getAsJsonArray().size() > 8) {
            errors.add(path + ".stops: 2 to 8 entries of [position, colour]");
            return null;
        }
        int n = stops.getAsJsonArray().size();
        Val[] pos = new Val[n], col = new Val[n];
        for (int i = 0; i < n; i++) {
            JsonElement s = stops.getAsJsonArray().get(i);
            if (!s.isJsonArray() || s.getAsJsonArray().size() != 2) {
                errors.add(path + ".stops[" + i + "]: [position, colour]");
                return null;
            }
            pos[i] = value(s.getAsJsonArray().get(0), path + ".stops[" + i + "][0]", true, false, scope);
            col[i] = value(s.getAsJsonArray().get(1), path + ".stops[" + i + "][1]", false, true, scope);
        }
        return new Paint(radial, g, pos, col);
    }

    /**
     * Compiles one field. {@code numeric}: strings are expressions. {@code literal}: strings are
     * literals unless they start with {@code =}. Anything else defaults to expression handling.
     */
    private Val value(JsonElement e, String path, boolean numeric, boolean literal, Set<String> scope) {
        if (e == null || e.isJsonNull()) return new Val(null, null);
        if (!e.isJsonPrimitive()) {
            errors.add(path + ": must be a number, string or boolean");
            return new Val(null, null);
        }
        if (e.getAsJsonPrimitive().isNumber()) return new Val(null, e.getAsDouble());
        if (e.getAsJsonPrimitive().isBoolean()) return new Val(null, e.getAsBoolean());
        String s = e.getAsString();
        boolean explicit = s.startsWith("=");
        if (literal && !explicit) return new Val(null, s);
        String source = explicit ? s.substring(1) : s;
        try {
            Expr expr = Expr.parse(source);
            for (String name : expr.identifiers) {
                if (!scope.contains(name)) errors.add(path + ": unknown name \"" + name + "\"");
            }
            return new Val(expr, null);
        } catch (Expr.ParseException ex) {
            errors.add(path + ": " + ex.getMessage());
            return new Val(null, numeric ? (Object) 0.0 : "");
        }
    }
}
