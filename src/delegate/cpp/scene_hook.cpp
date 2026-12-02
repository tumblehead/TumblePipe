// thTumbleViewHook: a measurement spike for TP #133. TumbleView (the Rust
// core behind hdThPlayblast) drawing Houdini's native OBJ/SOP viewport.
//
// Houdini's VK viewport is no Hydra delegate: it is the native GR scene.
// The HDK way into it is a render hook DSO. This one replaces the beauty
// pass (DM_HOOK_BEAUTY, DM_HOOK_REPLACE_NATIVE) in the OBJ/SOP viewer:
//
//   extract  each opaque DM_GeoDetail's GU_Detail into triangles (points,
//            fan-triangulated polygons, corner Cd and N when present), kept
//            by the detail's unique id and a signature of its data ids, so
//            tumbling never extracts again;
//   render   th_render_scene on the GPU path at the viewport's size, with
//            the view's camera and the core's headlight rig;
//   blit     the colour as a PXL_Raster through RV_Utils::drawRaster
//            (premultiplied, blended over Houdini's background), the depth
//            through an R32F image and RV_Utils::copyDepth.
//
// Depth does NOT reach the viewport yet: VK's beauty framebuffer is 4x MSAA
// (D32 reverse depth) and copyDepth is single-sample only, so the grid and
// guides draw over our colour. TH_HOOK_DEPTH=2 still runs the whole depth
// path into a single-sample scratch image, to time it. Writing MSAA depth
// needs a small RV shader that writes gl_FragDepth per sample.
//
// Two more hooks only count: DM_HOOK_BACKGROUND (before native) marks a
// frame's start, DM_HOOK_FOREGROUND (after native) counts the redraw and
// the UI thread's draw time between the two, in every viewer, so native,
// hook and LOP viewports are timed the same way.
//
// The counters are exported (th_hook_*) for hou Python through ctypes.
// Spike code: not shipped, not in the archive.

#include "th_delegate_core.h"

#include <DM/DM_GeoDetail.h>
#include <DM/DM_RenderTable.h>
#include <DM/DM_SceneHook.h>
#include <DM/DM_VPortAgent.h>
#include <GA/GA_Handle.h>
#include <GA/GA_Iterator.h>
#include <GA/GA_PrimitiveTypes.h>
#include <GU/GU_Detail.h>
#include <GU/GU_DetailHandle.h>
#include <GR/GR_CommonDispOption.h>
#include <GUI/GUI_DisplayOption.h>
#include <GUI/GUI_ViewParameter.h>
#include <GUI/GUI_ViewState.h>
#include <OP/OP_Node.h>
#include <CH/CH_Manager.h>
#include <HUSD/HUSD_DataHandle.h>
#include <HUSD/XUSD_Data.h>
#include <LOP/LOP_Node.h>
#include <OP/OP_Context.h>
#include <pxr/pxr.h>
#include <pxr/base/gf/matrix4d.h>
#include <pxr/usd/usd/primRange.h>
#include <pxr/usd/usd/stage.h>
#include <pxr/usd/usdGeom/imageable.h>
#include <pxr/usd/usdGeom/mesh.h>
#include <pxr/usd/usdGeom/primvarsAPI.h>
#include <pxr/usd/usdGeom/tokens.h>
#include <pxr/usd/usdGeom/xformCache.h>
#include <PXL/PXL_Raster.h>
#include <RV/RV_Geometry.h>
#include <RV/RV_Instance.h>
#include <RV/RV_Render.h>
#include <RV/RV_ShaderBlock.h>
#include <RV/RV_ShaderProgram.h>
#include <RV/RV_ShaderVariableSet.h>
#include <RV/RV_VKBuffer.h>
#include <RV/RV_VKMemory.h>
#include <RV/RV_Utils.h>
#include <RV/RV_VKFramebuffer.h>
#include <RV/RV_VKImage.h>
#include <UT/UT_DSOVersion.h>
#include <UT/UT_Matrix4.h>

#ifdef _WIN32
#include <windows.h>  // the HDK's flags define NOMINMAX
#endif

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cstdarg>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <iterator>
#include <string>
#include <thread>
#include <unordered_map>
#include <vector>

