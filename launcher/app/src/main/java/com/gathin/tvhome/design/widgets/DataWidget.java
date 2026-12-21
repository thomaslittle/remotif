package com.gathin.tvhome.design.widgets;

import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewParent;
import android.view.animation.DecelerateInterpolator;

import com.gathin.tvhome.core.doc.WidgetNode;
import com.gathin.tvhome.design.DesignContext;
import com.gathin.tvhome.design.DesignWidget;
import com.gathin.tvhome.design.Style;

import java.util.function.Consumer;
import java.util.function.Function;

/**
 * Base for the network and astronomy widgets: one directly drawn view, generation-guarded
 * fetches on {@link DesignContext#io()}, refresh loops on {@link DesignContext#main()}, and the
 * contract's "quiet placeholder for ≤10 s, then collapse" rule.
 */
abstract class DataWidget implements DesignWidget {

    static final long PLACEHOLDER_MS = 10_000L;

    final DesignContext ctx;
    final Style style;
    final WidgetNode node;
    final DataView view;

    boolean started;
    /** True once real content is available; until then the placeholder is drawn. */
    boolean hasData;
    private boolean collapsed;
    private boolean dirty = true;
    private int generation;
    private boolean minuteHooked, secondHooked;
    private String lastPrimaryUrl;
    private final java.util.Map<String,Binding> feeds=new java.util.LinkedHashMap<>();
    private final class Binding {
        final String url;final long interval;Runnable close;
        com.gathin.tvhome.core.feed.FeedStore.Snapshot snapshot;
        long checkedAt,version;boolean invalid;
        Binding(String url,long interval){this.url=url;this.interval=interval;}
    }

    /** Content reveal 0→1 the first time data arrives. */
    float reveal = 1f;
    private ValueAnimator revealAnim;

    private final Runnable collapseCheck = () -> {
        if (started && !hasData) setCollapsed(true);
    };

    DataWidget(WidgetNode node, Style style, DesignContext ctx) {
        this.node = node;
        this.style = style;
        this.ctx = ctx;
        this.view = new DataView(ctx.android(), this);
    }

    @Override
    public View view() {
        return view;
    }

    @Override
    public void start() {
        started = true;
        generation++;
        if (!hasData) {
            setCollapsed(false);
            ctx.main().removeCallbacks(collapseCheck);
            ctx.main().postDelayed(collapseCheck, PLACEHOLDER_MS);
        }
        onStart();
        view.invalidate();
    }

    @Override
    public void stop() {
        started = false;
        generation++;
        for(Binding feed:feeds.values())if(feed.close!=null)feed.close.run();
        feeds.clear();
        minuteHooked=false;secondHooked=false;
        ctx.main().removeCallbacks(collapseCheck);
        if (revealAnim != null) revealAnim.end();
        onStop();
    }

    void onStart() {}

    void onStop() {}

    /** Recompute cached layouts for the content size; called lazily before drawing. */
    void layout(float w, float h) {}

    /** Draw the content. Only called when {@link #hasData}. */
    abstract void draw(Canvas c, float w, float h);

    /** Mark layouts stale (new data or size) and redraw. */
    final void relayout() {
        dirty = true;
        view.invalidate();
    }

    /** Real content arrived (or changed): un-collapse, fade in the first time, relayout. */
    final void dataReady() {
        boolean first = !hasData;
        hasData = true;
        ctx.main().removeCallbacks(collapseCheck);
        setCollapsed(false);
        if (first && started && ValueAnimator.areAnimatorsEnabled()) {
            reveal = 0f;
            revealAnim = ValueAnimator.ofFloat(0f, 1f);
            revealAnim.setDuration(520);
            revealAnim.setInterpolator(new DecelerateInterpolator(1.6f));
            revealAnim.addUpdateListener(a -> {
                reveal = (float) a.getAnimatedValue();
                view.invalidate();
            });
            revealAnim.start();
        }
        relayout();
    }

    /** Content is gone for good (e.g. location removed): collapse now. */
    final void noData() {
        hasData = false;
        setCollapsed(true);
    }

