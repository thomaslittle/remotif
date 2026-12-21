package com.gathin.tvhome.design.widgets;

import android.graphics.Canvas;
import android.graphics.Paint;
import android.text.TextPaint;
import android.text.TextUtils;
import com.gathin.tvhome.design.DesignContext;
import java.time.Instant;
import java.time.ZoneId;
import java.time.format.DateTimeFormatter;
import java.util.Locale;

/** Quiet error-state chip only; a fresh widget keeps its authored layout unchanged. */
final class FeedFreshness {
    static void draw(Canvas c,float w,float h,float scale,DesignContext ctx,DesignContext.Font font,int ink,
            String state,long checkedAt) {
        if("fresh".equals(state))return;
        String text="stale".equals(state)?"STALE":"UNAVAILABLE";
        if(checkedAt>0)text+=" · CHECKED "+DateTimeFormatter.ofPattern("12h".equals(ctx.clockFormat())?"h:mm a":"HH:mm",Locale.getDefault())
                .format(Instant.ofEpochMilli(checkedAt).atZone(ZoneId.systemDefault())).toUpperCase(Locale.getDefault());
        TextPaint p=new TextPaint(Paint.ANTI_ALIAS_FLAG);p.setTypeface(font.typeface);p.setTextSize(16*scale);
        text=TextUtils.ellipsize(text,p,Math.max(0,w-12*scale),TextUtils.TruncateAt.END).toString();
        float width=p.measureText(text),pad=4*scale,baseline=h-4*scale;
        p.setColor(ctx.color("ink",0xff101820));p.setAlpha(235);
        c.drawRect(Math.max(0,w-width-3*pad),Math.max(0,baseline-18*scale),w,Math.min(h,baseline+3*scale),p);
        p.setColor(ink);p.setAlpha(255);c.drawText(text,Math.max(pad,w-width-pad),baseline,p);
    }
}
