package com.gathin.tvhome.stream;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;

/** Golden bytes for the PC↔TV protocol. These must match the Rust tests. */
public class StreamProtocolTest {
    @Test
    public void sourceFormatIsIndependentOfTvUiSize() throws Exception {
        byte[] reply = new byte[] {'R','M','T','R',0,2,0,0,15,0,0,0,8,112,60};
        StreamProtocol.HelloReply format = StreamProtocol.readHelloReply(
                new DataInputStream(new ByteArrayInputStream(reply)));
        assertEquals(3840, format.width);
        assertEquals(2160, format.height);
        assertEquals(60, format.fps);
    }

    @Test
    public void helloIsTheDocumentedGoldenBytes() throws Exception {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        StreamProtocol.writeHello(new DataOutputStream(bytes), "abcd1234", 1920, 1080, 60);
        byte[] expected = new byte[]{
                'R', 'M', 'T', 'V', 0x02,
                0x00, 0x08,
                'a', 'b', 'c', 'd', '1', '2', '3', '4',
                0x00, 0x00, 0x07, (byte) 0x80,
                0x00, 0x00, 0x04, 0x38,
                0x3C,
        };
        assertArrayEquals(expected, bytes.toByteArray());
    }

    @Test
    public void aVideoFrameIsTheDocumentedGoldenBytes() throws Exception {
        byte[] payload = new byte[]{0, 0, 0, 1, 0x65, (byte) 0xAA};
        ByteArrayOutputStream stream = new ByteArrayOutputStream();
        DataOutputStream out = new DataOutputStream(stream);
        out.writeInt(10 + payload.length);
        out.writeLong(1234567890L);
        out.writeByte(StreamProtocol.FLAG_KEYFRAME);
        out.writeByte(StreamProtocol.CODEC_H264);
        out.write(payload);
        out.flush();

        StreamProtocol.Frame frame = StreamProtocol.readFrame(
                new DataInputStream(new ByteArrayInputStream(stream.toByteArray())));
        assertNotNull(frame);
        assertEquals(1234567890L, frame.ptsUs);
        assertTrue(frame.keyframe());
        assertEquals(StreamProtocol.CODEC_H264, frame.codec);
        assertArrayEquals(payload, frame.payload);
    }

    @Test
    public void statsAreTheDocumentedGoldenBytes() throws Exception {
        ByteArrayOutputStream stream = new ByteArrayOutputStream();
        StreamProtocol.writeStats(new DataOutputStream(stream), 60, 7, 2);
        byte[] expected = new byte[]{
                0x00, 0x00, 0x00, 0x16,
                0, 0, 0, 0, 0, 0, 0, 0,
                0x00,
                (byte) 0x81,
                0x00, 0x00, 0x00, 0x3C,
                0x00, 0x00, 0x00, 0x07,
                0x00, 0x00, 0x00, 0x02,
        };
        assertArrayEquals(expected, stream.toByteArray());
    }

    @Test
    public void parameterSetsAreExtractedFromAKeyframe() {
        byte[] keyframe = new byte[]{
                0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1F,
                0, 0, 0, 1, 0x68, (byte) 0xCE, 0x38, (byte) 0x80,
                0, 0, 0, 1, 0x65, (byte) 0x88, (byte) 0x84,
        };
        byte[][] sets = StreamProtocol.parameterSets(keyframe);
        assertNotNull(sets);
        assertArrayEquals(new byte[]{0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1F}, sets[0]);
        assertArrayEquals(new byte[]{0, 0, 0, 1, 0x68, (byte) 0xCE, 0x38, (byte) 0x80}, sets[1]);
        assertTrue(StreamProtocol.isKeyframe(keyframe));
    }

    @Test
    public void aDeltaFrameHasNoParameterSets() {
        byte[] delta = new byte[]{0, 0, 0, 1, 0x41, (byte) 0x9A};
        assertNull(StreamProtocol.parameterSets(delta));
        assertFalse(StreamProtocol.isKeyframe(delta));
    }

    @Test
    public void mixedStartCodeLengthsStillFindBothParameterSets() {
        byte[] keyframe = new byte[]{
                0, 0, 1, 0x67, 0x42, 0x00, 0x1F,
                0, 0, 0, 1, 0x68, (byte) 0xCE, 0x38, (byte) 0x80,
                0, 0, 1, 0x65, (byte) 0x88, (byte) 0x84,
        };
        byte[][] sets = StreamProtocol.parameterSets(keyframe);
        assertNotNull(sets);
        assertArrayEquals(new byte[]{0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1F}, sets[0]);
        assertTrue(StreamProtocol.isKeyframe(keyframe));
    }

    @Test
    public void anOversizedFrameIsRejectedBeforeAllocating() throws Exception {
        ByteArrayOutputStream stream = new ByteArrayOutputStream();
        DataOutputStream out = new DataOutputStream(stream);
        out.writeInt(StreamProtocol.MAX_BODY_BYTES + 11);
        out.flush();
        try {
            StreamProtocol.readFrame(new DataInputStream(new ByteArrayInputStream(stream.toByteArray())));
            throw new AssertionError("oversized frame accepted");
        } catch (java.io.IOException expected) {
            assertTrue(expected.getMessage().contains("invalid frame length"));
        }
    }

    @Test
    public void aClosedConnectionReturnsNullBetweenMessages() throws Exception {
        assertNull(StreamProtocol.readFrame(
                new DataInputStream(new ByteArrayInputStream(new byte[0]))));
    }
}
