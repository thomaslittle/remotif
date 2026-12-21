package com.gathin.tvhome.core.doc;

/** A document could not be parsed into the model. */
public final class DocError extends IllegalArgumentException {
    public DocError(String message, Throwable cause) {
        super(message, cause);
    }
}
