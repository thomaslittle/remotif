package com.gathin.tvhome.core.canvas;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;

import java.time.Instant;
import java.time.ZoneId;
import java.time.format.DateTimeFormatter;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;
import java.util.function.Function;

/** The fixed function library of {@link Expr}. The table is mirrored in {@code tvadb::canvas}. */
final class Functions {
    private Functions() {}

    static final class Fn {
        final String name;
        final int min, max;
        final Function<Object[], Object> impl;

        Fn(String name, int min, int max, Function<Object[], Object> impl) {
            this.name = name;
            this.min = min;
            this.max = max;
            this.impl = impl;
        }

        Object apply(Object[] args) {
            return impl.apply(args);
        }
    }

    private static final Map<String, Fn> TABLE = new HashMap<>();

    /** Every function name with its arity, for the parity test against schema/canvas/functions.json. */
    static Map<String, int[]> arities() {
        Map<String, int[]> out = new java.util.TreeMap<>();
        TABLE.forEach((k, v) -> out.put(k, new int[]{v.min, v.max}));
        return out;
    }

    static Fn get(String name) {
        return TABLE.get(name);
    }

    private static void def(String name, int min, int max, Function<Object[], Object> impl) {
        TABLE.put(name, new Fn(name, min, max, impl));
    }

    private static void math1(String name, java.util.function.DoubleUnaryOperator f) {
        def(name, 1, 1, a -> f.applyAsDouble(Expr.num(a[0])));
    }

    private static double n(Object[] a, int i) {
        return Expr.num(a[i]);
    }

