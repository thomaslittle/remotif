package com.gathin.tvhome.design;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.util.Log;

import com.google.gson.JsonElement;
import com.google.gson.JsonParser;

import java.nio.charset.StandardCharsets;

/**
 * MCP preview_sound: plays one UI sound on the TV without changing anything. Extras: {@code event}
 * (an event of the active design's set) and/or {@code recipe} (hex of a preset name in quotes or a
 * recipe object). Only the shell (adb) and the system can send it: the manifest requires DUMP.
 */
public final class SoundPreviewReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        String event = intent.getStringExtra("event");
        String hex = intent.getStringExtra("recipe");
        JsonElement recipe = null;
        if (hex != null && hex.length() <= 8192 && hex.length() % 2 == 0) {
            try {
                byte[] bytes = new byte[hex.length() / 2];
                for (int i = 0; i < bytes.length; i++) bytes[i] = (byte) Integer.parseInt(hex.substring(2 * i, 2 * i + 2), 16);
                recipe = JsonParser.parseString(new String(bytes, StandardCharsets.UTF_8));
            } catch (RuntimeException e) {
                Log.w("RemotifSound", "preview: unreadable recipe");
                return;
            }
        }
        String widget = null;
        String widgetHex = intent.getStringExtra("widgetHex");
        if (widgetHex != null) {
            if (widgetHex.length() > 2048 || widgetHex.length() % 2 != 0) return;
            try {
                byte[] bytes = new byte[widgetHex.length() / 2];
                for (int i = 0; i < bytes.length; i++) bytes[i] = (byte) Integer.parseInt(widgetHex.substring(2 * i, 2 * i + 2), 16);
                widget = new String(bytes, StandardCharsets.UTF_8);
            } catch (RuntimeException e) { return; }
        }
        UiSounds.get(context).preview(event, recipe, widget);
    }
}
