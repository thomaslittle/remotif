package com.gathin.tvhome.stream;

import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.EOFException;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;

/**
 * The wire format shared with the PC sender.
 *
 * <pre>
 * [u32 length][u64 pts_us][u8 flags][u8 codec][body]
 * </pre>
 *
 * A video body is one Annex B access unit; keyframes carry SPS/PPS in-band.
 * Control messages are told apart by the codec byte ({@code 0x80 | kind}).
 */
final class StreamProtocol {
    static final byte[] CLIENT_MAGIC = {'R', 'M', 'T', 'V'};
    static final byte[] SERVER_MAGIC = {'R', 'M', 'T', 'R'};
    static final int VERSION = 2;
    static final int FLAG_KEYFRAME = 0x01;

    static final int CODEC_H264 = 0x01;
    static final int CODEC_HEVC = 0x02;
    static final int CONTROL_STATS = 0x81;
    static final int CONTROL_IDR_REQUEST = 0x82;
    static final int CONTROL_BYE = 0x83;

    static final int HEADER_BYTES = 10;
    static final int MAX_BODY_BYTES = 4 * 1024 * 1024;
    static final int MIN_TOKEN_BYTES = 8;
    static final int MAX_TOKEN_BYTES = 64;

    private StreamProtocol() {
    }

    static final class Frame {
        final long ptsUs;
        final int flags;
        final int codec;
        final byte[] payload;

        Frame(long ptsUs, int flags, int codec, byte[] payload) {
            this.ptsUs = ptsUs;
            this.flags = flags;
            this.codec = codec;
            this.payload = payload;
        }

        boolean keyframe() {
            return (flags & FLAG_KEYFRAME) != 0;
        }
    }

    static void writeHello(DataOutputStream out, String token, int width, int height, int fps)
            throws IOException {
        byte[] bytes = token.getBytes(StandardCharsets.UTF_8);
        if (bytes.length < MIN_TOKEN_BYTES || bytes.length > MAX_TOKEN_BYTES) {
            throw new IOException("token must be " + MIN_TOKEN_BYTES + ".." + MAX_TOKEN_BYTES + " bytes");
        }
        out.write(CLIENT_MAGIC);
        out.writeByte(VERSION);
        out.writeShort(bytes.length);
        out.write(bytes);
        out.writeInt(width);
        out.writeInt(height);
        out.writeByte(fps);
        out.flush();
    }

    static final class HelloReply {
        final int status;
        final int codec;
        final int width;
        final int height;
        final int fps;

        HelloReply(int status, int codec, int width, int height, int fps) {
            this.status = status;
            this.codec = codec;
            this.width = width;
            this.height = height;
            this.fps = fps;
        }
    }

    /** Returns the PC's session status and chosen codec. */
    static HelloReply readHelloReply(DataInputStream in) throws IOException {
        byte[] magic = new byte[4];
        in.readFully(magic);
        if (!Arrays.equals(magic, SERVER_MAGIC)) {
            throw new IOException("not a Remotif screen sender");
        }
        int status = in.readUnsignedByte();
        int codec = in.readUnsignedByte();
        if (status == 0 && codec != CODEC_H264 && codec != CODEC_HEVC) {
            throw new IOException("the sender chose unknown codec " + codec);
        }
        int width = in.readInt();
        int height = in.readInt();
        int fps = in.readUnsignedByte();
        if (status == 0 && (width <= 0 || width > 8192 || height <= 0 || height > 8192 || fps == 0)) {
            throw new IOException("invalid source video format");
        }
        return new HelloReply(status, codec, width, height, fps);
    }

    /** Returns null when the sender closed the connection between messages. */
    static Frame readFrame(DataInputStream in) throws IOException {
        int length;
        try {
            length = in.readInt();
        } catch (EOFException eof) {
            return null;
        }
        if (length < HEADER_BYTES || length > MAX_BODY_BYTES + HEADER_BYTES) {
            throw new IOException("invalid frame length " + length);
        }
        byte[] body = new byte[length];
        in.readFully(body);
        ByteBuffer header = ByteBuffer.wrap(body);
        long ptsUs = header.getLong();
        int flags = header.get() & 0xff;
        int codec = header.get() & 0xff;
        byte[] payload = Arrays.copyOfRange(body, HEADER_BYTES, body.length);
        return new Frame(ptsUs, flags, codec, payload);
    }

    static void writeIdrRequest(DataOutputStream out) throws IOException {
        writeControl(out, CONTROL_IDR_REQUEST, new byte[0]);
    }

    static void writeBye(DataOutputStream out) throws IOException {
        writeControl(out, CONTROL_BYE, new byte[0]);
    }

