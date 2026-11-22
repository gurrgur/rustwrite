/* Optional FreeType hinting backend.
 *
 * The Rust side owns parsing, layout and rasterization. This shim exists for
 * one thing only: executing the TrueType bytecode that grid-fits an outline.
 * It is compiled when FreeType's headers are found; without it the rasterizer
 * uses unhinted outlines. The plan is to replace this with a Rust interpreter
 * and delete the shim.
 */
#include <ft2build.h>
#include FT_FREETYPE_H
#include FT_OUTLINE_H

typedef void (*rw_move_fn)(void*, float, float);
typedef void (*rw_line_fn)(void*, float, float);
typedef void (*rw_quad_fn)(void*, float, float, float, float);
typedef void (*rw_cubic_fn)(void*, float, float, float, float, float, float);

typedef struct RwSink {
    void* ctx;
    rw_move_fn move;
    rw_line_fn line;
    rw_quad_fn quad;
    rw_cubic_fn cubic;
} RwSink;

typedef struct RwCallbacks {
    int (*move)(const FT_Vector*, void*);
    int (*line)(const FT_Vector*, void*);
    int (*conic)(const FT_Vector*, const FT_Vector*, void*);
    int (*cubic)(const FT_Vector*, const FT_Vector*, const FT_Vector*, void*);
} RwCallbacks;

static FT_Library g_library;
static int g_library_state; /* 0 uninitialised, 1 ready, -1 failed */

static int ensure_library(void)
{
    if (g_library_state == 0) {
        g_library_state = FT_Init_FreeType(&g_library) ? -1 : 1;
    }
    return g_library_state == 1;
}

static int on_move(const FT_Vector* p, void* u)
{
    RwSink* s = (RwSink*)u;
    s->move(s->ctx, p->x / 64.0f, p->y / 64.0f);
    return 0;
}
static int on_line(const FT_Vector* p, void* u)
{
    RwSink* s = (RwSink*)u;
    s->line(s->ctx, p->x / 64.0f, p->y / 64.0f);
    return 0;
}
static int on_quad(const FT_Vector* c, const FT_Vector* p, void* u)
{
    RwSink* s = (RwSink*)u;
    s->quad(s->ctx, c->x / 64.0f, c->y / 64.0f, p->x / 64.0f, p->y / 64.0f);
    return 0;
}
static int on_cubic(const FT_Vector* c1, const FT_Vector* c2, const FT_Vector* p, void* u)
{
    RwSink* s = (RwSink*)u;
    s->cubic(s->ctx, c1->x / 64.0f, c1->y / 64.0f,
             c2->x / 64.0f, c2->y / 64.0f, p->x / 64.0f, p->y / 64.0f);
    return 0;
}

/* Returns 0 on success. ppem is the device size in pixels. */
int rw_ft_outline(const unsigned char* data, unsigned long length,
                  unsigned int face_index, float ppem,
                  unsigned int glyph, int target, RwSink* sink)
{
    if (!ensure_library() || !data || !sink) {
        return 1;
    }
    FT_Face face = NULL;
    if (FT_New_Memory_Face(g_library, data, (FT_Long)length, (FT_Long)face_index, &face)) {
        return 2;
    }
    FT_F26Dot6 size = (FT_F26Dot6)(ppem * 64.0f + 0.5f);
    if (size < 1) {
        size = 1;
    }
    if (FT_Set_Char_Size(face, 0, size, 72, 72)) {
        FT_Done_Face(face);
        return 3;
    }
    FT_Int32 flags = FT_LOAD_NO_BITMAP | FT_LOAD_NO_AUTOHINT;
    if (target == 1) {
        flags |= FT_LOAD_TARGET_LIGHT;
    } else if (target == 2) {
        flags |= FT_LOAD_NO_HINTING;
    } else {
        flags |= FT_LOAD_TARGET_NORMAL;
    }
    if (FT_Load_Glyph(face, glyph, flags)) {
        FT_Done_Face(face);
        return 4;
    }
    FT_Outline_Funcs funcs;
    funcs.move_to = on_move;
    funcs.line_to = on_line;
    funcs.conic_to = on_quad;
    funcs.cubic_to = on_cubic;
    funcs.shift = 0;
    funcs.delta = 0;
    int rc = FT_Outline_Decompose(&face->glyph->outline, &funcs, sink);
    FT_Done_Face(face);
    return rc == 0 ? 0 : 5;
}

int rw_ft_has_hinting(void)
{
    return 1;
}

/* Debug: raw hinted 26.6 points and tags. Returns the point count. */
int rw_ft_points(const unsigned char* data, unsigned long length,
                 unsigned int face_index, float ppem, unsigned int glyph,
                 long* xy, unsigned char* tags, int max)
{
    if (!ensure_library()) return -1;
    FT_Face face = NULL;
    if (FT_New_Memory_Face(g_library, data, (FT_Long)length, (FT_Long)face_index, &face)) return -2;
    FT_F26Dot6 size = (FT_F26Dot6)(ppem * 64.0f + 0.5f);
    FT_Set_Char_Size(face, 0, size, 72, 72);
    if (FT_Load_Glyph(face, glyph, FT_LOAD_NO_BITMAP | FT_LOAD_NO_AUTOHINT | FT_LOAD_TARGET_NORMAL)) { FT_Done_Face(face); return -3; }
    FT_Outline* o = &face->glyph->outline;
    int n = o->n_points < max ? o->n_points : max;
    for (int i = 0; i < n; i++) { xy[2*i] = o->points[i].x; xy[2*i+1] = o->points[i].y; tags[i] = o->tags[i]; }
    FT_Done_Face(face);
    return n;
}
