// A TumbleView frame drawn over the beauty framebuffer (TP #133). The core
// wrote it into this buffer on the same GPU (src/gpu/interop.rs Layout):
// width * height linear RGBA, premultiplied, row 0 at the top, then as
// many window depths through the core's own GL projection (1: nothing);
// with selection on (ids.w), per texel the drawn mesh and instance (two
// ints, rows ids.y floats apart), one uint of flags per view the hook
// wrote (1 selected, 2 secondary selected, 4 templated) and per drawn mesh
// the view it came from.
layout(set = 4, binding = 0) readonly buffer TVPixels
{
    float tvData[];
};

layout(set = 4, binding = 1) uniform TVParms
{
    ivec4 size;        // width, height, flip rows (1), write depth (1)
    vec4  coreProj;    // the core's projection: p22, p32, p23, p33
    vec4  houProj;     // Houdini's depth projection: p22, p32, p23, p33
    vec4  depthParms;  // reverse depth (1), the far value, -, -
    ivec4 ids;         // offsets in floats: ids, ids row, flags, map
    ivec4 select;      // selection on (1), -, -, -
    vec4  selColor;    // the selected outline
    vec4  tmplColor;   // what templated objects fade towards
};

// The flags of the view texel `q` sees (0: none or no ids).
uint flagsAt(ivec2 q)
{
    if (q.x < 0 || q.y < 0 || q.x >= size.x || q.y >= size.y)
        return 0u;
    int y = size.z != 0 ? size.y - 1 - q.y : q.y;
    int mesh = floatBitsToInt(tvData[ids.x + y * ids.y + q.x * 2]);
    if (mesh < 0)
        return 0u;
    uint view = floatBitsToUint(tvData[ids.w + mesh]);
    if (view == 0xffffffffu || view >= 65536u)
        return 0u;
    return floatBitsToUint(tvData[ids.z + int(view)]);
}

layout(location = 0) out vec4 cval;

void main()
{
    ivec2 p = ivec2(gl_FragCoord.xy);
    if (p.x >= size.x || p.y >= size.y)
        discard;
    int y = size.z != 0 ? size.y - 1 - p.y : p.y;
    int i = y * size.x + p.x;
    cval = vec4(tvData[i * 4], tvData[i * 4 + 1], tvData[i * 4 + 2], tvData[i * 4 + 3]);

    // Selection: templated objects faded, selected ones outlined where
    // their flags change within two pixels (as hydra_simple_comp's
    // OUTLINE_SELECTION), the inside lightly tinted.
    if (select.x != 0)
    {
        uint f = flagsAt(p);
        if ((f & 4u) != 0u)
            cval.rgb = mix(cval.rgb, tmplColor.rgb * cval.a, 0.6);
        uint sel = f & 3u;
        if (sel != 0u)
            cval.rgb = mix(cval.rgb, selColor.rgb * cval.a, 0.12);
        float edge = 0.0;
        for (int dy = -2; dy <= 2; ++dy)
            for (int dx = -2; dx <= 2; ++dx)
            {
                uint n = flagsAt(p + ivec2(dx, dy)) & 3u;
                if (n != sel && (n != 0u || sel != 0u))
                    edge = max(edge, 1.0 - 0.25 * float(max(abs(dx), abs(dy)) - 1));
            }
        if (edge > 0.0)
        {
            vec4 o = vec4(selColor.rgb, 1.0);
            cval = mix(cval, o, edge);
        }
    }

    // The core's window depth to the view axis, then through Houdini's
    // projection: the depth the native pass would have written there. A
    // depth sample written per fragment lands in every covered sample of
    // the multisampled framebuffer.
    float d = tvData[size.x * size.y * 4 + i];
    float z = depthParms.y;
    if (d < 1.0)
    {
        float ndc = 2.0 * d - 1.0;
        float vz = (coreProj.y - ndc * coreProj.w) / (ndc * coreProj.z - coreProj.x);
        z = (vz * houProj.x + houProj.y) / (vz * houProj.z + houProj.w);
        z = depthParms.x != 0.0 ? clamp(z, 0.000001, 1.0) : clamp(z, 0.0, 0.999999);
    }
    gl_FragDepth = z;
}