    static {
        math1("abs", Math::abs);
        math1("floor", Math::floor);
        math1("ceil", Math::ceil);
        math1("sqrt", v -> v < 0 ? 0 : Math.sqrt(v));
        math1("exp", Math::exp);
        math1("log", v -> v <= 0 ? 0 : Math.log(v));
        math1("sin", Math::sin);
        math1("cos", Math::cos);
        math1("tan", Math::tan);
        math1("asin", v -> Math.asin(Math.max(-1, Math.min(1, v))));
        math1("acos", v -> Math.acos(Math.max(-1, Math.min(1, v))));
        math1("atan", Math::atan);
        math1("sign", Math::signum);
        math1("fract", v -> v - Math.floor(v));
        math1("rad", Math::toRadians);
        math1("deg", Math::toDegrees);
        def("round", 1, 2, a -> {
            if (a.length == 1) return (double) Math.round(n(a, 0));
            double k = Math.pow(10, Math.max(0, Math.min(8, n(a, 1))));
            return Math.round(n(a, 0) * k) / k;
        });
        def("atan2", 2, 2, a -> Math.atan2(n(a, 0), n(a, 1)));
        def("pow", 2, 2, a -> {
            double r = Math.pow(n(a, 0), n(a, 1));
            return Double.isNaN(r) || Double.isInfinite(r) ? 0.0 : r;
        });
        def("min", 2, 6, a -> {
            double m = n(a, 0);
            for (int i = 1; i < a.length; i++) m = Math.min(m, n(a, i));
            return m;
        });
        def("max", 2, 6, a -> {
            double m = n(a, 0);
            for (int i = 1; i < a.length; i++) m = Math.max(m, n(a, i));
            return m;
        });
        def("clamp", 3, 3, a -> Math.max(n(a, 1), Math.min(n(a, 2), n(a, 0))));
        def("lerp", 3, 3, a -> n(a, 0) + (n(a, 1) - n(a, 0)) * n(a, 2));
        def("map", 5, 5, a -> {
            double span = n(a, 2) - n(a, 1);
            return span == 0 ? n(a, 3) : n(a, 3) + (n(a, 4) - n(a, 3)) * ((n(a, 0) - n(a, 1)) / span);
        });
        def("smoothstep", 3, 3, a -> {
            double span = n(a, 1) - n(a, 0);
            double t = span == 0 ? 0 : Math.max(0, Math.min(1, (n(a, 2) - n(a, 0)) / span));
            return t * t * (3 - 2 * t);
        });
        def("mod", 2, 2, a -> {
            double d = n(a, 1);
            return d == 0 ? 0.0 : ((n(a, 0) % d) + d) % d;
        });
        def("hash", 1, 2, a -> hash(n(a, 0), a.length > 1 ? n(a, 1) : 0));
        def("noise", 1, 2, a -> noise(n(a, 0), a.length > 1 ? n(a, 1) : 0));

        // Text.
        def("str", 1, 1, a -> Expr.str(a[0]));
        def("num", 1, 1, a -> Expr.num(a[0]));
        def("len", 1, 1, a -> {
            if (a[0] instanceof String s) return (double) s.length();
            if (a[0] instanceof JsonArray j) return (double) j.size();
            if (a[0] instanceof JsonObject o) return (double) o.size();
            return 0.0;
        });
        def("upper", 1, 1, a -> Expr.str(a[0]).toUpperCase(Locale.ROOT));
        def("lower", 1, 1, a -> Expr.str(a[0]).toLowerCase(Locale.ROOT));
        def("has", 1, 1, a -> a[0] != null && !(a[0] instanceof String s && s.isEmpty()));
        def("substr", 2, 3, a -> {
            String s = Expr.str(a[0]);
            int from = (int) Math.max(0, Math.min(s.length(), n(a, 1)));
            int to = a.length > 2 ? (int) Math.max(from, Math.min(s.length(), n(a, 2))) : s.length();
            return s.substring(from, to);
        });
        def("fmt", 2, 2, a -> String.format(Locale.ROOT, "%." + (int) Math.max(0, Math.min(8, n(a, 1))) + "f", n(a, 0)));
        def("pad", 2, 3, a -> {
            String s = Expr.str(a[0]);
            String fill = a.length > 2 ? Expr.str(a[2]) : "0";
            if (fill.isEmpty()) fill = "0";
            StringBuilder b = new StringBuilder();
            int width = (int) Math.max(0, Math.min(64, n(a, 1)));
            while (b.length() + s.length() < width) b.append(fill.charAt(0));
            return b + s;
        });
        def("shorten", 2, 2, a -> {
            String s = Expr.str(a[0]);
            int max = (int) Math.max(1, Math.min(500, n(a, 1)));
            return s.length() <= max ? s : s.substring(0, Math.max(0, max - 1)) + "…";
        });
        def("clock", 1, 2, a -> {
            try {
                Instant at = a.length > 1 ? Instant.ofEpochSecond((long) n(a, 1)) : Instant.now();
                return DateTimeFormatter.ofPattern(Expr.str(a[0]), Locale.getDefault()).withZone(ZoneId.systemDefault()).format(at);
            } catch (RuntimeException e) {
                return "";
            }
        });

        // Arrays of numbers (or of objects, with a member name): the building blocks of charts.
        def("sum", 1, 2, a -> fold(a, 0, (x, y) -> x + y, true));
        def("avg", 1, 2, a -> {
            int count = count(a);
            return count == 0 ? 0.0 : (double) fold(a, 0, (x, y) -> x + y, true) / count;
        });
        def("maxOf", 1, 2, a -> fold(a, Double.NEGATIVE_INFINITY, Math::max, false));
        def("minOf", 1, 2, a -> fold(a, Double.POSITIVE_INFINITY, Math::min, false));
        def("at", 2, 2, a -> {
            if (a[0] instanceof JsonArray j) {
                int i = (int) n(a, 1);
                if (i < 0) i += j.size();
                return i >= 0 && i < j.size() ? Expr.norm(j.get(i)) : null;
            }
            return null;
        });

        // Colours are strings: #RRGGBB, #RRGGBBAA or a theme token.
        def("rgba", 3, 4, a -> hex(n(a, 0) / 255, n(a, 1) / 255, n(a, 2) / 255, a.length > 3 ? n(a, 3) : 1));
        def("hsl", 3, 4, a -> {
            double h = (((n(a, 0) % 360) + 360) % 360) / 60, s = clamp01(n(a, 1)), l = clamp01(n(a, 2));
            double c = (1 - Math.abs(2 * l - 1)) * s, x = c * (1 - Math.abs(h % 2 - 1)), m = l - c / 2;
            double r = 0, g = 0, b = 0;
            if (h < 1) { r = c; g = x; } else if (h < 2) { r = x; g = c; } else if (h < 3) { g = c; b = x; }
            else if (h < 4) { g = x; b = c; } else if (h < 5) { r = x; b = c; } else { r = c; b = x; }
            return hex(r + m, g + m, b + m, a.length > 3 ? n(a, 3) : 1);
        });
        def("mixc", 3, 3, a -> {
            double[] p = parseColor(Expr.str(a[0])), q = parseColor(Expr.str(a[1]));
            if (p == null) return a[0];
            if (q == null) return a[1];
            double t = clamp01(n(a, 2));
            return hex(p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t, p[3] + (q[3] - p[3]) * t);
        });
        def("alpha", 2, 2, a -> {
            double[] p = parseColor(Expr.str(a[0]));
            return p == null ? a[0] : hex(p[0], p[1], p[2], n(a, 1));
        });
    }

