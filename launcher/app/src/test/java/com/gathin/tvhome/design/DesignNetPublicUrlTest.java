package com.gathin.tvhome.design;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public final class DesignNetPublicUrlTest {
    @Test public void rejectsCredentialsAndNonHttpsBeforeNetwork() {
        assertFalse(DesignNet.isSafePublicUrl("https://user:secret@example.com/a.png"));
        assertFalse(DesignNet.isSafePublicUrl("https://user@example.com/a.png"));
        assertFalse(DesignNet.isSafePublicUrl("http://example.com/a.png"));
        assertFalse(DesignNet.isSafePublicUrl("https://127.0.0.1/a.png"));
        assertFalse(DesignNet.isSafePublicUrl("https://[::1]/a.png"));
        assertFalse(DesignNet.isSafePublicUrl(null));
        assertTrue(DesignNet.isSafePublicUrl("https://1.1.1.1/a.png"));
    }
}
