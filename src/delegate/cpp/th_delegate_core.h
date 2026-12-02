// C ABI of the Rust core (src/ffi.rs). Both sides assert each struct's size
// and its last field's offset (the static_asserts at the end; src/ffi.rs at
// compile time), and the core's the_header_mirrors_the_abi test checks this
// file's fields (names and types, in order), numbers and return codes are its
// own.

#pragma once

#include <cstddef>
#include <cstdint>

// What th_render_scene and th_mesh_normals return
// (src/lib.rs).
constexpr int32_t TH_OK = 0;         // done
constexpr int32_t TH_ERR_ARGS = 1;   // a null pointer, or an empty image
constexpr int32_t TH_ERR_PANIC = 2;  // the core panicked; the buffers are undefined
constexpr int32_t TH_CANCELLED = 3;  // the cancel flag was set; nothing was written
constexpr int32_t TH_UNSUPPORTED = 4; // not done this way (th_render_scene_shared); the caller falls back

extern "C" {

// Opaque: a texture the core has shrunk and keeps (src/texture.rs).
struct ThTexture;

// Opaque: a dome light's texture made its light (src/dome.rs), kept by the
// core for the process.
struct ThDome;

// Opaque: what a render delegate keeps between frames (src/ffi.rs ThCache):
// on the GPU path, its meshes' geometry and its textures on the card.
struct ThCache;

// Opaque: a viewport render thread's scheduling (src/schedule.rs): which
// frames a pass asks for, which is drawn next, which reaches the buffers.
struct ThSchedule;

// Opaque: memory another Vulkan device on the same GPU exported (Houdini's
// viewer, TP #133), imported on the core's GPU (src/gpu/interop.rs).
struct ThShared;

struct ThTextureTile {
    int32_t tile;               // UDIM number, 0 for a plain texture
    ThTexture const* texture;
};

struct ThMeshView {
    float const* points;        // point_count xyz, object space
    uint32_t point_count;
    uint32_t const* triangles;  // triangle_count index triples
    uint32_t triangle_count;
    float const* corner_normals;  // optional, 9 per triangle
    float const* corner_colors;   // optional, 9 per triangle, linear rgb
    float const* corner_uvs;      // optional, 6 per triangle
    float base_color[3];
    ThTextureTile const* tiles;
    uint32_t tile_count;
    double const* transforms;   // transform_count x 16, USD row-vector layout
    uint32_t transform_count;
    uint32_t polygonal;         // nonzero: scheme none/bilinear; cusp normals when no corner_normals
    uint64_t key;               // the Hydra mesh, unique in the process; 0 = none
    uint64_t version;           // changes whenever the mesh is rebuilt
    // Motion blur (optional): points at the shutter's closing (`points` are
    // then at its opening), and transform_key_count (2..4) transforms per
    // instance at moments evenly spread over the shutter, key-major.
    float const* points_close;
    double const* transform_keys;
    uint32_t transform_key_count;
    // One minus the surface's opacity, so a zeroed view is opaque: 0 opaque;
    // between 0 and 1 see-through, blended over the opaque surfaces (lit, no
    // depth written); 1 or more not drawn.
    float transparency;
    // The side of the triangles not drawn: 0 neither, 1 the back, 2 the
    // front (counter-clockwise is the front, through each instance's
    // transform; a mirroring one swaps them).
    uint32_t cull;
    // Nonzero: it casts no shadows (Karma's render visibility leaves shadow
    // rays out); 0 casts.
    uint32_t no_shadow;
    // Nonzero: its material says how it shines, by specular (its dielectric
    // layer's reflectance at normal incidence, F0: 0.04 for an IOR of 1.5),
    // roughness (perceptual, 0 to 1) and metallic (0 to 1; a metal reflects
    // its base colour): 2 when its metals give back the light a single
    // bounce loses (MaterialX standard_surface, OpenPBR), 1 when not
    // (UsdPreviewSurface). 0 shines as the fixed rig does (display colour
    // alone, a material we cannot read).
    uint32_t highlight;
    float specular;
    float roughness;
    float metallic;
    // Changes whenever anything but the points changes (triangles, colours,
    // uvs: a rebuild). A new `version` at the same nonzero `topology` is a
    // points-only update; 0 says nothing (every new version a rebuild).
    uint64_t topology;
    // Motion blur (optional, with points_close): the points at the
    // point_key_count - 2 keys strictly between the shutter's opening and
    // closing, evenly spread with them, key-major, point_count xyz each;
    // the points run straight from key to key. point_key_count 0 or 2:
    // none, straight from points to points_close; 3 or 4: keys in all.
    float const* points_between;
    uint32_t point_key_count;
};

// A basis curves or points prim (src/curves.rs): drawn as camera-facing
// ribbons and discs the core makes for each frame, never thinner than a
// pixel or two. Interpolations: 0 constant, 1 uniform, 2 varying, 3 vertex.
struct ThCurvesView {
    float const* points;        // point_count xyz, object space
    uint32_t point_count;
    int32_t const* curve_vertex_counts;  // curve_count; ignored for points
    uint32_t curve_count;
    uint32_t kind;              // 0 points, 1 linear curves, 2 cubic curves
    uint32_t basis;             // cubic: 0 bezier, 1 bspline, 2 catmullRom
    uint32_t wrap;              // 0 nonperiodic, 1 periodic, 2 pinned
    float const* widths;        // optional, object space
    uint32_t width_count;
    uint32_t width_interp;
    float const* colors;        // optional, linear rgb
    uint32_t color_count;
    uint32_t color_interp;
    float base_color[3];
    double const* transforms;   // transform_count x 16, as ThMeshView's
    uint32_t transform_count;
    float const* points_close;  // motion blur, optional
    double const* transform_keys;
    uint32_t transform_key_count;
    uint32_t no_shadow;         // nonzero: casts no shadows, as ThMeshView's
    float const* points_between;  // motion blur, optional, as ThMeshView's
    uint32_t point_key_count;
};

// A UsdLux light as authored (src/lights.rs SceneLight): an enabled,
// visible light sprim.
struct ThLight {
    double transform[16];       // light to world, USD row-vector layout
    uint32_t kind;              // 0 distant, 1 sphere, 2 rect, 3 disk, 4 cylinder, 5 dome
    uint32_t normalize;         // nonzero: inputs:normalize
    uint32_t point;             // nonzero: a sphere light's treatAsPoint
    float color[3];             // inputs:color, linear
    float intensity;            // inputs:intensity x 2^inputs:exposure
    float temperature;          // inputs:colorTemperature (K) when enabled, else 0
    float angle;                // distant, degrees
    float radius;
    float width;
    float height;
    float length;
    uint32_t no_shadow;         // nonzero: inputs:shadow:enable off; 0 casts
    float diffuse;              // inputs:diffuse: scales the Lambert share only
    float specular;             // inputs:specular: scales the highlight only
    float cone_angle;           // inputs:shaping:cone:angle, degrees; 90 (the
                                // default) or 180 and over: no cone
    float cone_softness;        // inputs:shaping:cone:softness
    float focus;                // inputs:shaping:focus
    float focus_tint[3];        // inputs:shaping:focusTint, linear
    char const* ies_file;       // inputs:shaping:ies:file, resolved, UTF-8; null
                                // or empty: none. Valid for the call only
    float ies_angle_scale;      // inputs:shaping:ies:angleScale (0: unscaled)
    uint32_t ies_normalize;     // nonzero: inputs:shaping:ies:normalize
    ThDome const* dome;         // a dome light's inputs:texture:file
                                // (th_dome_create); null: none, even light
    uint32_t shadow_points;     // th:shadowPoints: the points a rect or disk
                                // light asks to cast its shadow from, 4, 9
                                // or 16; 0 (or any other) the default
};

struct ThFrame {
    uint32_t width;
    uint32_t height;
    double world_to_clip[16];
    double view_to_world[16];
    uint32_t samples;           // per pixel: 1, 2, 4, 8 or 16 (others: the next fewer)
    uint32_t shading;           // 0 lit, 1 clay, 2 albedo, 3 occlusion
    uint32_t ao;                // ambient occlusion: 0 none, 1 screen-space, 2 the
                                // GPU's probe gather (radiance cascades; the CPU
                                // path draws screen-space; the shim sends 2
                                // whenever occlusion is on); others as 1
    uint32_t blur_samples;      // layers over shutter and lens; 0/1 = no blur
    uint32_t motion;            // nonzero: motion blur over the shutter
    uint32_t camera_keys;       // 0, or 2..4 camera-to-world keys over the shutter
    double cameras[64];
    float focal_length;         // HdCamera's, scene units
    float f_stop;               // 0 = pinhole, no depth of field
    float focus_distance;       // scene units
    uint32_t alpha;             // nonzero: transparent background, colour
                                // premultiplied by coverage, alpha = coverage;
                                // 0: the black backdrop and alpha 1
    uint32_t gpu;               // nonzero: the GPU path where it works (a core
                                // built with it, a usable adapter), else the CPU
    uint32_t linear_depth;      // nonzero: depth out as distance along the
                                // camera's view axis, FLT_MAX where nothing is
                                // drawn (Houdini's viewer, depthstyle linear);
                                // 0: window depth in [0, 1], 1 for nothing
    ThLight const* lights;      // light_count of them, may be null when 0
    uint32_t light_count;
    uint32_t lighting;          // 0: the scene's lights when it has any, else
                                // the fixed camera rig; 1: the rig always
                                // (th:lighting "headlight")
    uint32_t opaque;            // nonzero: every mesh drawn opaque, its
                                // transparency ignored (th:transparency
                                // "off"); 0: see-through meshes blended
                                // over the opaque ones, as before
    uint32_t shadows;           // nonzero: the scene's lights cast shadows
                                // (src/shadow.rs); the camera rig never does
    float rec709_to_scene[9];   // linear Rec.709 to the colour space the
                                // frame is drawn in (OCIO's scene_linear),
                                // row-major, M c: what a light's colour
                                // temperature (Rec.709 in src/lights.rs)
                                // goes through; the identity where they are
                                // one. Every other colour comes in already
                                // in it.
    uint32_t bounces;           // the GPU probe gather's light bounces (th:bounces,
                                // Karma's diffuse limit): 1..8, 0 as 1, more as 8
    // Depth of field's method and aperture (TP #135, src/bokeh.rs).
    uint32_t dof_kernel;        // nonzero: the bokeh kernel over the finished
                                // picture (the lens above, no blur layers);
                                // 0: accumulation over blur_samples layers,
                                // its lens points over the aperture (TP #140)
    uint32_t aperture_blades;   // sides of the aperture: 0 round, 3..16
    float aperture_rotation;    // degrees, counter-clockwise
    float aperture_anisotropy;  // -0.95..0.95: < 0 narrows x, > 0 narrows y
    float aperture_cat_eye;     // 0..1: the barrel clips bokeh toward the edges
                                // (the kernel only)
};

// Render `meshes` and `curves` (basis curves and points) into `color`
// (width * height linear RGBA floats) and `depth` (width * height floats, may
// be null), row 0 at the top. Writes `ids` (may be null): per texel, the
// index of the view and the instance the texel's first sample sees, -1 -1
// for none, on the CPU and GPU paths; meshes are 0..mesh_count, curves view
// j is mesh_count + j. `cancel` (may be null) is a 32-bit atomic read while
// drawing: set it non-zero from another thread to give the frame up, and
// the call returns TH_CANCELLED having written nothing. `cache` may be null;
// one call at a time per cache. TH_OK, TH_ERR_ARGS, TH_ERR_PANIC or
// TH_CANCELLED.
int32_t th_render_scene(ThFrame const* frame, ThMeshView const* meshes, uint32_t mesh_count,
                        ThCurvesView const* curves, uint32_t curves_count,
                        float* color, float* depth, int32_t* ids, uint32_t const* cancel,
                        ThCache const* cache);

// The draft a viewer shows of `frame` while the camera moves, into `out`
// (may be `frame`): one sample, no blur layers, motion, camera keys or bokeh;
// with `look` nonzero it keeps the frame's ambient occlusion, bounces and
// shadows, else it drops them too (src/ffi.rs draft_of). TH_OK, TH_ERR_ARGS
// for a null pointer, TH_ERR_PANIC.
int32_t th_draft_frame(ThFrame const* frame, uint32_t look, ThFrame* out);

// A viewport's frame scheduling (src/schedule.rs). One per render thread,
// every call under the thread's lock; null is ignored (the calls give 0).
ThSchedule* th_schedule_create();
void th_schedule_free(ThSchedule* schedule);
// 1 with `frame`'s draft in `*draft` when its request should start with one
// (a costly frame, the last finished one slower than 20 ms; the draft keeps
// the look while th_schedule_look says so), else 0.
uint32_t th_schedule_plan(ThSchedule* schedule, ThFrame const* frame, ThFrame* draft);
// Request `request`: `frames` frames in place of any queued. 1 when the
// frame drawing should be cancelled (`cancel`: another size; or it is a
// request's finished frame and this one starts with a draft).
uint32_t th_schedule_request(ThSchedule* schedule, uint32_t frames, uint64_t request, uint32_t cancel);
// Drop the queued frames; 1 when a frame is drawing (cancel, wait for it).
uint32_t th_schedule_stop(ThSchedule* schedule);
// 1 with the frame to draw now (its index, whether it is its request's
// last, its request) when nothing is drawing and one is queued, else 0.
uint32_t th_schedule_next(ThSchedule* schedule, uint32_t* index, uint32_t* last, uint64_t* request);
// The frame drawing ended with `status` (TH_OK in `ms`, `kept_look` for a
// draft with its frame's occlusion or shadows; TH_CANCELLED; else failed):
// 1 when its image is to be published.
uint32_t th_schedule_done(ThSchedule* schedule, int32_t status, double ms, uint32_t kept_look);
// An image of `image_request` (`image_last`: its finished frame) of
// image_width x image_height, taken while the buffers are width x height
// and the newest request is `request`: bit 1 publish it, bit 2 converged.
uint32_t th_schedule_shown(uint64_t image_request, uint32_t image_last, uint32_t image_width,
                           uint32_t image_height, uint32_t width, uint32_t height, uint64_t request);
// The draft valve: `event` 1, a look-keeping draft took `ms`; 2, a finished
// frame came through; else nothing. 1 when the next draft keeps the look.
uint32_t th_schedule_look(ThSchedule* schedule, uint32_t event, double ms);

// Triangles of a polygon mesh: Hydra's fan for a convex face, ear clipping
// for a concave one (src/triangulate.rs). Per triangle, three `corners`
// (positions in `indices`, where face-varying values are too) and its face.
// Returns the triangle count, or UINT32_MAX for a topology that does not add
// up, a short `capacity` (the sum of count - 2 over faces is enough) or a
// null output.
uint32_t th_triangulate(float const* points, uint32_t point_count,
                        int32_t const* counts, uint32_t count_n,
                        int32_t const* indices, uint32_t index_n,
                        int32_t const* holes, uint32_t hole_n, uint32_t left_handed,
                        uint32_t* corners, uint32_t* faces, uint32_t capacity);

// The normals the core draws a mesh with when it has none of its own, one
// xyz per triangle corner (9 * triangle_count floats): cusp normals for a
// polygonal mesh, else smooth point normals at each corner (src/ffi.rs).
// For a mesh drawn as one view per GeomSubset material: each view given the
// whole mesh's normals meets the next without a crease. TH_OK, TH_ERR_ARGS
// for a null pointer, TH_ERR_PANIC.
int32_t th_mesh_normals(float const* points, uint32_t point_count,
                        uint32_t const* triangles, uint32_t triangle_count, uint32_t polygonal,
                        float* corner_normals);

// A transform `t` of the way between two samples `a` and `b` (16 doubles
// each, GfMatrix4d's layout), moved rigidly as the core moves transform
// keys: translation along the line, the turn by quaternion slerp, scale and
// shear per element (src/blur.rs between). Into `out` (may alias a or b).
// TH_OK, TH_ERR_ARGS for a null pointer, TH_ERR_PANIC.
int32_t th_transform_between(double const* a, double const* b, double t, double* out);

// The keys (2 to 4, evenly spread over the shutter) a transform sampled at
// `count` frame-relative `times` needs over the shutter open..close: the
// fewest that put a key on every sample strictly inside it, else one more
// for each sample inside, up to 4 (src/blur.rs key_count). Into `keys`.
// TH_OK, TH_ERR_ARGS for a null pointer (times may be null when count is
// 0), TH_ERR_PANIC.
int32_t th_transform_key_count(float const* times, uint32_t count, float open, float close, uint32_t* keys);

// One per render delegate; freed with it.
ThCache* th_cache_create();
void th_cache_free(ThCache* cache);

// pixels: width * height linear RGBA, row 0 at the top. Null on failure.
ThTexture* th_texture_create(float const* pixels, uint32_t width, uint32_t height);
void th_texture_free(ThTexture* texture);

// A dome light's texture: pixels as th_texture_create's. Kept for the
// process, never freed; null on failure.
ThDome const* th_dome_create(float const* pixels, uint32_t width, uint32_t height);

// Frames shared with another Vulkan device on the same GPU (TP #133,
// src/gpu/interop.rs; Windows, the GPU path through Vulkan only).
//
// The core's GPU's Vulkan device UUID (16 bytes): TH_OK, TH_UNSUPPORTED
// when it does not draw through Vulkan, TH_ERR_ARGS for a null `out`.
int32_t th_device_uuid(uint8_t* out);
// Import memory the device `uuid` (16 bytes) exported as the opaque Win32
// `handle` (`allocation_size` bytes, `dedicated` nonzero when allocated for
// one resource): a buffer of `size` bytes at `offset` in it, into `*out`.
// The handle stays the exporter's. TH_OK, TH_ERR_ARGS, TH_UNSUPPORTED
// (another GPU, no Vulkan, the import refused: said on stderr).
int32_t th_shared_import(void* handle, uint64_t allocation_size, uint64_t offset, uint64_t size,
                         uint32_t dedicated, uint8_t const* uuid, ThShared** out);
// Null is ignored; no frame may still be drawing into it.
void th_shared_free(ThShared* shared);
// th_render_scene into `shared` on the GPU, as th_shared_layout lays it out:
// width * height linear RGBA floats (premultiplied, row 0 at the top), then
// width * height window depths (0 near, 1 far or nothing drawn, through the
// frame's own projection); `ids` nonzero: the picking ids (two ints a texel,
// rows `ids_row` bytes apart) and per drawn mesh the view it came from (one
// uint, ~0u for none), finished on the core's queue when this returns.
// TH_OK, TH_ERR_ARGS, TH_ERR_PANIC, TH_CANCELLED, or TH_UNSUPPORTED (a
// blurred frame, a GPU error) for the caller to draw with th_render_scene.
int32_t th_render_scene_shared(ThFrame const* frame, ThMeshView const* meshes, uint32_t mesh_count,
                               ThCurvesView const* curves, uint32_t curves_count, ThShared const* shared,
                               uint32_t ids, uint32_t const* cancel, ThCache const* cache);
// Where th_render_scene_shared puts a width x height frame, into `out` (12
// uint64): colour offset, bytes; depth offset, bytes; ids offset, row,
// bytes; flags offset, bytes (one uint a view, the caller's own); map
// offset, bytes; the bytes the whole frame needs. TH_OK, TH_ERR_ARGS,
// TH_UNSUPPORTED without the shared path.
int32_t th_shared_layout(uint32_t width, uint32_t height, uint64_t* out);

}  // extern "C"

// The layout src/ffi.rs asserts (64-bit targets).
static_assert(sizeof(ThTextureTile) == 16 && offsetof(ThTextureTile, texture) == 8, "ThTextureTile layout");
static_assert(sizeof(ThMeshView) == 192 && offsetof(ThMeshView, point_key_count) == 184, "ThMeshView layout");
static_assert(sizeof(ThCurvesView) == 144 && offsetof(ThCurvesView, point_key_count) == 136, "ThCurvesView layout");
static_assert(sizeof(ThLight) == 248 && offsetof(ThLight, shadow_points) == 240, "ThLight layout");
static_assert(sizeof(ThFrame) == 912 && offsetof(ThFrame, aperture_cat_eye) == 904, "ThFrame layout");

