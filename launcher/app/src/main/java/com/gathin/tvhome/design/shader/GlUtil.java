package com.gathin.tvhome.design.shader;

import android.content.res.AssetManager;
import android.opengl.GLES20;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.FloatBuffer;
import java.util.HashMap;
import java.util.Map;

/** Small GLES helpers for the shader backdrop: programs with cached uniforms and buffers. */
final class GlUtil {
    private GlUtil() {}

    static final class Program {
        final int id;
        private final Map<String, Integer> uniforms = new HashMap<>();

        private Program(int id) {
            this.id = id;
        }

        static Program build(AssetManager assets, String name, boolean es3,
                             String vertex, String fragment, String[] attributes) {
            return build(assets, name, es3, vertex, fragment, attributes, false);
        }

        /**
         * {@code external} enables {@code samplerExternalOES} (a video or camera texture) in the
         * fragment shader; the extension directive must precede every other token.
         */
        static Program build(AssetManager assets, String name, boolean es3,
                             String vertex, String fragment, String[] attributes, boolean external) {
            int vs = compile(GLES20.GL_VERTEX_SHADER, source(assets, vertex, es3, false), vertex);
            int fs = compile(GLES20.GL_FRAGMENT_SHADER, source(assets, fragment, es3, external), fragment);
            int program = GLES20.glCreateProgram();
            GLES20.glAttachShader(program, vs);
            GLES20.glAttachShader(program, fs);
            for (int i = 0; i < attributes.length; i++) {
                GLES20.glBindAttribLocation(program, i, attributes[i]);
            }
            GLES20.glLinkProgram(program);
            int[] ok = new int[1];
            GLES20.glGetProgramiv(program, GLES20.GL_LINK_STATUS, ok, 0);
            if (ok[0] == 0) {
                String log = GLES20.glGetProgramInfoLog(program);
                GLES20.glDeleteProgram(program);
                throw new IllegalStateException(name + " link failed: " + log);
            }
            GLES20.glDeleteShader(vs);
            GLES20.glDeleteShader(fs);
            return new Program(program);
        }

        /**
         * Builds a program from fragment text supplied at run time (a design's custom shader). It
         * gets the same prelude as the bundled scenes: {@code common.glsl}, then
         * {@code custom_preamble.glsl}'s uniforms, then {@code body}. A compile error throws with the
         * driver's log so the layer can report it.
         */
        static Program buildCustom(AssetManager assets, String name, boolean es3, String body,
                                   boolean external) {
            int vs = compile(GLES20.GL_VERTEX_SHADER, source(assets, "blob.vert", es3, false), "blob.vert");
            String fragment = prelude(assets, es3, external) + read(assets, "shader/custom_preamble.glsl")
                    + "\n#line 1\n" + body;
            int fs = compile(GLES20.GL_FRAGMENT_SHADER, fragment, name);
            int program = GLES20.glCreateProgram();
            GLES20.glAttachShader(program, vs);
            GLES20.glAttachShader(program, fs);
            GLES20.glBindAttribLocation(program, 0, "aPos");
            GLES20.glLinkProgram(program);
            int[] ok = new int[1];
            GLES20.glGetProgramiv(program, GLES20.GL_LINK_STATUS, ok, 0);
            if (ok[0] == 0) {
                String log = GLES20.glGetProgramInfoLog(program);
                GLES20.glDeleteProgram(program);
                throw new IllegalStateException(name + " link failed: " + log);
            }
            GLES20.glDeleteShader(vs);
            GLES20.glDeleteShader(fs);
            return new Program(program);
        }

        void use() {
            GLES20.glUseProgram(id);
        }

        int uniform(String name) {
            Integer location = uniforms.get(name);
            if (location == null) {
                location = GLES20.glGetUniformLocation(id, name);
                uniforms.put(name, location);
            }
            return location;
        }

        void set1f(String name, float value) {
            GLES20.glUniform1f(uniform(name), value);
        }

        void set1i(String name, int value) {
            GLES20.glUniform1i(uniform(name), value);
        }

        void set2f(String name, float x, float y) {
            GLES20.glUniform2f(uniform(name), x, y);
        }

        void set3f(String name, float x, float y, float z) {
            GLES20.glUniform3f(uniform(name), x, y, z);
        }

        void setMatrix4(String name, float[] m) {
            GLES20.glUniformMatrix4fv(uniform(name), 1, false, m, 0);
        }

        void set4f(String name, float x, float y, float z, float w) {
            GLES20.glUniform4f(uniform(name), x, y, z, w);
        }

        void delete() {
            GLES20.glDeleteProgram(id);
        }
    }

    /** Version, extension and common.glsl: everything a fragment program starts with. */
    private static String prelude(AssetManager assets, boolean es3, boolean external) {
        StringBuilder out = new StringBuilder();
        if (es3) out.append("#version 300 es\n");
        if (external) {
            out.append(es3 ? "#extension GL_OES_EGL_image_external_essl3 : require\n"
                    : "#extension GL_OES_EGL_image_external : require\n");
        }
        if (es3) out.append("#define GLES3\n");
        if (external) out.append("#define HAS_EXTERNAL 1\n");
        return out.append(read(assets, "shader/common.glsl")).append('\n').toString();
    }

    private static String source(AssetManager assets, String file, boolean es3, boolean external) {
        StringBuilder out = new StringBuilder();
        if (es3) out.append("#version 300 es\n");
        if (external) {
            out.append(es3 ? "#extension GL_OES_EGL_image_external_essl3 : require\n"
                    : "#extension GL_OES_EGL_image_external : require\n");
        }
        if (es3) out.append("#define GLES3\n");
        if (external) out.append("#define HAS_EXTERNAL 1\n");
        out.append(read(assets, "shader/common.glsl")).append('\n');
        out.append(read(assets, "shader/" + file));
        return out.toString();
    }

    static String read(AssetManager assets, String path) {
        try (InputStream in = assets.open(path)) {
            ByteArrayOutputStream out = new ByteArrayOutputStream(4096);
            byte[] buffer = new byte[4096];
            int read;
            while ((read = in.read(buffer)) > 0) out.write(buffer, 0, read);
            return out.toString("UTF-8");
        } catch (IOException e) {
            throw new IllegalStateException("missing shader asset " + path, e);
        }
    }

    private static int compile(int type, String source, String label) {
        int shader = GLES20.glCreateShader(type);
        GLES20.glShaderSource(shader, source);
        GLES20.glCompileShader(shader);
        int[] ok = new int[1];
        GLES20.glGetShaderiv(shader, GLES20.GL_COMPILE_STATUS, ok, 0);
        if (ok[0] == 0) {
            String log = GLES20.glGetShaderInfoLog(shader);
            GLES20.glDeleteShader(shader);
            throw new IllegalStateException(label + " compile failed: " + log);
        }
        return shader;
    }

    static int buffer(float[] data) {
        FloatBuffer floats = ByteBuffer.allocateDirect(data.length * 4)
                .order(ByteOrder.nativeOrder()).asFloatBuffer();
        floats.put(data).position(0);
        int[] ids = new int[1];
        GLES20.glGenBuffers(1, ids, 0);
        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, ids[0]);
        GLES20.glBufferData(GLES20.GL_ARRAY_BUFFER, data.length * 4, floats, GLES20.GL_STATIC_DRAW);
        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, 0);
        return ids[0];
    }
}
