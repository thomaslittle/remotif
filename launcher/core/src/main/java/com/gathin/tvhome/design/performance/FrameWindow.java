package com.gathin.tvhome.design.performance;

/** Bounded rendered-frame interval window; no display-refresh assumption. */
public final class FrameWindow {
    private final long[] samples;
    private int count;
    private int next;

    public FrameWindow(int capacity) {
        samples = new long[Math.max(2, capacity)];
    }

    public synchronized void add(long intervalNanos) {
        if (intervalNanos <= 0) return;
        samples[next] = intervalNanos;
        next = (next + 1) % samples.length;
        if (count < samples.length) count++;
    }

    public synchronized int count() {
        return count;
    }

    /** p50, p95, p99 and jank count over the current window, sorted copy at 2 Hz only. */
    public synchronized Stats stats(long jankNanos) {
        if (count == 0) return new Stats(0, 0, 0, 0, 0, 0);
        long[] copy = new long[count];
        for (int i = 0; i < count; i++) {
            // Oldest-to-newest, so percentiles do not depend on ring cursor.
            copy[i] = samples[(next - count + i + samples.length) % samples.length];
        }
        java.util.Arrays.sort(copy);
        long sum = 0;
        int jank = 0;
        for (long value : copy) {
            sum += value;
            if (value > jankNanos) jank++;
        }
        return new Stats(copy[0], copy[Math.min(count - 1, (int) (count * 0.50))],
                copy[Math.min(count - 1, (int) (count * 0.95))],
                copy[Math.min(count - 1, (int) (count * 0.99))],
                jank, sum / count);
    }

    public static final class Stats {
        public final long min, p50, p95, p99, mean;
        public final int jank;

        Stats(long min, long p50, long p95, long p99, int jank, long mean) {
            this.min = min;
            this.p50 = p50;
            this.p95 = p95;
            this.p99 = p99;
            this.jank = jank;
            this.mean = mean;
        }
    }
}
