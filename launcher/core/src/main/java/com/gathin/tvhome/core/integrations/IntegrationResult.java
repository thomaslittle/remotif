package com.gathin.tvhome.core.integrations;

public record IntegrationResult<T>(T value, IntegrationError error) {
    public IntegrationResult {
        if ((value == null) == (error == null)) throw new IllegalArgumentException("invalid_result");
    }
    public boolean isOk() { return error == null; }
    public static <T> IntegrationResult<T> ok(T value) { return new IntegrationResult<>(value, null); }
    public static <T> IntegrationResult<T> fail(IntegrationError error) { return new IntegrationResult<>(null, error); }
}
