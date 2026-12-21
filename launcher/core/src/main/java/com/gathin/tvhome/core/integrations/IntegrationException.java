package com.gathin.tvhome.core.integrations;

/** Stable public failure without provider bodies, credentials or input echoes. */
public final class IntegrationException extends IllegalArgumentException {
    private final IntegrationError error;
    public IntegrationException(IntegrationError error) { super(error.wireName()); this.error = error; }
    public IntegrationError error() { return error; }
}
