precision highp float;

#ifdef GLES3
#define ATTR in
#define VOUT out
#define VIN in
#define FRAGCOLOR fragColor
#define TEX texture
out vec4 fragColor;
#else
#define ATTR attribute
#define VOUT varying
#define VIN varying
#define FRAGCOLOR gl_FragColor
#define TEX texture2D
#endif

