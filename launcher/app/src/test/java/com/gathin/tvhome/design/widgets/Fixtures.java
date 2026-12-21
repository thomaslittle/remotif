package com.gathin.tvhome.design.widgets;

import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;

/** Trimmed real API responses under src/test/resources/design (captured 2026-10-20). */
final class Fixtures {
    private Fixtures() {}

    static String read(String name) {
        try (InputStream in = Fixtures.class.getResourceAsStream("/design/" + name)) {
            if (in == null) throw new IllegalStateException("missing fixture " + name);
            return new String(in.readAllBytes(), StandardCharsets.UTF_8);
        } catch (IOException e) {
            throw new IllegalStateException(e);
        }
    }
}