    /**
     * Hides the content and, when this view is the only child of the host's panel wrapper, the
     * panel too, so a collapsed widget never leaves an empty card behind.
     */
    final void setCollapsed(boolean collapse) {
        if (collapsed == collapse) return;
        collapsed = collapse;
        int v = collapse ? View.GONE : View.VISIBLE;
        view.setVisibility(v);
        ViewParent p = view.getParent();
        if (p instanceof ViewGroup && ((ViewGroup) p).getChildCount() == 1) ((ViewGroup) p).setVisibility(v);
    }

    /** Registers {@link DesignContext#onMinute} once; {@code tick} only runs while started. */
    final void everyMinute(Runnable tick) {
        if (minuteHooked) return;
        minuteHooked = true;
        ctx.onMinute(() -> {
            if (started) tick.run();
        });
    }

    final void everySecond(Runnable tick) {
        if (secondHooked) return;
        secondHooked = true;
        ctx.onSecond(() -> {
            if (started) tick.run();
        });
    }

    /** Runs {@code task} now and then every {@code periodMs} until stopped. */
    final void every(long periodMs, Runnable task) {
        final int gen = generation;
        Runnable loop = new Runnable() {
            @Override
            public void run() {
                if (!started || gen != generation) return;
                task.run();
                ctx.main().postDelayed(this, periodMs);
            }
        };
        ctx.main().post(loop);
    }

    /** Runs once after a delay unless the widget is stopped first. */
    final void later(long delayMs, Runnable task) {
        final int gen = generation;
        ctx.main().postDelayed(() -> {
            if (started && gen == generation) task.run();
        }, delayMs);
    }

    /**
     * Fetches and parses on the io executor; delivers a non-null result on main if this widget
     * is still in the same started generation.
     */
    final <T> void load(String url,long maxAgeMs,String cacheKey,Function<String,T> parse,Consumer<T> done) {
        if(feeds.isEmpty()) {
            if(lastPrimaryUrl!=null && !lastPrimaryUrl.equals(url)) {hasData=false;setCollapsed(false);relayout();}
            lastPrimaryUrl=url;
        }
        Binding old=feeds.get(cacheKey);
        if(old!=null && old.url.equals(url))return;
        if(old!=null && old.close!=null)old.close.run();
        Binding binding=new Binding(url,maxAgeMs);feeds.put(cacheKey,binding);
        final int gen=generation;
        binding.close=ctx.observeFeed(url,maxAgeMs,cacheKey,body->parse.apply(body)!=null,snapshot->{
            final long version=++binding.version;
            ctx.io().execute(()-> {
                T value=null;try {value=parse.apply(snapshot.body);}catch(RuntimeException ignored){}
                final T result=value;
                ctx.main().post(()-> {
                    if(!started || gen!=generation || feeds.get(cacheKey)!=binding || version!=binding.version)return;
                    binding.snapshot=snapshot;binding.invalid=result==null && snapshot.body!=null;
                    if(result!=null) {binding.checkedAt=snapshot.checkedAt;done.accept(result);}
                    if(snapshot.error!=null || binding.invalid) {ctx.main().removeCallbacks(collapseCheck);setCollapsed(false);}
                    reportFeeds();view.invalidate();
                });
            });
        });
    }
    final void retainLoads(java.util.Set<String> keys) {
        var iterator=feeds.entrySet().iterator();while(iterator.hasNext()) {
            var e=iterator.next();if(!keys.contains(e.getKey())) {if(e.getValue().close!=null)e.getValue().close.run();iterator.remove();}
        }
    }
    private String feedState(Binding f) {
        if(f.invalid)return f.checkedAt>0?"stale":"unavailable";
        return f.snapshot==null?"unavailable":f.snapshot.state(System.currentTimeMillis(),f.interval);
    }
    private void reportFeeds() {
        com.google.gson.JsonObject status=new com.google.gson.JsonObject(),data=new com.google.gson.JsonObject();
        boolean ok=true;
        for(var entry:feeds.entrySet()) {
            Binding f=entry.getValue();var value=new com.google.gson.JsonObject();String state=feedState(f);
            value.addProperty("url",f.url);value.addProperty("state",state);value.addProperty("checkedAt",f.checkedAt);
            value.addProperty("ok","fresh".equals(state));ok&="fresh".equals(state);
            if(f.snapshot!=null){value.addProperty("attemptedAt",f.snapshot.attemptedAt);if(f.snapshot.error!=null)value.addProperty("error",f.snapshot.error);}
            if(f.invalid)value.addProperty("error","Source returned invalid data");data.add(entry.getKey(),value);
        }
        status.addProperty("type",node.typeName());status.addProperty("ok",ok);status.add("data",data);
        com.gathin.tvhome.design.WidgetDiagnostics.put(ctx.android(),node.id(),status);
    }
    private void drawFeedStatus(Canvas c,float w,float h) {
        String state="fresh";long checked=Long.MAX_VALUE;
        for(Binding f:feeds.values()) {
            String next=feedState(f);if("unavailable".equals(next))state=hasData?"stale":next;
            else if(!"unavailable".equals(state) && "stale".equals(next))state=next;
            checked=Math.min(checked,f.checkedAt);
        }
        FeedFreshness.draw(c,w,h,ctx.scale(),ctx,style.font2,style.muted,state,checked==Long.MAX_VALUE?0:checked);
    }

