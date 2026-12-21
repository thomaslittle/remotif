package com.gathin.tvhome.design;

import android.animation.Animator;
import android.animation.AnimatorListenerAdapter;
import android.animation.ValueAnimator;
import android.graphics.Rect;
import android.graphics.RenderEffect;
import android.graphics.Shader;
import android.os.Build;
import android.text.SpannableString;
import android.text.Spanned;
import android.text.style.ForegroundColorSpan;
import android.view.View;
import android.view.ViewGroup;
import android.view.animation.LinearInterpolator;
import android.view.animation.OvershootInterpolator;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.List;
import java.util.Random;

/**
 * Widget entrances (docs/designs.md "Motion"). Each widget's slot starts hidden before the first
 * frame and animates in after its staggered delay. {@link #finish()} jumps every entrance to its
 * end state, so stopping a surface never leaves a widget half-shown or a text scrambled.
 */
final class EntranceMotion {
    private static final String GLYPHS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    private static final String DIGITS = "0123456789";

    private final List<ValueAnimator> running = new ArrayList<>();
    private final float unit;
    private final Random random = new Random();
    private final OvershootInterpolator overshoot = new OvershootInterpolator(1.6f);

    EntranceMotion(float unit) {
        this.unit = unit;
    }

    /** Hides {@code slot} now and animates it in after {@code delayMs}. */
    void play(View slot, View content, String type, long delayMs, long durationMs, boolean shadowed) {
        if (type == null || type.equals("none") || durationMs <= 0) return;
        String kind = type;
        if (kind.equals("blur") && Build.VERSION.SDK_INT < Build.VERSION_CODES.S) kind = "fade";
        List<TextState> texts = null;
        if (kind.equals("typewriter") || kind.equals("flap")) {
            texts = new ArrayList<>();
            collectTexts(content, texts);
            if (texts.isEmpty()) kind = "fade";
        }
        final String effect = kind;
        final List<TextState> textStates = texts;
        final boolean layered = !shadowed && (effect.equals("fade") || effect.equals("rise")
                || effect.equals("drop") || effect.equals("scale") || effect.equals("slide"));
        // A posed widget keeps the layer it always has.
        final int layerBefore = slot.getLayerType();

        ValueAnimator animator = ValueAnimator.ofFloat(0f, 1f);
        animator.setInterpolator(new LinearInterpolator());
        animator.setStartDelay(delayMs);
        animator.setDuration(durationMs);
        animator.addUpdateListener(a -> apply(slot, effect, (float) a.getAnimatedValue(), textStates, a.getCurrentPlayTime()));
        animator.addListener(new AnimatorListenerAdapter() {
            @Override
            public void onAnimationStart(Animator animation) {
                if (layered) slot.setLayerType(View.LAYER_TYPE_HARDWARE, null);
            }

            @Override
            public void onAnimationEnd(Animator animation) {
                running.remove(animator);
                reset(slot);
                if (textStates != null) for (TextState t : textStates) t.restore();
                if (layered) slot.setLayerType(layerBefore, null);
            }
        });
        apply(slot, effect, 0f, textStates, 0);
        running.add(animator);
        animator.start();
    }

    /** Ends every running entrance at its final state. */
    void finish() {
        for (ValueAnimator animator : new ArrayList<>(running)) animator.end();
        running.clear();
    }

