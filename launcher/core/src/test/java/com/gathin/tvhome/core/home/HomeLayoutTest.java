package com.gathin.tvhome.core.home;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.nio.charset.StandardCharsets;
import org.junit.jupiter.api.Test;

class HomeLayoutTest {
    @Test
    void missingSettingLeavesDefaults() {
        assertNull(HomeLayout.decode(null));
        assertNull(HomeLayout.decode(""));
        assertNull(HomeLayout.decode("null"));
        assertNull(HomeLayout.decode("not-hex"));
        assertNull(HomeLayout.decode("7b226578747261223a747275657d"));
    }

    @Test
    void readsDockWallpaperAndQuote() {
        String json = "{\"dock\":[\"com.spotify.tv.android\",\"tv.twitch.android.app\"],"
                + "\"homeColor\":\"#10243F\",\"backdropSource\":\"solid\",\"backdropColor\":\"#10243FFF\","
                + "\"showQuote\":true,\"quote\":\"Your TV, your way.\",\"quoteBy\":\"Remotif\"}";
        HomeLayout layout = HomeLayout.decode(hex(json));
        assertEquals(2, layout.dock.size());
        assertEquals("com.spotify.tv.android", layout.dock.get(0));
        assertEquals("#10243F", layout.homeColor);
        assertEquals("solid", layout.backdropSource);
        assertEquals("#10243FFF", layout.backdropColor);
        assertTrue(layout.showQuote);
        assertEquals("Your TV, your way.", layout.quote);
        assertEquals("Remotif", layout.quoteBy);
    }

    private static String hex(String json) {
        byte[] bytes = json.getBytes(StandardCharsets.UTF_8);
        StringBuilder out = new StringBuilder(bytes.length * 2);
        for (byte b : bytes) out.append(String.format("%02x", b));
        return out.toString();
    }
}
