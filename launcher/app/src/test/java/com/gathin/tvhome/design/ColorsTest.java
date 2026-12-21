package com.gathin.tvhome.design;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import org.junit.Test;

import java.util.Map;

public class ColorsTest {
    @Test
    public void literalsPutAlphaLastOnTheWire() {
        assertEquals(Integer.valueOf(0x80112233), Colors.parse("#11223380"));
        assertEquals(Integer.valueOf(0xFFEEE8DC), Colors.parse("#EEE8DCFF"));
        assertEquals(Integer.valueOf(0x00000000), Colors.parse("#00000000"));
        assertEquals(Integer.valueOf(0xFFB8321C), Colors.parse("#b8321c"));
        assertEquals(Integer.valueOf(0xFF17140F), Colors.parse(" #17140F "));
    }

    @Test
    public void nonLiteralsAreNotColors() {
        assertNull(Colors.parse(null));
        assertNull(Colors.parse("accent"));
        assertNull(Colors.parse("#FFF"));
        assertNull(Colors.parse("#GG000000"));
        assertNull(Colors.parse("#+1234567"));
        assertNull(Colors.parse("11223344"));
    }

    @Test
    public void tokensResolveThroughTheThemeAndUnknownTokensAreWhite() {
        Map<String, String> tokens = Map.of("accent", "#B8321CFF", "broken", "red");
        assertEquals(0xFFB8321C, Colors.resolve("accent", tokens, 0));
        assertEquals(0x40112233, Colors.resolve("#11223340", tokens, 0));
        assertEquals(Colors.WHITE, Colors.resolve("missing", tokens, 0));
        assertEquals(Colors.WHITE, Colors.resolve("broken", tokens, 0));
        assertEquals(0x12345678, Colors.resolve(null, tokens, 0x12345678));
        assertEquals(0x12345678, Colors.resolve("  ", tokens, 0x12345678));
    }

    @Test
    public void lerpAndAlpha() {
        assertEquals(0xFF000000, Colors.lerp(0xFF000000, 0xFFFFFFFF, 0f));
        assertEquals(0xFFFFFFFF, Colors.lerp(0xFF000000, 0xFFFFFFFF, 1f));
        assertEquals(0xFF808080, Colors.lerp(0xFF000000, 0xFFFFFFFF, 0.5f));
        assertEquals(0x80FF0000, Colors.withAlpha(0xFFFF0000, 0.5f));
        assertEquals(0x00FF0000, Colors.withAlpha(0xFFFF0000, -1f));
    }
}
