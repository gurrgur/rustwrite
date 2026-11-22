/* Renders text through FreeType the way cairo does (light load, then
 * FT_Render_Glyph) and dumps every glyph bitmap, for comparing interposers.
 * Usage: ftdump font.ttf size(px, may be fractional) mode(0 gray,1 lcd) [text] [xshift/64] */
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
    for (const char* p = text; *p; p++) {
        FT_Load_Char(face, (unsigned char)*p, FT_LOAD_TARGET_LIGHT);
        if (shift) FT_Outline_Translate(&face->glyph->outline, shift, 0);
        FT_Render_Glyph(face->glyph, lcd ? FT_RENDER_MODE_LCD : FT_RENDER_MODE_NORMAL);
        FT_Bitmap* b = &face->glyph->bitmap;
        printf("%c %d %d %u %u %d:", *p, face->glyph->bitmap_left, face->glyph->bitmap_top, b->width, b->rows, b->pixel_mode);
        for (unsigned y = 0; y < b->rows; y++) {
            printf(" ");
            for (unsigned x = 0; x < b->width; x++) printf("%02x", b->buffer[y * b->pitch + x]);
        }
        printf("\n");
    }
    return 0;
}
