/* Renders text through FreeType the way cairo does (light load, then
 * FT_Render_Glyph) and dumps every glyph bitmap, for comparing interposers.
 * Usage: ftdump font.ttf size(px, may be fractional) mode(0 gray,1 lcd) [text] [xshift/64]
 * RUSTWRITE_CHECK_BOUNDS=1 checks that the bitmap fits Skia's rounded outline bounds. */
#include <ft2build.h>
#include FT_FREETYPE_H
#include FT_OUTLINE_H
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char** argv) {
    FT_Library lib; FT_Face face;
    if (argc < 4) return 2;
    FT_Init_FreeType(&lib);
    if (FT_New_Face(lib, argv[1], 0, &face)) return 1;
    FT_Set_Char_Size(face, 0, (FT_F26Dot6)(atof(argv[2]) * 64 + 0.5), 72, 72);
    int lcd = atoi(argv[3]);
    const char* text = argc > 4 ? argv[4] : "Hamburgefonstiv";
    long shift = argc > 5 ? atol(argv[5]) : 0;
    int check_bounds = getenv("RUSTWRITE_CHECK_BOUNDS") != NULL;
    for (const char* p = text; *p; p++) {
        FT_Int32 flags = FT_LOAD_TARGET_LIGHT | (check_bounds ? FT_LOAD_NO_BITMAP : 0);
        if (FT_Load_Char(face, (unsigned char)*p, flags)) return 1;
        if (shift) FT_Outline_Translate(&face->glyph->outline, shift, 0);
        FT_BBox box;
        if (check_bounds) FT_Outline_Get_CBox(&face->glyph->outline, &box);
        if (FT_Render_Glyph(face->glyph, lcd ? FT_RENDER_MODE_LCD : FT_RENDER_MODE_NORMAL)) return 1;
        FT_Bitmap* b = &face->glyph->bitmap;
        if (check_bounds && b->rows && b->width) {
            long left = face->glyph->bitmap_left, top = face->glyph->bitmap_top;
            long right = left + b->width / (lcd ? 3 : 1), bottom = top - b->rows;
            if (left * 64 < (box.xMin & ~63L) - 64 * lcd ||
                right * 64 > ((box.xMax + 63) & ~63L) + 64 * lcd ||
                bottom * 64 < (box.yMin & ~63L) || top * 64 > ((box.yMax + 63) & ~63L)) {
                fprintf(stderr, "%c: bitmap [%ld,%ld..%ld,%ld] exceeds outline bounds [%ld,%ld..%ld,%ld] /64\n",
                        *p, left, bottom, right, top, box.xMin, box.yMin, box.xMax, box.yMax);
                return 1;
            }
        }
        printf("%c %d %d %u %u %d:", *p, face->glyph->bitmap_left, face->glyph->bitmap_top, b->width, b->rows, b->pixel_mode);
        for (unsigned y = 0; y < b->rows; y++) {
            printf(" ");
            for (unsigned x = 0; x < b->width; x++) printf("%02x", b->buffer[y * b->pitch + x]);
        }
        printf("\n");
    }
    return 0;
}