namespace {

using Clock = std::chrono::steady_clock;

double Ms(Clock::time_point a, Clock::time_point b)
{
    return std::chrono::duration<double, std::milli>(b - a).count();
}

// ---------------------------------------------------------------------------
// Settings and counters (read and written on the UI thread; Python reaches
// them through the exports below, also on the UI thread).
// ---------------------------------------------------------------------------

struct Settings
{
    int mode = 1;          // 0: native beauty (the hook passes), 1: TumbleView
    int samples = 1;
    int ao = 0;            // ThFrame::ao
    int depth = 1;         // write depth into the viewport
    int zero = 1;          // zero copy: render into Houdini's memory, no readback
    int gpu = 1;
    int aa = -1;           // scene antialiasing exponent to force, -1 leave
    int flip = 1;          // core row 0 is the top: 1 flips the texture
                           // coordinates, 2 copies the rows flipped, 0 none
    int refine = 1;        // zero copy: a draft (1 sample, no AO) while the
                           // view moves, the full look on a worker once still
    int still = 120;       // ms the view holds before the full look starts
    int select = 1;        // zero copy: selected objects outlined, templated faded
    int scope = 3;         // the viewers it draws: 1 OBJ/SOP, 2 LOP, 3 both
};

struct Stats
{
    double probeFrames = 0;
    double beautyFrames = 0;
    double extractMs = 0, renderMs = 0, packMs = 0, blitMs = 0, depthMs = 0, totalMs = 0;
    double extractMax = 0, renderMax = 0, packMax = 0, blitMax = 0, totalMax = 0;
    double rebuilt = 0;       // meshes extracted anew, summed over frames
    double triangles = 0;     // last frame
    double meshes = 0;        // last frame
    double width = 0, height = 0;
    double failures = 0;
    double depthWritten = 0;  // frames whose depth reached the framebuffer
    double lastProbeT = 0;    // seconds since the hook loaded
    double lastBeautyT = 0;
    double frameMs = 0, frameMax = 0, frameCount = 0;  // background to foreground
    double moved = 0;         // meshes whose points alone moved, summed over frames
    double zeroFrames = 0;    // frames drawn through the zero-copy composite
    double draftFrames = 0;   // zero-copy frames drawn as the draft (refine on)
    double refineFrames = 0;  // full-look frames the worker finished and showed
    double refineMs = 0;      // the worker's render time, summed
    double redisplays = 0;    // frames that showed a stored frame, no render
    double refineCancels = 0; // full-look renders cancelled by a change
    double idsFrames = 0;     // frames rendered with the picking ids (selection)
};

Settings g_settings;
Stats g_stats;
Clock::time_point const g_loaded = Clock::now();
FILE* g_log = nullptr;
bool g_loggedSetup = false;

void Log(char const* fmt, ...)
{
    if (!g_log) return;
    va_list args;
    va_start(args, fmt);
    std::vfprintf(g_log, fmt, args);
    va_end(args);
    std::fflush(g_log);
}

int EnvInt(char const* name, int fallback)
{
    char const* v = std::getenv(name);
    return v && *v ? std::atoi(v) : fallback;
}

// TH_HOOK_STDERR=<file>: the core's TH_PLAYBLAST_TIMING lines (Rust
// eprintln: the Win32 handle; C++ fprintf: the CRT's stderr) go to a file.
void RedirectStderr()
{
#ifdef _WIN32
    static HANDLE handle = INVALID_HANDLE_VALUE;
    char const* path = std::getenv("TH_HOOK_STDERR");
    if (!path || !*path) return;
    if (handle == INVALID_HANDLE_VALUE) {
        handle = CreateFileA(path, FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr, OPEN_ALWAYS,
                             FILE_ATTRIBUTE_NORMAL, nullptr);
        if (handle == INVALID_HANDLE_VALUE) return;
        std::freopen(path, "a", stderr);
        std::setvbuf(stderr, nullptr, _IONBF, 0);
    }
    if (GetStdHandle(STD_ERROR_HANDLE) != handle) SetStdHandle(STD_ERROR_HANDLE, handle);
#endif
}

// ---------------------------------------------------------------------------
// Geometry: a GU_Detail as one ThMeshView, kept between frames.
// ---------------------------------------------------------------------------

struct Mesh
{
    uint64_t signature = 0;      // everything the triangles are made of
    uint64_t topoSignature = 0;  // the same less the points' positions
    uint64_t version = 0;
    uint64_t topology = 0;       // ThMeshView::topology: kept while only P moves
    std::vector<float> points;
    std::vector<uint32_t> triangles;
    std::vector<float> cornerColors;   // 9 per triangle, or empty
    std::vector<float> cornerNormals;  // 9 per triangle, or empty
    float base[3] = {0.6f, 0.6f, 0.6f};
    size_t skipped = 0;                // primitives that are not closed polygons
    bool seen = false;
};

uint64_t Mix(uint64_t h, uint64_t v)
{
    h ^= v + 0x9e3779b97f4a7c15ull + (h << 6) + (h >> 2);
    return h;
}

// The detail's data ids less P's (and less the meta cache count, which
// moves with any edit): what stays while only the points move, so a new
// signature at the same topology signature is a points-only update.
uint64_t TopologySignature(GU_Detail const& gdp, GA_Attribute const* cd, GA_Attribute const* n)
{
    uint64_t h = 1469598103934665603ull;
    h = Mix(h, static_cast<uint64_t>(gdp.getPrimitiveList().getDataId()));
    h = Mix(h, static_cast<uint64_t>(gdp.getTopology().getDataId()));
    h = Mix(h, static_cast<uint64_t>(gdp.getNumPoints()));
    h = Mix(h, static_cast<uint64_t>(gdp.getNumPrimitives()));
    h = Mix(h, cd ? static_cast<uint64_t>(cd->getDataId()) + 1 : 0);
    h = Mix(h, n ? static_cast<uint64_t>(n->getDataId()) + 1 : 0);
    h = Mix(h, cd ? static_cast<uint64_t>(cd->getOwner()) : 7);
    h = Mix(h, n ? static_cast<uint64_t>(n->getOwner()) : 7);
    return h;
}

uint64_t Signature(GU_Detail const& gdp, uint64_t topology)
{
    uint64_t h = Mix(topology, static_cast<uint64_t>(gdp.getMetaCacheCount()));
    return Mix(h, static_cast<uint64_t>(gdp.getP()->getDataId()));
}

// The points alone, in point order: a points-only update.
void ExtractPoints(GU_Detail const& gdp, Mesh& mesh)
{
    mesh.points.resize(static_cast<size_t>(gdp.getNumPoints()) * 3);
    GA_ROHandleV3 P(gdp.getP());
    size_t i = 0;
    GA_Offset start, end;
    for (GA_Iterator it(gdp.getPointRange()); it.blockAdvance(start, end);) {
        for (GA_Offset off = start; off < end; ++off, ++i) {
            UT_Vector3F const p = P.get(off);
            mesh.points[i * 3 + 0] = p.x();
            mesh.points[i * 3 + 1] = p.y();
            mesh.points[i * 3 + 2] = p.z();
        }
    }
}

// The first of vertex, point, primitive, detail that has the attribute.
GA_Attribute const* Find(GU_Detail const& gdp, bool normal)
{
    static GA_AttributeOwner const owners[] = {GA_ATTRIB_VERTEX, GA_ATTRIB_POINT, GA_ATTRIB_PRIMITIVE,
                                               GA_ATTRIB_DETAIL};
    for (GA_AttributeOwner owner : owners) {
        if (normal && owner == GA_ATTRIB_DETAIL) break;
        GA_Attribute const* a = normal ? gdp.findNormalAttribute(owner) : gdp.findDiffuseAttribute(owner);
        if (a && a->getTupleSize() >= 3) return a;
    }
    return nullptr;
}

void Extract(GU_Detail const& gdp, Mesh& mesh)
{
    mesh.points.clear();
    mesh.triangles.clear();
    mesh.cornerColors.clear();
    mesh.cornerNormals.clear();
    mesh.skipped = 0;

    GA_Attribute const* cdAttr = Find(gdp, false);
    GA_Attribute const* nAttr = Find(gdp, true);

    // Points by index; offsets mapped to indices.
    GA_Size const npts = gdp.getNumPoints();
    mesh.points.resize(static_cast<size_t>(npts) * 3);
    std::vector<uint32_t> index(static_cast<size_t>(gdp.getNumPointOffsets()), 0);
    {
        GA_ROHandleV3 P(gdp.getP());
        uint32_t i = 0;
        GA_Offset start, end;
        for (GA_Iterator it(gdp.getPointRange()); it.blockAdvance(start, end);) {
            for (GA_Offset off = start; off < end; ++off, ++i) {
                UT_Vector3F const p = P.get(off);
                mesh.points[i * 3 + 0] = p.x();
                mesh.points[i * 3 + 1] = p.y();
                mesh.points[i * 3 + 2] = p.z();
                index[off] = i;
            }
        }
    }

    // Triangle count first, to size the arrays once.
    size_t tris = 0;
    {
        GA_Offset start, end;
        for (GA_Iterator it(gdp.getPrimitiveRange()); it.blockAdvance(start, end);) {
            for (GA_Offset prim = start; prim < end; ++prim) {
                if (gdp.getPrimitiveTypeId(prim) != GA_PRIMPOLY || !gdp.getPrimitiveClosedFlag(prim)) continue;
                GA_Size const n = gdp.getPrimitiveVertexCount(prim);
                if (n >= 3) tris += static_cast<size_t>(n - 2);
            }
        }
    }
    mesh.triangles.resize(tris * 3);

    GA_AttributeOwner const cdOwner = cdAttr ? cdAttr->getOwner() : GA_ATTRIB_INVALID;
    GA_AttributeOwner const nOwner = nAttr ? nAttr->getOwner() : GA_ATTRIB_INVALID;
    GA_ROHandleV3 cd(cdAttr);
    GA_ROHandleV3 nrm(nAttr);
    bool const cornerCd = cdAttr && cdOwner != GA_ATTRIB_DETAIL;
    if (cdAttr && cdOwner == GA_ATTRIB_DETAIL) {
        UT_Vector3F const c = cd.get(GA_Offset(0));
        mesh.base[0] = c.x();
        mesh.base[1] = c.y();
        mesh.base[2] = c.z();
    }
    if (cornerCd) mesh.cornerColors.resize(tris * 9);
    if (nAttr) mesh.cornerNormals.resize(tris * 9);

    auto valueAt = [&](GA_ROHandleV3 const& h, GA_AttributeOwner owner, GA_Offset prim, GA_Offset vtx) {
        switch (owner) {
        case GA_ATTRIB_VERTEX: return h.get(vtx);
        case GA_ATTRIB_POINT: return h.get(gdp.vertexPoint(vtx));
        case GA_ATTRIB_PRIMITIVE: return h.get(prim);
        default: return h.get(GA_Offset(0));
        }
    };

    size_t t = 0;
    GA_Offset start, end;
    for (GA_Iterator it(gdp.getPrimitiveRange()); it.blockAdvance(start, end);) {
        for (GA_Offset prim = start; prim < end; ++prim) {
            if (gdp.getPrimitiveTypeId(prim) != GA_PRIMPOLY || !gdp.getPrimitiveClosedFlag(prim)) {
                ++mesh.skipped;
                continue;
            }
            GA_OffsetListRef const vtx = gdp.getPrimitiveVertexList(prim);
            GA_Size const n = vtx.size();
            if (n < 3) continue;
            // Houdini's polygons wind clockwise seen from the front; the core
            // takes counter-clockwise, so each fan triangle is (0, i + 1, i).
            for (GA_Size i = 1; i + 1 < n; ++i, ++t) {
                GA_Offset const corner[3] = {vtx(0), vtx(i + 1), vtx(i)};
                for (int c = 0; c < 3; ++c) {
                    mesh.triangles[t * 3 + c] = index[gdp.vertexPoint(corner[c])];
                    if (cornerCd) {
                        UT_Vector3F const v = valueAt(cd, cdOwner, prim, corner[c]);
                        std::memcpy(&mesh.cornerColors[t * 9 + c * 3], v.data(), 3 * sizeof(float));
                    }
                    if (nAttr) {
                        UT_Vector3F const v = valueAt(nrm, nOwner, prim, corner[c]);
                        std::memcpy(&mesh.cornerNormals[t * 9 + c * 3], v.data(), 3 * sizeof(float));
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The beauty hook.
// ---------------------------------------------------------------------------

// A LOP stage's mesh as last read: the arrays it was made from (kept to
// compare with at the next read) and what was made of them.
struct StageMesh
{
    Mesh mesh;
    PXR_NS::VtVec3fArray points, colors;
    PXR_NS::VtIntArray counts, indices, colorIndices;
    PXR_NS::TfToken orientation, interpolation;
};

// A UsdGeomMesh at `t` into `sm.mesh`: points, fan triangles (winding turned
// for a left-handed mesh), displayColor as the base colour or per corner.
// Face-varying and uniform colours follow their faces; anything else the
// core shades in the base colour. Returns 0 when nothing changed (the same
// arrays as at the last read: shared by the stage, or equal), 1 when only
// the points moved (the triangles and colours kept: the core knows them by
// address), 2 when rebuilt. A LOP recook writes the arrays anew, so they are
// compared by value (VtArray's == tries identity first): far cheaper than
// a rebuild and the upload that follows it.
int ReadUsdMesh(PXR_NS::UsdGeomMesh const& usd, PXR_NS::UsdTimeCode t, StageMesh& sm)
{
    using namespace PXR_NS;
    VtVec3fArray points, colors;
    VtIntArray counts, indices, colorIndices;
    TfToken orientation, interpolation;
    usd.GetPointsAttr().Get(&points, t);
    usd.GetFaceVertexCountsAttr().Get(&counts, t);
    usd.GetFaceVertexIndicesAttr().Get(&indices, t);
    usd.GetOrientationAttr().Get(&orientation, t);
    UsdGeomPrimvar const color = UsdGeomPrimvarsAPI(usd.GetPrim()).GetPrimvar(UsdGeomTokens->primvarsDisplayColor);
    if (color) {
        color.Get(&colors, t);
        color.GetIndices(&colorIndices, t);
        interpolation = color.GetInterpolation();
    }
    Mesh& mesh = sm.mesh;
    bool const sameTopology = mesh.version != 0 && orientation == sm.orientation &&
                              interpolation == sm.interpolation && counts == sm.counts && indices == sm.indices &&
                              colors == sm.colors && colorIndices == sm.colorIndices;
    if (sameTopology && points == sm.points) return 0;
    if (sameTopology && points.size() == sm.points.size()) {
        sm.points = points;
        std::memcpy(mesh.points.data(), points.cdata(), points.size() * 3 * sizeof(float));
        return 1;
    }
    sm.points = points;
    sm.counts = counts;
    sm.indices = indices;
    sm.colors = colors;
    sm.colorIndices = colorIndices;
    sm.orientation = orientation;
    sm.interpolation = interpolation;

    mesh.points.clear();
    mesh.triangles.clear();
    mesh.cornerColors.clear();
    mesh.cornerNormals.clear();
    mesh.skipped = 0;
    bool const left = orientation == UsdGeomTokens->leftHanded;
    mesh.points.resize(points.size() * 3);
    if (!points.empty()) std::memcpy(mesh.points.data(), points.cdata(), points.size() * 3 * sizeof(float));
    // Per triangle corner: its face-vertex position and its face.
    std::vector<uint32_t> faceVertex, face;
    size_t start = 0;
    uint32_t const npts = static_cast<uint32_t>(points.size());
    for (size_t f = 0; f < counts.size(); ++f) {
        int const n = counts[f];
        if (n < 3 || start + n > indices.size()) {
            ++mesh.skipped;
            start += std::max(n, 0);
            continue;
        }
        for (int k = 1; k + 1 < n; ++k) {
            size_t corner[3] = {start, start + k, start + k + 1};
            if (left) std::swap(corner[1], corner[2]);
            bool ok = true;
            for (size_t c : corner) ok = ok && static_cast<uint32_t>(indices[c]) < npts;
            if (!ok) continue;
            for (size_t c : corner) {
                mesh.triangles.push_back(static_cast<uint32_t>(indices[c]));
                faceVertex.push_back(static_cast<uint32_t>(c));
                face.push_back(static_cast<uint32_t>(f));
            }
        }
        start += n;
    }
    mesh.base[0] = mesh.base[1] = mesh.base[2] = 0.6f;
    if (colors.empty()) return 2;
    // An indexed primvar: value i is colors[colorIndices[i]].
    auto value = [&](size_t i, GfVec3f& out) {
        if (!colorIndices.empty()) {
            if (i >= colorIndices.size()) return false;
            int const j = colorIndices[i];
            if (j < 0 || static_cast<size_t>(j) >= colors.size()) return false;
            out = colors[j];
            return true;
        }
        if (i >= colors.size()) return false;
        out = colors[i];
        return true;
    };
    size_t const count = colorIndices.empty() ? colors.size() : colorIndices.size();
    auto corners = [&](auto&& index) {
        mesh.cornerColors.resize(mesh.triangles.size() * 3);
        for (size_t c = 0; c < mesh.triangles.size(); ++c) {
            GfVec3f v(0.6f);
            value(index(c), v);
            mesh.cornerColors[c * 3] = v[0];
            mesh.cornerColors[c * 3 + 1] = v[1];
            mesh.cornerColors[c * 3 + 2] = v[2];
        }
    };
    if (interpolation == UsdGeomTokens->constant || count == 1) {
        GfVec3f v(0.6f);
        value(0, v);
        std::copy(v.data(), v.data() + 3, mesh.base);
    } else if (interpolation == UsdGeomTokens->vertex || interpolation == UsdGeomTokens->varying) {
        corners([&](size_t c) { return static_cast<size_t>(mesh.triangles[c]); });
    } else if (interpolation == UsdGeomTokens->uniform) {
        corners([&](size_t c) { return static_cast<size_t>(face[c]); });
    } else if (interpolation == UsdGeomTokens->faceVarying) {
        corners([&](size_t c) { return static_cast<size_t>(faceVertex[c]); });
    }
    return 2;
}

struct Shared
{
    ThCache* cache = nullptr;
    std::unordered_map<exint, Mesh> meshes;  // by GA_Detail unique id
    std::unordered_map<std::string, StageMesh> stageMeshes;  // LOP viewer: by prim path
    uint64_t nextVersion = 1;
    std::vector<float> color, depth;         // the core's output
    std::vector<float> zbuf;                 // window depth for Houdini
    RV_VKImagePtr depthImage;
    RV_VKImagePtr scratchDepth;              // depth 2: where it lands instead
    int depthW = 0, depthH = 0;
};

Shared& TheShared()
{
    static Shared s;
    return s;
}

// ---------------------------------------------------------------------------
// Zero copy (TP #133 step 2): the core renders into memory Houdini's own
// Vulkan device allocated, and a small RV shader (glsl/tumbleview/VK/
// th_composite.prog) draws it into the beauty framebuffer, colour and depth.
// ---------------------------------------------------------------------------

// One exportable buffer the core imports, with the descriptor set and the
// uniform block that draw it. Three of them in turn, so the core never
// writes a buffer whose earlier frame Houdini's queue may still read.
struct Slot
{
    RV_VKBufferPtr buffer;
    ThShared* imported = nullptr;
    exint bytes = 0;
    UT_UniquePtr<RV_ShaderVariableSet> set;
    UT_UniquePtr<RV_ShaderBlock> block;
    uint64_t generation = 0;   // bumped for each frame rendered into it
    uint64_t layout[12] = {};  // th_shared_layout of that frame

    void release()
    {
        th_shared_free(imported);
        imported = nullptr;
        set.reset();
        block.reset();
        buffer.reset();
        bytes = 0;
    }
};

// The composite's descriptor set (glsl th_composite.frag) and its bindings.
constexpr int kSet = RV_SET_SHADER;
constexpr int kPixels = 0;
constexpr int kParms = 1;

struct ZeroCopy
{
    int state = 0;  // 0 not tried, 1 ready, -1 unavailable (readback)
    uint8_t uuid[16] = {};
    RV_ShaderProgram* program = nullptr;
    UT_UniquePtr<RV_Geometry> triangle;  // the one triangle that covers the view
    Slot slots[3];
    int next = 0;
    Slot refineSlots[2];  // the worker's, in turn
    int refineNext = 0;
    double importMs = 0;

    // Whether the core can render into Houdini's memory: one GPU, Vulkan on
    // both sides, the composite shader found.
    bool ready(RV_Render* rv)
    {
        if (state != 0) return state > 0;
        state = -1;
        RV_Instance* inst = rv->instance();
        uint8_t core[16] = {};
        if (th_device_uuid(core) != TH_OK) {
            Log("zero copy off: the core does not draw through Vulkan\n");
            return false;
        }
        inst->getDeviceUUID(*reinterpret_cast<RV_UUID*>(uuid));
        if (std::memcmp(core, uuid, 16) != 0) {
            Log("zero copy off: the core and the viewer are on different GPUs\n");
            return false;
        }
        if (!inst->extEnabled("VK_KHR_external_memory_win32")) {
            Log("zero copy off: the viewer's device has no %s\n", "VK_KHR_external_memory_win32");
            return false;
        }
        program = RV_ShaderProgram::loadShaderProgram(inst, "tumbleview/VK/th_composite.prog");
        if (!program || !program->getBinding(kSet, kPixels) || !program->getBinding(kSet, kParms)) {
            Log("zero copy off: tumbleview/VK/th_composite.prog not found on HOUDINI_GLSL_PATH\n");
            return false;
        }
        triangle = UTmakeUnique<RV_Geometry>();
        triangle->setName("thTumbleViewComposite");
        triangle->setNumPoints(3);
        triangle->createAttribute("P", RV_GPU_FLOAT32, 3);
        triangle->connectAllPrims(0, RV_PRIM_TRIANGLES);
        if (!triangle->populateBuffers(rv)) {
            Log("zero copy off: no geometry for the composite\n");
            return false;
        }
        float const corners[9] = {-1, -1, 0, 3, -1, 0, -1, 3, 0};
        triangle->getAttribute("P")->uploadData(rv, corners, sizeof(corners));
        state = 1;
        Log("zero copy on\n");
        return true;
    }

    // The next slot, holding at least `bytes` (made anew, a quarter larger,
    // when it does not); null when Houdini's memory could not be shared.
    Slot* take(RV_Render* rv, exint bytes)
    {
        Slot& slot = slots[next];
        next = (next + 1) % 3;
        return fill(rv, slot, bytes);
    }

    // The worker's next slot (as take).
    Slot* takeRefine(RV_Render* rv, exint bytes)
    {
        Slot& slot = refineSlots[refineNext];
        refineNext = (refineNext + 1) % 2;
        return fill(rv, slot, bytes);
    }

    Slot* fill(RV_Render* rv, Slot& slot, exint bytes)
    {
        if (slot.imported && slot.bytes >= bytes) return &slot;
        auto const t0 = Clock::now();
        slot.release();
        RV_Instance* inst = rv->instance();
        exint const size = bytes + bytes / 4;
        slot.buffer = RV_VKBuffer::allocate(inst, size, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT,
                                            RV_MEM_OPENGL_EXPORTABLE, VK_FORMAT_UNDEFINED, "thTumbleViewShared");
        if (!slot.buffer) {
            Log("could not allocate a %lld-byte exportable buffer\n", static_cast<long long>(size));
            return nullptr;
        }
        RV_VKMemory& memory = slot.buffer->getMemory();
        SYS_Handle const handle = memory.exportMemory(inst);
        if (!handle.isValid()) {
            Log("the shared buffer's memory did not export\n");
            slot.release();
            return nullptr;
        }
        // A dedicated allocation is its own memory object; a suballocation
        // lies at an offset in a larger one whose size VMA does not say,
        // which an opaque handle's import must match.
        uint64_t const offset = static_cast<uint64_t>(memory.getOffset());
        uint64_t const allocation = memory.isDedicated() ? static_cast<uint64_t>(memory.getSize()) : offset + memory.getSize();
        int32_t const status = th_shared_import(handle.winHandle(), allocation, offset, static_cast<uint64_t>(size),
                                                memory.isDedicated() ? 1u : 0u, uuid, &slot.imported);
        Log("shared buffer %lld bytes: memory %s, offset %llu, size %llu: import %d\n", static_cast<long long>(size),
            memory.isDedicated() ? "dedicated" : "suballocated", static_cast<unsigned long long>(offset),
            static_cast<unsigned long long>(memory.getSize()), status);
        if (status != TH_OK) {
            slot.release();
            return nullptr;
        }
        slot.bytes = size;
        slot.set = program->createSet(inst, kSet);
        slot.block.reset(RV_ShaderBlock::create(inst, *program->getBinding(kSet, kParms), "thTumbleViewParms"));
        if (!slot.set || !slot.block || !slot.set->attachBuffer(inst, kPixels, slot.buffer.get()) ||
            !slot.set->attachBufferBlock(inst, kParms, slot.block.get())) {
            Log("the composite's descriptor set did not take the shared buffer\n");
            slot.release();
            return nullptr;
        }
        importMs += Ms(t0, Clock::now());
        return &slot;
    }

    // Draw `slot`'s frame (w x h, the core's layout) over the beauty
    // framebuffer: colour premultiplied over what is there, depth written
    // to every sample through Houdini's own projection.
    // `flags` (one per view, null for none): the selection drawn from the
    // slot's picking ids, which the frame must have been rendered with.
    bool draw(RV_Render* rv, Slot& slot, int w, int h, int flip, UT_Matrix4D const& projGL,
              UT_Matrix4D const& projHou, bool reverse, int depth, std::vector<uint32_t> const* flags)
    {
        int32_t const size[4] = {w, h, flip, depth};
        float const core[4] = {float(projGL(2, 2)), float(projGL(3, 2)), float(projGL(2, 3)), float(projGL(3, 3))};
        float const hou[4] = {float(projHou(2, 2)), float(projHou(3, 2)), float(projHou(2, 3)), float(projHou(3, 3))};
        float const parms[4] = {reverse ? 1.0f : 0.0f, reverse ? 0.0f : 1.0f, 0, 0};
        bool const select = flags && !flags->empty();
        uint64_t const* l = slot.layout;
        int32_t const ids[4] = {int32_t(l[4] / 4), int32_t(l[5] / 4), int32_t(l[7] / 4), int32_t(l[9] / 4)};
        int32_t const sel[4] = {select ? 1 : 0, 0, 0, 0};
        float const selColor[4] = {1.0f, 0.8f, 0.0f, 1.0f};  // the native selected-object yellow
        float const tmplColor[4] = {0.45f, 0.45f, 0.45f, 1.0f};
        RV_ShaderBlock& b = *slot.block;
        if (!b.bindUniform("size", RV_UNIFORM_INT_VEC4, size, sizeof(size)) ||
            !b.bindUniform("coreProj", RV_UNIFORM_FLOAT_VEC4, core, sizeof(core)) ||
            !b.bindUniform("houProj", RV_UNIFORM_FLOAT_VEC4, hou, sizeof(hou)) ||
            !b.bindUniform("depthParms", RV_UNIFORM_FLOAT_VEC4, parms, sizeof(parms)) ||
            !b.bindUniform("ids", RV_UNIFORM_INT_VEC4, ids, sizeof(ids)) ||
            !b.bindUniform("select", RV_UNIFORM_INT_VEC4, sel, sizeof(sel)) ||
            !b.bindUniform("selColor", RV_UNIFORM_FLOAT_VEC4, selColor, sizeof(selColor)) ||
            !b.bindUniform("tmplColor", RV_UNIFORM_FLOAT_VEC4, tmplColor, sizeof(tmplColor))) {
            Log("the composite's uniforms did not bind\n");
            return false;
        }
        b.uploadBuffer(rv);
        if (select) {
            exint const n = std::min<exint>(static_cast<exint>(flags->size()), static_cast<exint>(l[8] / 4));
            slot.buffer->uploadData(rv, flags->data(), n * static_cast<exint>(sizeof(uint32_t)),
                                    static_cast<exint>(l[7]));
        }
        rv->pushPipeState();
        rv->pushShader(program);
        rv->bindSet(slot.set.get(), program);
        rv->setDepthState(depth != 0, RE_ZALWAYS, depth != 0);
        rv->setBlendEnable(true);
        rv->setBlendFunction(RE_SBLEND_ONE, RE_DBLEND_ONE_MINUS_SRC_ALPHA);
        rv->setCullMode(false);
        rv->draw(triangle.get(), 0);
        rv->unbindSet(slot.set.get());
        rv->popShader();
        rv->popPipeState();
        return true;
    }
};

ZeroCopy& TheZeroCopy()
{
    static ZeroCopy z;
    return z;
}

// The full look rendered on a worker thread (TP #133 step 4) once the view
// holds still, so the UI thread never waits on it: the draft shows until
// the worker is done, and any change cancels it (the core's cancel flag)
// before the UI thread extracts or renders again. One for the process: the
// core's cache takes one call at a time.
struct Refine
{
    std::thread thread;
    std::atomic<uint32_t> cancel{0};
    std::atomic<int> done{0};     // 0 running, 1 drawn, -1 failed or cancelled
    void const* owner = nullptr;  // the viewport's hook it renders for
    uint64_t key = 0;
    Slot* slot = nullptr;
    uint64_t generation = 0;
    bool ids = false;
    ThFrame frame{};
    std::vector<ThMeshView> views;
    std::vector<UT_Matrix4D> transforms;
    double ms = 0;

    ~Refine() { stop(); }  // a joinable thread at exit would terminate

    bool active() const { return thread.joinable(); }

    // Cancel and wait (a cancelled frame ends at the core's next check).
    void stop()
    {
        if (!thread.joinable()) return;
        if (done.load() == 0) {
            cancel.store(1);
            g_stats.refineCancels += 1;
        }
        thread.join();
    }

    void start(ThFrame const& f, std::vector<ThMeshView> const& v, std::vector<UT_Matrix4D> const& t, Slot* into,
               bool withIds, uint64_t k, void const* who, ThCache* cache)
    {
        frame = f;
        views = v;
        transforms = t;
        for (size_t i = 0; i < views.size(); ++i) views[i].transforms = transforms[i].data();
        slot = into;
        generation = ++into->generation;
        ids = withIds;
        key = k;
        owner = who;
        cancel.store(0);
        done.store(0);
        ThShared* shared = into->imported;
        thread = std::thread([this, shared, cache] {
            auto const t0 = Clock::now();
            int32_t const status =
                th_render_scene_shared(&frame, views.data(), static_cast<uint32_t>(views.size()), nullptr, 0, shared,
                                       ids ? 1u : 0u, reinterpret_cast<uint32_t const*>(&cancel), cache);
            ms = Ms(t0, Clock::now());
            done.store(status == TH_OK ? 1 : -1);
        });
    }
};

Refine& TheRefine()
{
    static Refine r;
    return r;
}

// FNV-1a over `n` bytes, continuing `h`.
uint64_t HashBytes(uint64_t h, void const* data, size_t n)
{
    auto const* b = static_cast<unsigned char const*>(data);
    for (size_t i = 0; i < n; ++i) h = (h ^ b[i]) * 0x100000001b3ull;
    return h;
}

// An object's selection flags as th_composite.frag reads them.
uint32_t FlagsOf(DM_GeoDetail const& geo)
{
    uint32_t f = 0;
    if (geo.isSelectedObject()) f |= 1u;
    if (geo.isSecondarySelected()) f |= 2u;
    if (geo.isTemplate()) f |= 4u;
    return f;
}

class BeautyRender : public DM_SceneRenderHook
{
public:
    explicit BeautyRender(DM_VPortAgent& vport) : DM_SceneRenderHook(vport, DM_VIEWPORT_ALL_3D) {}
    ~BeautyRender() override
    {
        if (TheRefine().owner == this) TheRefine().stop();
        th_schedule_free(myValve);
    }
    BeautyRender(BeautyRender const&) = delete;
    BeautyRender& operator=(BeautyRender const&) = delete;

    void viewportClosed() override
    {
        if (TheRefine().owner == this) TheRefine().stop();
        myShown = Shown{};
    }

    bool supportsRenderer(GR_RenderVersion version) override
    {
        return version >= GR_RENDER_GL3;
    }

    bool render(RE_RenderContext r, DM_SceneHookData const& data) override
    {
        if (g_settings.mode == 0) {
            if (TheRefine().owner == this) TheRefine().stop();
            return false;
        }
        RedirectStderr();
        auto const t0 = Clock::now();
        Shared& s = TheShared();
        if (!s.cache) s.cache = th_cache_create();

        int const w = data.view_width;
        int const h = data.view_height;
        if (w <= 0 || h <= 0) return false;

        DM_VPortAgent& vp = viewport();
        int const nobj = vp.getNumOpaqueObjects();
        // The LOP viewer's GR objects hold no geometry of the stage (one
        // detail named after the display LOP, with no GU_Detail behind it):
        // there the meshes come from the display LOP's USD stage instead.
        bool const lops = vp.isLopsView();
        if (!(g_settings.scope & (lops ? 2 : 1))) return false;
        LOP_Node* lop = lops ? CAST_LOPNODE(const_cast<OP_Node*>(getDisplayLOP())) : nullptr;
        if (lops && !lop) return false;
        fpreal const evalTime = CHgetEvalTime();

        // -- what the frame shows, hashed (read only: the worker may still be
        // reading the meshes) -------------------------------------------------
        GUI_ViewParameter& view = vp.getViewStateRef().getViewParameterRef();
        UT_Matrix4D const worldToView = view.getTransformMatrix();
        UT_Matrix4D projGL;
        view.getProjection(projGL, false);
        UT_Matrix4D const worldToClip = worldToView * projGL;
        RV_Render* rv = r.isVulkan() ? r.vkRender() : nullptr;
        bool const zeroPath = rv && g_settings.zero && TheZeroCopy().ready(rv);
        Refine& refine = TheRefine();
        // Any core call below is ours alone: another viewport's worker stops.
        if (!zeroPath || refine.owner != this) refine.stop();
        // The draft keeps the look (AO; th_draft_frame) unless the last one
        // that kept it took longer than 40 ms, as the delegate's drafts do
        // (the same valve: th_schedule_look); a draft that is the frame
        // itself needs no full look.
        bool const look = th_schedule_look(myValve, 0, 0.0) != 0;
        bool const wantRefine =
            zeroPath && g_settings.refine && (g_settings.samples > 1 || (g_settings.ao > 0 && !look));
        bool anySelected = false;
        uint64_t key = 0xcbf29ce484222325ull;
        if (zeroPath) {
            int const settings[8] = {w, h, g_settings.samples, g_settings.ao, g_settings.depth, g_settings.flip,
                                     g_settings.select, g_settings.refine};
            key = HashBytes(key, settings, sizeof(settings));
            key = HashBytes(key, worldToClip.data(), 16 * sizeof(double));
            if (lop) key = StageKey(lop, evalTime, key);
            for (int o = 0; o < nobj && !lop; ++o) {
                DM_GeoDetail geo = vp.getOpaqueObject(o);
                if (!geo.isValid() || !geo.isEnabled() || geo.isGuide() || !geo.isGeometry()) continue;
                uint32_t const flags = FlagsOf(geo);
                anySelected = anySelected || flags != 0;
                for (int d = 0; d < geo.getNumDetails(); ++d) {
                    GU_ConstDetailHandle handle = geo.getDetailHandle(d);
                    if (!handle.isValid()) continue;
                    GU_DetailHandleAutoReadLock lock(handle);
                    GU_Detail const* gdp = lock.getGdp();
                    if (!gdp) continue;
                    uint64_t const sig =
                        Signature(*gdp, TopologySignature(*gdp, Find(*gdp, false), Find(*gdp, true)));
                    UT_Matrix4D const xf = geo.getDetailTransform(d);
                    key = Mix(key, static_cast<uint64_t>(gdp->getUniqueId()));
                    key = Mix(key, sig);
                    key = Mix(key, flags);
                    key = HashBytes(key, xf.data(), 16 * sizeof(double));
                }
            }
        }
        bool const select = zeroPath && g_settings.select && anySelected;
        bool const reverseDepth = rv && rv->isReverseDepth();
        UT_Matrix4D projHouZ;
        view.getProjection(projHouZ, true);
        if (reverseDepth) view.getReverseDepthProjection(projHouZ, false);

        if (zeroPath) {
            ZeroCopy& z = TheZeroCopy();
            if (refine.active() && refine.key != key) refine.stop();
            if (refine.active() && refine.done.load() != 0) {
                bool const ok = refine.done.load() > 0;
                refine.thread.join();
                if (ok && refine.key == myShown.key && refine.slot->generation == refine.generation) {
                    myShown.slot = refine.slot;
                    myShown.generation = refine.generation;
                    myShown.refined = true;
                    th_schedule_look(myValve, 2, 0.0);  // settled: the next tumble tries the look again
                    myShown.ids = refine.ids;
                    g_stats.refineFrames += 1;
                    g_stats.refineMs += refine.ms;
                }
            }
            if (myShown.slot && myShown.key == key && myShown.slot->generation == myShown.generation) {
                // Nothing changed: the stored frame again, and the full look
                // started on the worker once the view has held still.
                if (wantRefine && !myShown.refined && !refine.active() &&
                    Ms(myShown.at, Clock::now()) >= g_settings.still) {
                    std::vector<ThMeshView> views;
                    std::vector<UT_Matrix4D> transforms;
                    size_t triangles = 0, rebuilt = 0, moved = 0;
                    Gather(s, vp, nobj, lop, evalTime, views, transforms, myFlags, triangles, rebuilt, moved);
                    ThFrame frame = MakeFrame(w, h, worldToClip, worldToView);
                    frame.linear_depth = 0;
                    uint64_t layout[12] = {};
                    th_shared_layout(static_cast<uint32_t>(w), static_cast<uint32_t>(h), layout);
                    if (Slot* into = z.takeRefine(rv, static_cast<exint>(layout[11]))) {
                        std::copy(layout, layout + 12, into->layout);
                        refine.start(frame, views, transforms, into, select, key, this, s.cache);
                    }
                }
                bool const drew = z.draw(rv, *myShown.slot, w, h, g_settings.flip ? 1 : 0, projGL, projHouZ,
                                         reverseDepth, g_settings.depth ? 1 : 0,
                                         select && myShown.ids ? &myFlags : nullptr);
                if (drew) {
                    g_stats.redisplays += 1;
                    g_stats.zeroFrames += 1;
                    if (wantRefine && !myShown.refined) vp.requestDraw();  // poll the worker
                    return true;
                }
            }
            // Something changed: the worker's frame is stale.
            refine.stop();
        }

        // -- extract ---------------------------------------------------------
        std::vector<ThMeshView> views;
        std::vector<UT_Matrix4D> transforms;
        size_t triangles = 0, rebuilt = 0, moved = 0;
        Gather(s, vp, nobj, lop, evalTime, views, transforms, myFlags, triangles, rebuilt, moved);
        auto const t1 = Clock::now();

        // -- camera ----------------------------------------------------------
        ThFrame frame = MakeFrame(w, h, worldToClip, worldToView);
        if (wantRefine) {
            // The draft (one sample; the look kept while cheap enough); the
            // full look follows on the worker once still.
            th_draft_frame(&frame, look ? 1u : 0u, &frame);
        }

        RV_Framebuffer* fb = rv ? rv->getDrawFramebuffer() : nullptr;
        // Depth reaches the viewport only through RV_Utils::copyDepth, which
        // takes single-sample images: with the viewport's antialiasing on,
        // the depth is not asked of the core at all.
        // depth 2: with a multisampled framebuffer, the whole depth path is
        // still run (core depth, conversion, upload, copyDepth) into a
        // single-sample scratch image of the same format, to time it.
        bool const singleSample = fb && fb->getSampleCount() <= 1;
        bool const wantDepth =
            g_settings.depth && fb && fb->getDepthImage() && (singleSample || g_settings.depth == 2);
        static int lastSamples = -1;
        if (fb && fb->getSampleCount() != lastSamples) {
            lastSamples = fb->getSampleCount();
            Log("framebuffer %s now %dx%d, %d samples\n", fb->name().c_str(), fb->getWidth(), fb->getHeight(),
                lastSamples);
        }

        // -- zero copy: the frame rendered into Houdini's memory and drawn
        // from there; any failure falls through to the readback below --
        if (zeroPath) {
            ZeroCopy& z = TheZeroCopy();
            uint64_t layout[12] = {};
            th_shared_layout(static_cast<uint32_t>(w), static_cast<uint32_t>(h), layout);
            if (Slot* slot = z.take(rv, static_cast<exint>(layout[11]))) {
                std::copy(layout, layout + 12, slot->layout);
                frame.linear_depth = 0;  // window depth: th_composite.frag turns it Houdini's
                int32_t const status =
                    th_render_scene_shared(&frame, views.data(), static_cast<uint32_t>(views.size()), nullptr, 0,
                                           slot->imported, select ? 1u : 0u, nullptr, s.cache);
                auto const t2 = Clock::now();
                if (status == TH_OK) {
                    slot->generation += 1;
                    bool const drew = z.draw(rv, *slot, w, h, g_settings.flip ? 1 : 0, projGL, projHouZ,
                                             reverseDepth, g_settings.depth ? 1 : 0, select ? &myFlags : nullptr);
                    auto const t3 = Clock::now();
                    if (drew) {
                        Record(t0, t1, t2, t2, t3, 0, rebuilt, moved, triangles, views.size(), w, h,
                               g_settings.depth != 0);
                        g_stats.zeroFrames += 1;
                        g_stats.idsFrames += select ? 1 : 0;
                        myShown = Shown{slot, slot->generation, key, Clock::now(), !wantRefine, select};
                        if (wantRefine) {
                            if (look) th_schedule_look(myValve, 1, Ms(t1, t2));
                            g_stats.draftFrames += 1;
                            vp.requestDraw();  // back to start the full look once still
                        }
                        return true;
                    }
                } else {
                    Log("th_render_scene_shared: %d, reading back instead\n", status);
                }
                frame.linear_depth = 1;
            }
        }
        myShown = Shown{};
        frame.samples = static_cast<uint32_t>(std::max(1, g_settings.samples));
        frame.ao = static_cast<uint32_t>(g_settings.ao);

        size_t const n = static_cast<size_t>(w) * h;
        s.color.resize(n * 4);
        s.depth.resize(n);
        int32_t const status =
            th_render_scene(&frame, views.data(), static_cast<uint32_t>(views.size()), nullptr, 0, s.color.data(),
                            wantDepth ? s.depth.data() : nullptr, nullptr, nullptr, s.cache);
        auto const t2 = Clock::now();
        if (status != TH_OK) {
            g_stats.failures += 1;
            Log("th_render_scene failed: %d\n", status);
            return false;
        }

        // -- pack: the colour as a raster over the core's own buffer (no
        // copy; flip 1 turns it over through the texture coordinates, flip 2
        // copies the rows turned over), the linear depth made Houdini's
        // window depth -----------------------------------------------------
        PXL_Raster raster(PACK_RGBA, PXL_FLOAT32, w, h, 0, 0);
        raster.setColorSpace(PXL_CS_LINEAR);
        std::vector<float> flipped;
        if (g_settings.flip == 2) {
            flipped.resize(n * 4);
            size_t const row = static_cast<size_t>(w) * 4;
            for (int y = 0; y < h; ++y)
                std::memcpy(flipped.data() + y * row, s.color.data() + (h - 1 - y) * row, row * sizeof(float));
            raster.setRaster(flipped.data(), false);
        } else {
            raster.setRaster(s.color.data(), false);
        }
        bool const uvFlip = g_settings.flip == 1;

        bool const reverse = rv && rv->isReverseDepth();
        // Window depth of Houdini's own projection: the same view-axis
        // distance through the matrix the native pass draws with.
        UT_Matrix4D projHou;
        view.getProjection(projHou, true);
        if (reverse) view.getReverseDepthProjection(projHou, false);
        if (wantDepth) {
            double const p22 = projHou(2, 2), p32 = projHou(3, 2), p23 = projHou(2, 3), p33 = projHou(3, 3);
            float const farValue = reverse ? 0.0f : 1.0f;
            s.zbuf.resize(n);
            bool const turn = g_settings.flip != 0;
            for (int y = 0; y < h; ++y) {
                int const src = turn ? (h - 1 - y) : y;
                float const* in = s.depth.data() + static_cast<size_t>(src) * w;
                float* out = s.zbuf.data() + static_cast<size_t>(y) * w;
                for (int x = 0; x < w; ++x) {
                    float const d = in[x];
                    if (d >= 3.0e38f) {
                        out[x] = farValue;
                        continue;
                    }
                    double const z = -static_cast<double>(d);  // view space looks down -z
                    double const zc = z * p22 + p32;
                    double const wc = z * p23 + p33;
                    out[x] = static_cast<float>(std::clamp(zc / wc, 0.0, 1.0));
                }
            }
        }
        auto const t3 = Clock::now();

        // -- blit ------------------------------------------------------------
        bool depthOk = false;
        double depthMs = 0;
        if (rv) {
            if (!g_loggedSetup) {
                g_loggedSetup = true;
                LogSetup(rv, fb, data, worldToView, projGL, projHou, reverse);
            }
            if (wantDepth) {
                auto const d0 = Clock::now();
                depthOk = WriteDepth(rv, fb, s, w, h) && singleSample;
                depthMs = Ms(d0, Clock::now());
            }
            rv->pushPipeState();
            rv->setDepthState(false);
            rv->setBlendEnable(true);
            rv->setBlendFunction(RE_SBLEND_ONE, RE_DBLEND_ONE_MINUS_SRC_ALPHA);
            UT_DimRect const area(0, 0, w, h);
            RV_Utils::drawRaster(rv, &raster, area, UT_Vector2F(0, uvFlip ? 1.0f : 0.0f),
                                 UT_Vector2F(1, uvFlip ? 0.0f : 1.0f), area, 1.0f);
            rv->popPipeState();
        }
        auto const t4 = Clock::now();

        Record(t0, t1, t2, t3, t4, depthMs, rebuilt, moved, triangles, views.size(), w, h, depthOk);
        return true;
    }

private:
    // What the display LOP shows at `time`: its cook and the time.
    static uint64_t StageKey(LOP_Node* lop, fpreal time, uint64_t key)
    {
        key = Mix(key, reinterpret_cast<uintptr_t>(lop));
        key = Mix(key, static_cast<uint64_t>(lop->getCookCount()));
        return HashBytes(key, &time, sizeof(time));
    }

    // The frame's meshes: the stage's in the LOP viewer, else the GR objects'.
    void Gather(Shared& s, DM_VPortAgent& vp, int nobj, LOP_Node* lop, fpreal time, std::vector<ThMeshView>& views,
                std::vector<UT_Matrix4D>& transforms, std::vector<uint32_t>& flags, size_t& triangles,
                size_t& rebuilt, size_t& moved)
    {
        if (lop) {
            ExtractStage(s, lop, time, views, transforms, flags, triangles, rebuilt, moved);
        } else {
            ExtractAll(s, vp, nobj, views, transforms, flags, triangles, rebuilt, moved);
        }
    }

    // The display LOP's stage at `time`: each visible, non-guide UsdGeomMesh
    // (instance proxies too) with its world transform, extracted again only
    // when the LOP recooked or the time moved; meshes whose triangles and
    // colours stayed keep their topology (points-only updates). Point
    // instancers and implicit shapes are not drawn yet.
    void ExtractStage(Shared& s, LOP_Node* lop, fpreal time, std::vector<ThMeshView>& views,
                      std::vector<UT_Matrix4D>& transforms, std::vector<uint32_t>& flags, size_t& triangles,
                      size_t& rebuilt, size_t& moved)
    {
        using namespace PXR_NS;
        uint64_t const key = StageKey(lop, time, 0);
        OP_Context context(time);
        // Only a LOP the viewer has cooked: cooking from inside its draw
        // could wait on the viewer's own stage update. Until then the last
        // meshes stay (the key is left stale, so the next draw looks again).
        bool const cooked = !lop->isCooking(true) && !lop->needToCook(context, true);
        if (key != myStageKey && cooked) {
            myStageKey = key;
            myStageViews.clear();
            myStageTransforms.clear();
            HUSD_AutoReadLock lock(lop->getCookedDataHandle(context));
            UsdStageRefPtr stage = lock.data() ? lock.data()->stage() : UsdStageRefPtr();
            for (auto& [path, sm] : s.stageMeshes) sm.mesh.seen = false;
            if (stage) {
                UsdTimeCode const t(CHgetManager()->getSample(time));  // a LOP stage is timed in frames
                UsdGeomXformCache xforms(t);
                for (UsdPrim const& prim : stage->Traverse(UsdTraverseInstanceProxies())) {
                    if (!prim.IsA<UsdGeomMesh>()) continue;
                    UsdGeomImageable const image(prim);
                    if (image.ComputeVisibility(t) == UsdGeomTokens->invisible) continue;
                    if (image.ComputePurpose() == UsdGeomTokens->guide) continue;
                    std::string const path = prim.GetPath().GetString();
                    StageMesh& sm = s.stageMeshes[path];
                    Mesh& mesh = sm.mesh;
                    int const changed = ReadUsdMesh(UsdGeomMesh(prim), t, sm);
                    if (changed == 2) {
                        mesh.topology = s.nextVersion++;
                        ++rebuilt;
                    } else if (changed == 1) {
                        ++moved;
                    }
                    if (changed) mesh.version = s.nextVersion++;
                    mesh.seen = true;
                    if (mesh.triangles.empty()) continue;
                    UT_Matrix4D xf;
                    GfMatrix4d const world = xforms.GetLocalToWorldTransform(prim);
                    std::memcpy(xf.data(), world.data(), 16 * sizeof(double));
                    myStageTransforms.push_back(xf);
                    ThMeshView v{};
                    v.points = mesh.points.data();
                    v.point_count = static_cast<uint32_t>(mesh.points.size() / 3);
                    v.triangles = mesh.triangles.data();
                    v.triangle_count = static_cast<uint32_t>(mesh.triangles.size() / 3);
                    v.corner_colors = mesh.cornerColors.empty() ? nullptr : mesh.cornerColors.data();
                    std::copy(mesh.base, mesh.base + 3, v.base_color);
                    v.transform_count = 1;
                    v.polygonal = 1;
                    v.key = (std::hash<std::string>{}(path) | (1ull << 63));
                    v.version = mesh.version;
                    v.topology = mesh.topology;
                    myStageViews.push_back(v);
                }
            }
            for (auto it = s.stageMeshes.begin(); it != s.stageMeshes.end();) {
                it = it->second.mesh.seen ? std::next(it) : s.stageMeshes.erase(it);
            }
        }
        views = myStageViews;
        transforms = myStageTransforms;
        for (size_t i = 0; i < views.size(); ++i) views[i].transforms = transforms[i].data();
        flags.assign(views.size(), 0u);
        triangles = 0;
        for (ThMeshView const& v : views) triangles += v.triangle_count;
    }

    uint64_t myStageKey = 0;
    std::vector<ThMeshView> myStageViews;
    std::vector<UT_Matrix4D> myStageTransforms;

    // Every opaque detail into `views` (with their transforms, and per view
    // the object's selection flags), extracting anew only what changed.
    static void ExtractAll(Shared& s, DM_VPortAgent& vp, int nobj, std::vector<ThMeshView>& views,
                           std::vector<UT_Matrix4D>& transforms, std::vector<uint32_t>& flags, size_t& triangles,
                           size_t& rebuilt, size_t& moved)
    {
        for (auto& [id, mesh] : s.meshes) mesh.seen = false;
        views.clear();
        transforms.clear();
        flags.clear();
        views.reserve(nobj);
        transforms.reserve(nobj * 2);
        for (int o = 0; o < nobj; ++o) {
            DM_GeoDetail geo = vp.getOpaqueObject(o);
            if (!geo.isValid() || !geo.isEnabled() || geo.isGuide() || !geo.isGeometry()) continue;
            uint32_t const objectFlags = FlagsOf(geo);
            for (int d = 0; d < geo.getNumDetails(); ++d) {
                GU_ConstDetailHandle handle = geo.getDetailHandle(d);
                if (!handle.isValid()) continue;
                GU_DetailHandleAutoReadLock lock(handle);
                GU_Detail const* gdp = lock.getGdp();
                if (!gdp || gdp->getNumPrimitives() == 0) continue;
                exint const id = gdp->getUniqueId();
                Mesh& mesh = s.meshes[id];
                GA_Attribute const* nAttr = Find(*gdp, true);
                uint64_t const topo = TopologySignature(*gdp, Find(*gdp, false), nAttr);
                uint64_t const sig = Signature(*gdp, topo);
                if (mesh.version == 0 || mesh.signature != sig) {
                    // Only P moved, and no normals of its own to move with
                    // it: the points alone, and the core's buffers updated
                    // in place (ThMeshView::topology).
                    if (mesh.version != 0 && mesh.topoSignature == topo && !nAttr &&
                        mesh.points.size() == static_cast<size_t>(gdp->getNumPoints()) * 3) {
                        ExtractPoints(*gdp, mesh);
                        ++moved;
                    } else {
                        // SOPs that rebuild their output every frame (Copy
                        // to Points, most of a rig's deformers) bump every
                        // data id while the triangles stay the same: the
                        // new triangles and colours held against the last,
                        // and the same ones a points-only update after all.
                        std::vector<uint32_t> oldTriangles;
                        std::vector<float> oldColors;
                        oldTriangles.swap(mesh.triangles);
                        oldColors.swap(mesh.cornerColors);
                        size_t const oldPoints = mesh.points.size();
                        Extract(*gdp, mesh);
                        bool const same = mesh.version != 0 && !nAttr && mesh.points.size() == oldPoints &&
                                          mesh.triangles == oldTriangles && mesh.cornerColors == oldColors;
                        if (same) {
                            // The old arrays back: the core knows a mesh's
                            // triangles and colours by where they lie.
                            mesh.triangles.swap(oldTriangles);
                            mesh.cornerColors.swap(oldColors);
                            ++moved;
                        } else {
                            mesh.topology = s.nextVersion++;
                            ++rebuilt;
                        }
                    }
                    mesh.signature = sig;
                    mesh.topoSignature = topo;
                    mesh.version = s.nextVersion++;
                }
                mesh.seen = true;
                if (mesh.triangles.empty()) continue;
                transforms.push_back(geo.getDetailTransform(d));
                ThMeshView v{};
                v.points = mesh.points.data();
                v.point_count = static_cast<uint32_t>(mesh.points.size() / 3);
                v.triangles = mesh.triangles.data();
                v.triangle_count = static_cast<uint32_t>(mesh.triangles.size() / 3);
                v.corner_normals = mesh.cornerNormals.empty() ? nullptr : mesh.cornerNormals.data();
                v.corner_colors = mesh.cornerColors.empty() ? nullptr : mesh.cornerColors.data();
                std::copy(mesh.base, mesh.base + 3, v.base_color);
                v.transform_count = 1;
                v.polygonal = 1;
                v.key = static_cast<uint64_t>(id) + 1;
                v.version = mesh.version;
                v.topology = mesh.topology;
                views.push_back(v);
                flags.push_back(objectFlags);
                triangles += v.triangle_count;
            }
        }
        // transforms may have reallocated: point the views at them now.
        for (size_t i = 0; i < views.size(); ++i) views[i].transforms = transforms[i].data();
        for (auto it = s.meshes.begin(); it != s.meshes.end();) {
            it = it->second.seen ? std::next(it) : s.meshes.erase(it);
        }
    }

    static ThFrame MakeFrame(int w, int h, UT_Matrix4D const& worldToClip, UT_Matrix4D const& worldToView)
    {
        UT_Matrix4D viewToWorld = worldToView;
        viewToWorld.invert();
        ThFrame frame{};
        frame.width = static_cast<uint32_t>(w);
        frame.height = static_cast<uint32_t>(h);
        std::copy(worldToClip.data(), worldToClip.data() + 16, frame.world_to_clip);
        std::copy(viewToWorld.data(), viewToWorld.data() + 16, frame.view_to_world);
        frame.samples = static_cast<uint32_t>(std::max(1, g_settings.samples));
        frame.shading = 0;
        frame.ao = static_cast<uint32_t>(g_settings.ao);
        frame.alpha = 1;
        frame.gpu = g_settings.gpu ? 1u : 0u;
        frame.linear_depth = 1;
        frame.lighting = 1;  // the camera rig: the native viewport's headlight
        float const identity[9] = {1, 0, 0, 0, 1, 0, 0, 0, 1};
        std::copy(identity, identity + 9, frame.rec709_to_scene);
        return frame;
    }

    // The frame on screen (zero copy): the slot and the frame in it, what
    // it showed, whether it is the full look and has the picking ids.
    struct Shown
    {
        Slot* slot = nullptr;
        uint64_t generation = 0;
        uint64_t key = 0;
        Clock::time_point at{};
        bool refined = false;
        bool ids = false;
    };
    Shown myShown;
    std::vector<uint32_t> myFlags;
    ThSchedule* myValve = th_schedule_create();  // its drafts' look valve alone

    // One drawn frame's times (extract t0..t1, render ..t2, pack ..t3,
    // blit or composite ..t4) into the counters.
    static void Record(Clock::time_point t0, Clock::time_point t1, Clock::time_point t2, Clock::time_point t3,
                       Clock::time_point t4, double depthMs, size_t rebuilt, size_t moved, size_t triangles,
                       size_t meshes, int w, int h, bool depthOk)
    {
        Stats& st = g_stats;
        st.beautyFrames += 1;
        st.extractMs += Ms(t0, t1);
        st.renderMs += Ms(t1, t2);
        st.packMs += Ms(t2, t3);
        st.blitMs += Ms(t3, t4);
        st.depthMs += depthMs;
        st.totalMs += Ms(t0, t4);
        st.extractMax = std::max(st.extractMax, Ms(t0, t1));
        st.renderMax = std::max(st.renderMax, Ms(t1, t2));
        st.packMax = std::max(st.packMax, Ms(t2, t3));
        st.blitMax = std::max(st.blitMax, Ms(t3, t4));
        st.totalMax = std::max(st.totalMax, Ms(t0, t4));
        st.rebuilt += static_cast<double>(rebuilt);
        st.moved += static_cast<double>(moved);
        st.triangles = static_cast<double>(triangles);
        st.meshes = static_cast<double>(meshes);
        st.width = w;
        st.height = h;
        st.depthWritten += depthOk ? 1 : 0;
        st.lastBeautyT = Ms(g_loaded, t4) / 1000.0;
        if (EnvInt("TH_HOOK_VERBOSE", 0)) {
            Log("frame %dx%d meshes %zu tris %zu rebuilt %zu moved %zu: extract %.2f render %.2f pack %.2f blit %.2f "
                "(depth %.2f%s)\n",
                w, h, meshes, triangles, rebuilt, moved, Ms(t0, t1), Ms(t1, t2), Ms(t2, t3), Ms(t3, t4), depthMs,
                depthOk ? "" : ", not written");
        }
    }

    static bool WriteDepth(RV_Render* rv, RV_Framebuffer* fb, Shared& s, int w, int h)
    {
        RV_VKImage* dst = fb->getDepthImage();
        if (!dst || dst->getInfo().getWidth() != w || dst->getInfo().getHeight() != h) return false;
        if (fb->getSampleCount() > 1) {
            if (!s.scratchDepth || s.scratchDepth->getInfo().getWidth() != w ||
                s.scratchDepth->getInfo().getHeight() != h) {
                RV_VKImageCreateInfo info;
                info.setImageType(RV_IMAGE_2D);
                info.setFormat(dst->getInfo().getFormat());
                info.setSize(w, h, 1);
                info.setSamples(1);
                info.setMaxLevelCount(1);
                info.setTextureMinFilter(RV_FILTER_NEAREST);
                info.setTextureMagFilter(RV_FILTER_NEAREST);
                s.scratchDepth = RV_VKImage::allocateImage(rv->instance(), &info, "thTumbleViewScratchDepth");
                if (!s.scratchDepth) return false;
            }
            dst = s.scratchDepth.get();
        }
        if (!s.depthImage || s.depthW != w || s.depthH != h) {
            RV_VKImageCreateInfo info;
            info.setImageType(RV_IMAGE_2D);
            info.setFormat(VK_FORMAT_R32_SFLOAT);
            info.setSize(w, h, 1);
            info.setSamples(1);
            info.setMaxLevelCount(1);
            info.setTextureMinFilter(RV_FILTER_NEAREST);
            info.setTextureMagFilter(RV_FILTER_NEAREST);
            info.setUsageAttachmentBit(false);
            info.setUsageSampledBit(true);
            s.depthImage = RV_VKImage::allocateImage(rv->instance(), &info, "thTumbleViewDepth");
            s.depthW = w;
            s.depthH = h;
            if (!s.depthImage) {
                Log("could not allocate the depth image\n");
                return false;
            }
        }
        bool const rendering = rv->isRendering();
        if (rendering) rv->endRendering();
        bool const up = s.depthImage->uploadData(rv, s.zbuf.data(), static_cast<exint>(s.zbuf.size() * sizeof(float)));
        if (up) RV_Utils::copyDepth(rv, dst, s.depthImage.get());
        if (rendering) rv->beginRendering(RV_IMAGE_LOAD);
        return up;
    }

    static void LogSetup(RV_Render* rv, RV_Framebuffer* fb, DM_SceneHookData const& data,
                         UT_Matrix4D const& worldToView, UT_Matrix4D const& projGL, UT_Matrix4D const& projHou,
                         bool reverse)
    {
        Log("setup: view %dx%d, reverse depth %d, rendering %d\n", data.view_width, data.view_height, reverse ? 1 : 0,
            rv->isRendering() ? 1 : 0);
        if (fb) {
            Log("framebuffer %s: %dx%d, %d samples, %d colour images, clear depth %g\n", fb->name().c_str(),
                fb->getWidth(), fb->getHeight(), fb->getSampleCount(), fb->getNumColorImages(), fb->getClearDepth());
            for (int i = 0; i < fb->getNumColorImages(); ++i) {
                RV_VKImage* img = fb->getColorImage(i);
                if (img)
                    Log("  colour %d: format %d %dx%d samples %d\n", i, int(img->getInfo().getFormat()),
                        img->getInfo().getWidth(), img->getInfo().getHeight(), img->getInfo().getSamples());
            }
            if (RV_VKImage* img = fb->getDepthImage())
                Log("  depth: format %d %dx%d samples %d\n", int(img->getInfo().getFormat()), img->getInfo().getWidth(),
                    img->getInfo().getHeight(), img->getInfo().getSamples());
        } else {
            Log("no draw framebuffer\n");
        }
        auto dump = [](char const* name, UT_Matrix4D const& m) {
            Log("%s:\n", name);
            for (int i = 0; i < 4; ++i) Log("  %g %g %g %g\n", m(i, 0), m(i, 1), m(i, 2), m(i, 3));
        };
        dump("world to view", worldToView);
        dump("projection (gl)", projGL);
        dump("projection (houdini depth)", projHou);
    }
};

// ---------------------------------------------------------------------------
// The redraw counter.
// ---------------------------------------------------------------------------

// The background pass (before native) marks a frame's start; the
// foreground pass (after native) counts the frame and how long the UI
// thread spent between the two: the scene's draw, native or ours.
Clock::time_point g_frameStart{};

class ProbeRender : public DM_SceneRenderHook
{
public:
    ProbeRender(DM_VPortAgent& vport, DM_SceneHookType type)
        : DM_SceneRenderHook(vport, DM_VIEWPORT_ALL_3D), myType(type)
    {
    }
    bool render(RE_RenderContext, DM_SceneHookData const& data) override
    {
        if (myType == DM_HOOK_BACKGROUND) {
            g_frameStart = Clock::now();
            return true;
        }
        auto const now = Clock::now();
        if (g_frameStart.time_since_epoch().count()) {
            double const ms = Ms(g_frameStart, now);
            g_stats.frameMs += ms;
            g_stats.frameMax = std::max(g_stats.frameMax, ms);
            g_stats.frameCount += 1;
            g_frameStart = Clock::time_point{};
        }
        RedirectStderr();
        // aa >= 0: the viewport's scene antialiasing as GR_CommonDispOption
        // keeps it (2^aa samples; 0 = one sample, which copyDepth needs).
        // HOM's setSceneAntialias does not reach the VK viewer's beauty
        // framebuffer in 22.0.508; the display option does, from the next
        // frame on.
        if (data.disp_options) {
            auto& common = const_cast<GUI_DisplayOption*>(data.disp_options)->common();
            static int logged = -100;
            if (common.getSceneAntialias() != logged) {
                logged = common.getSceneAntialias();
                Log("scene antialias option: %d\n", logged);
            }
            if (g_settings.aa >= 0 && common.getSceneAntialias() != g_settings.aa) {
                common.setSceneAntialias(g_settings.aa);
                viewport().requestDraw();
            }
        }
        g_stats.probeFrames += 1;
        g_stats.lastProbeT = Ms(g_loaded, Clock::now()) / 1000.0;
        // TP #133 step 6: what a hook sees in the LOP viewer (said when it
        // changes): the GR objects it could extract, and the LOPs.
        if (viewport().isLopsView()) {
            DM_VPortAgent& vp = viewport();
            int const counts[4] = {vp.getNumOpaqueObjects(), vp.getNumTransparentObjects(), vp.getNumUnlitObjects(),
                                   vp.getNumXRayObjects()};
            OP_Node const* display = getDisplayLOP();
            OP_Node const* current = getCurrentLOP();
            UT_String dpath, cpath;
            if (display) display->getFullPath(dpath);
            if (current) current->getFullPath(cpath);
            int geometry = 0;
            for (int o = 0; o < counts[0]; ++o) {
                DM_GeoDetail geo = vp.getOpaqueObject(o);
                if (geo.isValid() && geo.isGeometry()) ++geometry;
            }
            static std::string last;
            char line[1024];
            std::snprintf(line, sizeof(line),
                          "LOP view: opaque %d (geometry %d), transparent %d, unlit %d, xray %d; display LOP %s, "
                          "current LOP %s\n",
                          counts[0], geometry, counts[1], counts[2], counts[3], dpath.isstring() ? dpath.c_str() : "-",
                          cpath.isstring() ? cpath.c_str() : "-");
            if (last != line) {
                last = line;
                Log("%s", line);
                // Each object: what it is and how much geometry it holds.
                auto describe = [](char const* kind, DM_GeoDetail const& geo) {
                    UT_String obj;
                    if (OP_Node* n = geo.getObject()) n->getFullPath(obj);
                    Log("  %s: object %s, guide %d, geometry %d, template %d, details %d\n", kind,
                        obj.isstring() ? obj.c_str() : "-", geo.isGuide() ? 1 : 0, geo.isGeometry() ? 1 : 0,
                        geo.isTemplate() ? 1 : 0, geo.getNumDetails());
                    for (int d = 0; d < geo.getNumDetails() && d < 8; ++d) {
                        GU_ConstDetailHandle handle = geo.getDetailHandle(d);
                        long long prims = -1, points = -1;
                        if (handle.isValid()) {
                            GU_DetailHandleAutoReadLock lock(handle);
                            if (GU_Detail const* gdp = lock.getGdp()) {
                                prims = gdp->getNumPrimitives();
                                points = gdp->getNumPoints();
                            }
                        }
                        UT_String path = geo.getDescriptivePath(d);
                        Log("    detail %d: %s, %lld prims, %lld points\n", d, path.isstring() ? path.c_str() : "-",
                            prims, points);
                    }
                };
                for (int o = 0; o < counts[0]; ++o) describe("opaque", vp.getOpaqueObject(o));
                for (int o = 0; o < counts[2]; ++o) describe("unlit", vp.getUnlitObject(o));
            }
        }
        return true;
    }

private:
    DM_SceneHookType myType;
};

class BeautyHook : public DM_SceneHook
{
public:
    BeautyHook() : DM_SceneHook("thTumbleView", 0, DM_HOOK_ALL_VIEWS) {}
    DM_SceneRenderHook* newSceneRender(DM_VPortAgent& vport, DM_SceneHookType, DM_SceneHookPolicy) override
    {
        return new BeautyRender(vport);
    }
    void retireSceneRender(DM_VPortAgent&, DM_SceneRenderHook* hook) override { delete hook; }
};

class ProbeHook : public DM_SceneHook
{
public:
    explicit ProbeHook(char const* name) : DM_SceneHook(name, 0, DM_HOOK_ALL_VIEWS) {}
    DM_SceneRenderHook* newSceneRender(DM_VPortAgent& vport, DM_SceneHookType type, DM_SceneHookPolicy) override
    {
        return new ProbeRender(vport, type);
    }
    void retireSceneRender(DM_VPortAgent&, DM_SceneRenderHook* hook) override { delete hook; }
};

}  // namespace

// ---------------------------------------------------------------------------
// Entry point and the exports hou Python reads through ctypes.
// ---------------------------------------------------------------------------

extern "C" {

SYS_VISIBILITY_EXPORT void newRenderHook(DM_RenderTable* table)
{
    if (char const* path = std::getenv("TH_HOOK_LOG"); path && *path) g_log = std::fopen(path, "a");
    // TH_TUMBLEVIEW_VIEWPORT turns TumbleView on as the viewport's beauty
    // pass: 1 (or "obj") in the OBJ/SOP viewer, "lop" in the LOP viewer,
    // "all" in both; unset or 0 leaves Houdini's own (the DSO then passes). On,
    // it draws the TumbleView look (4 samples, probe-gather occlusion),
    // drafting while the view moves. TH_HOOK_* (the TP #133 spike's) still
    // override each setting.
    std::string const enable = std::getenv("TH_TUMBLEVIEW_VIEWPORT") ? std::getenv("TH_TUMBLEVIEW_VIEWPORT") : "";
    // The LOP viewer is opt-in ("lop", "all"): it draws the stage's meshes
    // only, without its guides (docs/viewport.md).
    int const scope = (enable == "1" || enable == "obj") ? 1 : enable == "lop" ? 2 : enable == "all" ? 3 : 0;
    g_settings.scope = scope ? scope : 3;
    g_settings.mode = EnvInt("TH_HOOK_MODE", scope ? 1 : 0);
    g_settings.samples = EnvInt("TH_HOOK_SAMPLES", scope ? 4 : 1);
    g_settings.ao = EnvInt("TH_HOOK_AO", scope ? 2 : 0);
    g_settings.depth = EnvInt("TH_HOOK_DEPTH", 1);
    g_settings.zero = EnvInt("TH_HOOK_ZERO", 1);
    g_settings.gpu = EnvInt("TH_HOOK_GPU", 1);
    g_settings.aa = EnvInt("TH_HOOK_AA", -1);
    g_settings.refine = EnvInt("TH_HOOK_REFINE", 1);
    g_settings.still = EnvInt("TH_HOOK_STILL", 120);
    g_settings.select = EnvInt("TH_HOOK_SELECT", 1);
    RedirectStderr();
    bool const beauty = table->registerSceneHook(new BeautyHook, DM_HOOK_BEAUTY, DM_HOOK_REPLACE_NATIVE);
    // The counting hooks only for measuring (the spike's driver sets a log).
    bool const counting = g_log || EnvInt("TH_HOOK_PROBE", 0);
    bool const start = counting && table->registerSceneHook(new ProbeHook("thTumbleViewFrameStart"),
                                                            DM_HOOK_BACKGROUND, DM_HOOK_BEFORE_NATIVE);
    bool const probe = counting && table->registerSceneHook(new ProbeHook("thTumbleViewProbe"), DM_HOOK_FOREGROUND,
                                                            DM_HOOK_AFTER_NATIVE);
    Log("thTumbleViewHook loaded: beauty %d, frame start %d, probe %d, mode %d\n", beauty ? 1 : 0, start ? 1 : 0,
        probe ? 1 : 0, g_settings.mode);
}

// Set a setting (name: mode, samples, ao, depth, gpu, flip, aa); returns its
// value after, or -1 for an unknown name. A negative value only reads.
SYS_VISIBILITY_EXPORT int th_hook_setting(char const* name, int value)
{
    int* slot = nullptr;
    std::string const key = name ? name : "";
    if (key == "mode") slot = &g_settings.mode;
    else if (key == "samples") slot = &g_settings.samples;
    else if (key == "ao") slot = &g_settings.ao;
    else if (key == "depth") slot = &g_settings.depth;
    else if (key == "zero") slot = &g_settings.zero;
    else if (key == "gpu") slot = &g_settings.gpu;
    else if (key == "flip") slot = &g_settings.flip;
    else if (key == "refine") slot = &g_settings.refine;
    else if (key == "still") slot = &g_settings.still;
    else if (key == "select") slot = &g_settings.select;
    else if (key == "scope") slot = &g_settings.scope;
    else if (key == "aa") {
        if (value >= -1) g_settings.aa = value;
        return g_settings.aa;
    }
    if (!slot) return -1;
    if (value >= 0) *slot = value;
    return *slot;
}

SYS_VISIBILITY_EXPORT void th_hook_reset()
{
    g_stats = Stats{};
}

// The counters, in Stats's order; returns how many were written.
SYS_VISIBILITY_EXPORT int th_hook_stats(double* out, int capacity)
{
    constexpr int count = sizeof(Stats) / sizeof(double);
    int const n = std::min(capacity, count);
    std::memcpy(out, &g_stats, static_cast<size_t>(n) * sizeof(double));
    return n;
}

// Seconds since the hook loaded (the counters' clock).
SYS_VISIBILITY_EXPORT double th_hook_now()
{
    return Ms(g_loaded, Clock::now()) / 1000.0;
}

}  // extern "C"