    private static int count(Object[] a) {
        return a[0] instanceof JsonArray j ? j.size() : 0;
    }

    private static Object fold(Object[] a, double start, java.util.function.DoubleBinaryOperator op, boolean zeroIfEmpty) {
        if (!(a[0] instanceof JsonArray j) || j.size() == 0) return 0.0;
        String key = a.length > 1 ? Expr.str(a[1]) : null;
        double acc = start;
        for (JsonElement e : j) {
            Object v = key != null && e.isJsonObject() ? Expr.norm(e.getAsJsonObject().get(key)) : Expr.norm(e);
            acc = op.applyAsDouble(acc, Expr.num(v));
        }
        return Double.isInfinite(acc) ? 0.0 : acc;
    }

    private static double clamp01(double v) {
        return Math.max(0, Math.min(1, v));
    }

    /** Deterministic 0..1 value for a pair of numbers. */
    static double hash(double x, double y) {
        double s = Math.sin(x * 127.1 + y * 311.7) * 43758.5453;
        return s - Math.floor(s);
    }

    /** Smooth value noise in 0..1. */
    static double noise(double x, double y) {
        double ix = Math.floor(x), iy = Math.floor(y), fx = x - ix, fy = y - iy;
        double u = fx * fx * (3 - 2 * fx), v = fy * fy * (3 - 2 * fy);
        double a = hash(ix, iy), b = hash(ix + 1, iy), c = hash(ix, iy + 1), d = hash(ix + 1, iy + 1);
        return (a + (b - a) * u) + ((c + (d - c) * u) - (a + (b - a) * u)) * v;
    }

    private static String hex(double r, double g, double b, double a) {
        return String.format(Locale.ROOT, "#%02X%02X%02X%02X", to8(r), to8(g), to8(b), to8(a));
    }

    private static int to8(double v) {
        return (int) Math.round(clamp01(v) * 255);
    }

    /** {r,g,b,a} in 0..1 for {@code #RRGGBB} or {@code #RRGGBBAA}; null for anything else (a theme token). */
    static double[] parseColor(String s) {
        if (s == null || !s.startsWith("#") || (s.length() != 7 && s.length() != 9)) return null;
        try {
            double r = Integer.parseInt(s.substring(1, 3), 16) / 255.0;
            double g = Integer.parseInt(s.substring(3, 5), 16) / 255.0;
            double b = Integer.parseInt(s.substring(5, 7), 16) / 255.0;
            double a = s.length() == 9 ? Integer.parseInt(s.substring(7, 9), 16) / 255.0 : 1;
            return new double[]{r, g, b, a};
        } catch (NumberFormatException e) {
            return null;
        }
    }
}