    /** Runs blocking work (several fetches) on io and delivers its non-null result on main. */
    final <T> void work(java.util.function.Supplier<T> job, Consumer<T> done) {
        final int gen = generation;
        ctx.io().execute(() -> {
            T value;
            try {
                value = job.get();
            } catch (RuntimeException e) {
                value = null;
            }
            final T result = value;
            if (result == null) return;
            ctx.main().post(() -> {
                if (started && gen == generation) done.accept(result);
            });
        });
    }

    /** The quiet placeholder: a short hairline where the first line of text will sit. */
    void drawPlaceholder(Canvas c, float w, float h) {
        Paint p = DataInk.fill(DataInk.alpha(style.muted, 0.55f));
        float lw = Math.min(w * 0.22f, ctx.px(120));
        float th = Math.max(1f, ctx.px(2));
        float lineH = Math.min(h, style.font.sizePx);
        float y = DataInk.top(style.valign, h, lineH) + lineH / 2f;
        float x = DataInk.left(style.align, w, lw);
        c.drawRect(x, y - th / 2, x + lw, y + th / 2, p);
    }

    boolean rtl() {
        return view.getLayoutDirection() == View.LAYOUT_DIRECTION_RTL;
    }

    /** The widget's directly drawn surface. */
    static final class DataView extends View {
        private final DataWidget widget;
        private float lastW = -1, lastH = -1;

        DataView(Context context, DataWidget widget) {
            super(context);
            this.widget = widget;
            setWillNotDraw(false);
            setFocusable(false);
            setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        }

        @Override
        protected void onSizeChanged(int w, int h, int oldw, int oldh) {
            widget.dirty = true;
        }

        @Override
        protected void onDraw(Canvas c) {
            float w = getWidth() - getPaddingLeft() - getPaddingRight();
            float h = getHeight() - getPaddingTop() - getPaddingBottom();
            if (w <= 0 || h <= 0) return;
            int save = c.save();
            c.translate(getPaddingLeft(), getPaddingTop());
            if (!widget.hasData) {
                widget.drawPlaceholder(c, w, h);
            } else {
                if (widget.dirty || w != lastW || h != lastH) {
                    widget.dirty = false;
                    lastW = w;
                    lastH = h;
                    widget.layout(w, h);
                }
                if (widget.reveal < 1f) {
                    int layer = c.saveLayerAlpha(0, 0, w, h, Math.round(255 * widget.reveal));
                    c.translate(0, (1 - widget.reveal) * widget.ctx.px(10));
                    widget.draw(c, w, h);
                    c.restoreToCount(layer);
                } else {
                    widget.draw(c, w, h);
                }
            }
            widget.drawFeedStatus(c,w,h);
            c.restoreToCount(save);
        }

        @Override
        protected void onDetachedFromWindow() {
            super.onDetachedFromWindow();
            widget.onDetached();
        }
    }

    /** View detached: stop frame callbacks (the host will call stop too). */
    void onDetached() {}
}
