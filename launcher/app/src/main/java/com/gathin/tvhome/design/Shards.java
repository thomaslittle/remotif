package com.gathin.tvhome.design;

import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;

import java.util.ArrayList;
import java.util.List;
import java.util.Random;

/**
 * Jittered triangles cut from one area, each carrying its slice of a texture paint (a
 * {@link android.graphics.BitmapShader} in the same coordinates), so the pieces keep the card's
 * look while they fly. Built once per play; drawing only transforms canvas state, so every frame
 * is a handful of GPU path draws and nothing is re-rasterized. Used by the launch stinger and by
 * detail-window transitions.
 */
final class Shards {
    static final class Shard {
        final Path path = new Path();
        float cx, cy, dx, dy, spin, flipRate, delay, depth, fade;
    }

    final List<Shard> shards = new ArrayList<>();
    /** Impact point, in the area's coordinates. */
    final float impactX, impactY;

    /**
     * Cuts {@code area} into about {@code count} triangles (two per lattice cell). {@code burst}
     * scales how far they travel (0 keeps them in place, as {@code dissolve} does),
     * {@code spin} their tumble and {@code growth} how much they grow toward the viewer.
     */
    Shards(RectF a, int count, float burst, float spin, float growth, long seed) {
        Random rnd = new Random(seed);
        int cells = Math.max(4, Math.min(200, count / 2));
        float aspect = Math.max(0.2f, a.width() / Math.max(1f, a.height()));
        int cols = Math.max(2, Math.round((float) Math.sqrt(cells * aspect)));
        int rows = Math.max(2, Math.round(cells / (float) cols));
        float[][] xs = new float[rows + 1][cols + 1], ys = new float[rows + 1][cols + 1];
        for (int r = 0; r <= rows; r++) {
            for (int c = 0; c <= cols; c++) {
                boolean edgeX = c == 0 || c == cols, edgeY = r == 0 || r == rows;
                float jx = edgeX ? 0 : (rnd.nextFloat() - 0.5f) * 0.7f, jy = edgeY ? 0 : (rnd.nextFloat() - 0.5f) * 0.7f;
                xs[r][c] = a.left + a.width() * (c + jx) / cols;
                ys[r][c] = a.top + a.height() * (r + jy) / rows;
            }
        }
        // The crack starts left of centre, where a thumb would strike.
        impactX = a.left + a.width() * 0.42f;
        impactY = a.top + a.height() * 0.55f;
        float reach = (float) Math.hypot(a.width(), a.height()) * 0.5f;
        for (int r = 0; r < rows; r++) {
            for (int c = 0; c < cols; c++) {
                boolean flip = rnd.nextBoolean();
                int[][] tris = flip
                        ? new int[][]{{r, c, r, c + 1, r + 1, c + 1}, {r, c, r + 1, c + 1, r + 1, c}}
                        : new int[][]{{r, c, r, c + 1, r + 1, c}, {r, c + 1, r + 1, c + 1, r + 1, c}};
                for (int[] t : tris) {
                    Shard sh = new Shard();
                    float x0 = xs[t[0]][t[1]], y0 = ys[t[0]][t[1]];
                    float x1 = xs[t[2]][t[3]], y1 = ys[t[2]][t[3]];
                    float x2 = xs[t[4]][t[5]], y2 = ys[t[4]][t[5]];
                    sh.cx = (x0 + x1 + x2) / 3f;
                    sh.cy = (y0 + y1 + y2) / 3f;
                    sh.path.moveTo(x0, y0);
                    sh.path.lineTo(x1, y1);
                    sh.path.lineTo(x2, y2);
                    sh.path.close();
                    float vx = sh.cx - impactX, vy = sh.cy - impactY;
                    float d = Math.max(1f, (float) Math.hypot(vx, vy));
                    float near = 1f - Math.min(1f, d / reach);
                    float speed = burst * reach * (1.1f + 1.6f * rnd.nextFloat() + 1.2f * near);
                    float angle = (float) Math.atan2(vy, vx) + (rnd.nextFloat() - 0.5f) * 0.9f;
                    sh.dx = (float) Math.cos(angle) * speed;
                    sh.dy = (float) Math.sin(angle) * speed - burst * reach * 0.35f * rnd.nextFloat();
                    sh.spin = spin * (rnd.nextFloat() - 0.5f) * 540f;
                    sh.flipRate = spin * (1.5f + rnd.nextFloat() * 3.5f);
                    sh.delay = 0.14f * Math.min(1f, d / reach) + 0.03f * rnd.nextFloat();
                    sh.depth = growth * (0.6f + 2.2f * rnd.nextFloat() + 1.4f * near) / 1.7f;
                    sh.fade = rnd.nextFloat();
                    shards.add(sh);
                }
            }
        }
    }

    /**
     * Draws the pieces at {@code p} (0 whole, 1 gone). Faces turned away show {@code back}.
     * {@code dissolve}: pieces stay put and fade out in a random order instead of flying.
     */
    void draw(Canvas c, float p, Paint texture, Paint back, boolean dissolve) {
        for (int i = 0; i < shards.size(); i++) {
            Shard sh = shards.get(i);
            if (dissolve) {
                float a = Math.max(0f, Math.min(1f, 1f - (p - sh.fade * 0.7f) / 0.3f));
                if (a <= 0f) continue;
                texture.setAlpha(Math.round(255 * a));
                c.drawPath(sh.path, texture);
                continue;
            }
            float q = Math.max(0f, Math.min(1f, (p - sh.delay) / (1f - sh.delay)));
            float e = 1f - (1f - q) * (1f - q) * (1f - q);
            float alpha = q < 0.62f ? 1f : Math.max(0f, 1f - (q - 0.62f) / 0.38f);
            if (alpha <= 0f) continue;
            float grow = 1f + sh.depth * e;
            float flip = (float) Math.cos(e * sh.flipRate * Math.PI);
            c.save();
            c.translate(sh.cx + sh.dx * e, sh.cy + sh.dy * e + sh.dy * 0.15f * e * e);
            c.rotate(sh.spin * e);
            c.scale(grow * (Math.abs(flip) < 0.04f ? 0.04f * Math.signum(flip + 1e-6f) : flip), grow);
            // Back in area coordinates, so the texture shader stays glued to the shard.
            c.translate(-sh.cx, -sh.cy);
            Paint face = flip >= 0f ? texture : back;
            face.setAlpha(Math.round(255 * alpha));
            c.drawPath(sh.path, face);
            c.restore();
        }
    }
}