    private static void reset(View slot) {
        slot.setAlpha(1f);
        slot.setTranslationX(0f);
        slot.setTranslationY(0f);
        slot.setScaleX(1f);
        slot.setScaleY(1f);
        slot.setClipBounds(null);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) slot.setRenderEffect(null);
    }

    private void apply(View slot, String effect, float t, List<TextState> texts, long playTime) {
        float ease = 1f - (1f - t) * (1f - t) * (1f - t);
        switch (effect) {
            case "fade" -> slot.setAlpha(ease);
            case "rise" -> {
                slot.setAlpha(Math.min(1f, t * 1.8f));
                slot.setTranslationY((1f - ease) * 44f * unit);
            }
            case "drop" -> {
                slot.setAlpha(Math.min(1f, t * 2.5f));
                slot.setTranslationY((1f - overshoot.getInterpolation(t)) * -72f * unit);
            }
            case "scale" -> {
                slot.setAlpha(ease);
                float s = 0.9f + 0.1f * ease;
                slot.setScaleX(s);
                slot.setScaleY(s);
            }
            case "slide" -> {
                slot.setAlpha(Math.min(1f, t * 1.6f));
                slot.setTranslationX((1f - ease) * 120f * unit);
            }
            case "wipe" -> {
                int w = slot.getWidth(), h = slot.getHeight();
                // Before the first layout the size is unknown: clip everything.
                slot.setClipBounds(new Rect(0, 0, w == 0 ? 0 : Math.round(w * ease), h == 0 ? 0 : h));
            }
            case "blur" -> {
                slot.setAlpha(ease);
                float radius = (1f - ease) * 24f * unit;
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                    slot.setRenderEffect(radius < 0.5f ? null
                            : RenderEffect.createBlurEffect(radius, radius, Shader.TileMode.DECAL));
                }
            }
            case "typewriter" -> typewriter(texts, t);
            case "flap" -> flap(texts, t, playTime);
            default -> {
            }
        }
    }

    // ---- text entrances -----------------------------------------------------------------------

    /** One TextView whose text is being revealed; adopts any text the widget sets meanwhile. */
    private static final class TextState {
        final TextView view;
        CharSequence full;
        String shown;
        int lastStep = -1;

        TextState(TextView view) {
            this.view = view;
            this.full = view.getText();
            this.shown = full.toString();
        }

        /** The widget's own text, unless it is the one we last put there. */
        CharSequence source() {
            CharSequence now = view.getText();
            if (!now.toString().equals(shown)) {
                full = now;
                shown = now.toString();
                lastStep = -1;
            }
            return full;
        }

        void show(CharSequence text) {
            shown = text.toString();
            view.setText(text);
        }

        void restore() {
            CharSequence original = source();
            if (!view.getText().toString().equals(original.toString()) || view.getText() instanceof Spanned) {
                show(original);
            }
        }
    }

    private static void collectTexts(View view, List<TextState> out) {
        if (view instanceof TextView && !(view instanceof android.widget.EditText)) {
            out.add(new TextState((TextView) view));
        } else if (view instanceof ViewGroup) {
            ViewGroup group = (ViewGroup) view;
            for (int i = 0; i < group.getChildCount(); i++) collectTexts(group.getChildAt(i), out);
        }
    }

    /** Characters appear in order across the widget's text views; layout never moves. */
    private static void typewriter(List<TextState> texts, float t) {
        int total = 0;
        for (TextState s : texts) total += s.source().length();
        int reveal = Math.round(total * t);
        for (TextState s : texts) {
            CharSequence full = s.source();
            int visible = Math.max(0, Math.min(full.length(), reveal));
            reveal -= full.length();
            if (visible == s.lastStep) continue;
            s.lastStep = visible;
            SpannableString text = new SpannableString(full);
            if (visible < full.length()) {
                text.setSpan(new ForegroundColorSpan(0), visible, full.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
            }
            s.show(text);
        }
    }

    /** Split-flap: unsettled characters cycle through glyphs; they settle left to right. */
    private void flap(List<TextState> texts, float t, long playTime) {
        int step = (int) (playTime / 55);
        for (TextState s : texts) {
            CharSequence full = s.source();
            if (step == s.lastStep && t < 1f) continue;
            s.lastStep = step;
            int length = full.length();
            int settled = t >= 1f ? length : (int) Math.floor(length * Math.max(0f, (t - 0.12f) / 0.88f));
            StringBuilder out = new StringBuilder(length);
            for (int i = 0; i < length; i++) {
                char c = full.charAt(i);
                if (i < settled || Character.isWhitespace(c) || !Character.isLetterOrDigit(c)) {
                    out.append(c);
                } else if (Character.isDigit(c)) {
                    out.append(DIGITS.charAt(random.nextInt(DIGITS.length())));
                } else {
                    char g = GLYPHS.charAt(random.nextInt(GLYPHS.length()));
                    out.append(Character.isLowerCase(c) ? Character.toLowerCase(g) : g);
                }
            }
            s.show(out.toString());
        }
    }
}
