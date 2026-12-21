package com.gathin.tvhome.design;

import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.io.IOException;
import java.net.HttpURLConnection;
import java.net.URL;

import org.junit.Test;

/** The opener must not leak a connection when the response code cannot be read. */
public final class DesignNetOpenFailureTest {
    @Test public void disconnectsWhenResponseCodeThrows() throws Exception {
        FakeConnection[] made = new FakeConnection[1];
        DesignNet.Connector previous = DesignNet.connector;
        DesignNet.connector = url -> {
            FakeConnection connection = new FakeConnection(url);
            made[0] = connection;
            return connection;
        };
        try {
            DesignNet.open("https://1.1.1.1/a.png");
            fail("expected the response-code failure");
        } catch (IOException expected) {
            // The opener reports a checked failure and owns nothing afterwards.
        } finally {
            DesignNet.connector = previous;
        }
        assertNotNull(made[0]);
        assertTrue("connection leaked without disconnect", made[0].disconnected);
    }

    private static final class FakeConnection extends HttpURLConnection {
        boolean disconnected;

        FakeConnection(URL url) {
            super(url);
        }

        @Override public void disconnect() {
            disconnected = true;
        }

        @Override public boolean usingProxy() {
            return false;
        }

        @Override public void connect() {
        }

        @Override public int getResponseCode() throws IOException {
            throw new IOException("synthetic response failure");
        }
    }
}