    static void writeStats(DataOutputStream out, int fps, int decodeMsP50, int queueDepth)
            throws IOException {
        byte[] body = ByteBuffer.allocate(12)
                .putInt(fps)
                .putInt(decodeMsP50)
                .putInt(queueDepth)
                .array();
        writeControl(out, CONTROL_STATS, body);
    }

    private static void writeControl(DataOutputStream out, int codec, byte[] body)
            throws IOException {
        out.writeInt(HEADER_BYTES + body.length);
        out.writeLong(0L);
        out.writeByte(0);
        out.writeByte(codec);
        out.write(body);
        out.flush();
    }

    static boolean isKeyframe(byte[] annexB) {
        for (byte[] nalu : annexBUnits(annexB)) {
            if ((nalu[0] & 0x1f) == 5) {
                return true;
            }
        }
        return false;
    }

    /**
     * VPS, SPS and PPS concatenated as one Annex B `csd-0`, or null when the
     * access unit does not carry all three.
     */
    static byte[][] hevcParameterSets(byte[] annexB) {
        byte[] vps = null;
        byte[] sps = null;
        byte[] pps = null;
        for (byte[] nalu : annexBUnits(annexB)) {
            int type = (nalu[0] >> 1) & 0x3f;
            if (type == 32 && vps == null) {
                vps = nalu;
            } else if (type == 33 && sps == null) {
                sps = nalu;
            } else if (type == 34 && pps == null) {
                pps = nalu;
            }
        }
        if (vps == null || sps == null || pps == null) {
            return null;
        }
        java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
        for (byte[] set : new byte[][]{vps, sps, pps}) {
            out.write(0);
            out.write(0);
            out.write(0);
            out.write(1);
            out.write(set, 0, set.length);
        }
        return new byte[][]{out.toByteArray()};
    }

    /**
     * SPS and PPS as MediaCodec `csd-0`/`csd-1`, each with a four-byte start
     * code, or null when the access unit does not carry both.
     */
    static byte[][] parameterSets(byte[] annexB) {
        byte[] sps = null;
        byte[] pps = null;
        int index = 0;
        while (index + 2 < annexB.length) {
            int codeLength = 0;
            if (index + 3 < annexB.length && annexB[index] == 0 && annexB[index + 1] == 0
                    && annexB[index + 2] == 0 && annexB[index + 3] == 1) {
                codeLength = 4;
            } else if (annexB[index] == 0 && annexB[index + 1] == 0 && annexB[index + 2] == 1) {
                codeLength = 3;
            }
            if (codeLength == 0) {
                index++;
                continue;
            }
            int start = index + codeLength;
            int end = start;
            while (end + 2 < annexB.length) {
                if (annexB[end] == 0 && annexB[end + 1] == 0
                        && (annexB[end + 2] == 1
                        || (end + 3 < annexB.length && annexB[end + 2] == 0 && annexB[end + 3] == 1))) {
                    break;
                }
                end++;
            }
            if (end + 2 >= annexB.length) {
                end = annexB.length;
            }
            if (start < end) {
                int type = annexB[start] & 0x1f;
                if (type == 7 && sps == null) {
                    sps = withStartCode(annexB, start, end);
                } else if (type == 8 && pps == null) {
                    pps = withStartCode(annexB, start, end);
                }
            }
            index = end;
        }
        if (sps == null || pps == null) {
            return null;
        }
        return new byte[][]{sps, pps};
    }

    private static byte[] withStartCode(byte[] source, int start, int end) {
        byte[] out = new byte[4 + (end - start)];
        out[0] = 0;
        out[1] = 0;
        out[2] = 0;
        out[3] = 1;
        System.arraycopy(source, start, out, 4, end - start);
        return out;
    }

    private static byte[][] annexBUnits(byte[] annexB) {
        java.util.ArrayList<byte[]> units = new java.util.ArrayList<>();
        int index = 0;
        int start = -1;
        while (index + 2 < annexB.length) {
            int codeLength = 0;
            if (index + 3 < annexB.length && annexB[index] == 0 && annexB[index + 1] == 0
                    && annexB[index + 2] == 0 && annexB[index + 3] == 1) {
                codeLength = 4;
            } else if (annexB[index] == 0 && annexB[index + 1] == 0 && annexB[index + 2] == 1) {
                codeLength = 3;
            }
            if (codeLength > 0) {
                if (start >= 0 && index > start) {
                    units.add(Arrays.copyOfRange(annexB, start, index));
                }
                index += codeLength;
                start = index;
            } else {
                index++;
            }
        }
        if (start >= 0 && start < annexB.length) {
            units.add(Arrays.copyOfRange(annexB, start, annexB.length));
        }
        return units.toArray(new byte[0][]);
    }
}
