// The C interface to macos/core. What each call does is described there,
// in src/lib.rs; the types here have to match it field by field.

#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct Heft Heft;

// UTF-8, valid until the next call.
typedef struct {
    const uint8_t *_Nullable bytes;
    size_t length;
} HeftText;

typedef struct {
    HeftText name;
    HeftText path;
    uint64_t total;
    uint64_t used;
} HeftDisk;

typedef struct {
    float cx, cy, r, scale;
} HeftScreen;

// Colors are red in the lowest byte, alpha in the highest.
typedef struct {
    uint32_t disk, rim, gap, root;
    uint32_t text, text_muted, text_on_dark, text_on_light;
    uint32_t used, free;
    // Video, images, audio, documents, archives, apps, caches, trash, other.
    uint32_t categories[9];
    float folder_tint;
} HeftPalette;

typedef struct {
    float x, y;
    uint32_t color;
} HeftVertex;

typedef struct {
    float from_x, from_y, to_x, to_y;
    uint32_t color;
    float width;
} HeftLine;

typedef struct {
    HeftText name;
    uint64_t bytes;
    float x, y, size, room;
    uint32_t color;
    bool two_lines;
} HeftLabel;

typedef struct {
    uint32_t place;
    float x, y, disc;
} HeftCaption;

typedef struct {
    const HeftVertex *_Nonnull vertices;
    size_t vertex_count;
    const uint32_t *_Nonnull indices;
    size_t index_count;
    const HeftLine *_Nonnull lines;
    size_t line_count;
    const HeftLabel *_Nonnull labels;
    size_t label_count;
    const HeftCaption *_Nonnull captions;
    size_t caption_count;
    float hub_x, hub_y, hub_scale;
    float map_alpha;
    bool moving;
} HeftFrame;

typedef struct {
    uint32_t generation;
    uint32_t current;
    uint32_t here;
    uint32_t place_count;
    int64_t hovered;
    int64_t focus;
    bool in_picker;
    bool has_map;
    bool scanning;
    bool busy;
    bool saved;
    bool can_go_back;
    bool can_go_forward;
} HeftStatus;

typedef struct {
    HeftText name;
    HeftText parent_name;
    uint64_t size;
    uint64_t parent_size;
    uint64_t files;
    int64_t modified;
    uint64_t categories[9];
    uint32_t category;
    double category_share;
    bool is_folder;
    bool is_root;
    bool unreadable;
    bool mount_point;
} HeftItem;

typedef struct {
    HeftText name;
    HeftText path;
    HeftText problem;
    bool has_space;
    uint64_t total;
    uint64_t used;
    uint64_t categories[9];
    bool scanned;
    bool scanning;
} HeftPlace;

typedef struct {
    uint32_t kind;
    HeftText name;
    HeftText detail;
    int64_t change;
} HeftEvent;

typedef enum {
    HeftMoveBack,
    HeftMoveForward,
    HeftMoveOut,
    HeftMoveIn,
    HeftMoveLeft,
    HeftMoveRight,
    HeftMoveTop,
    HeftMovePicker,
    HeftMoveLeavePicker,
} HeftMove;

#pragma clang assume_nonnull begin

Heft *heft_new(void (*wake)(void *), void *context);

void heft_add_folder(Heft *, HeftText name, HeftText path);
void heft_set_disks(Heft *, const HeftDisk *_Nullable, size_t count);
void heft_go_to_path(Heft *, HeftText path);
HeftText heft_open_saved(Heft *, HeftText file);
void heft_close_saved(Heft *);
HeftText heft_save(Heft *, HeftText file, int64_t now);

void heft_set_still(Heft *, bool);
void heft_set_open_bundles(Heft *, bool);
void heft_start_over(Heft *);

HeftFrame heft_frame(Heft *, double now, HeftScreen, const HeftPalette *);
HeftStatus heft_status(const Heft *);
bool heft_item(const Heft *, uint32_t node, HeftItem *);
bool heft_place(const Heft *, uint32_t index, HeftPlace *);
HeftText heft_path(Heft *, uint32_t node);
const uint32_t *heft_trail(Heft *, size_t *count);
HeftEvent heft_next_event(Heft *);

int64_t heft_hit(const Heft *, float x, float y);
void heft_hover(Heft *, float x, float y);
void heft_hover_end(Heft *);
void heft_click(Heft *, float x, float y);
void heft_drag_begin(Heft *, float x, float y);
void heft_drag_to(Heft *, float x, float y);
void heft_drag_end(Heft *, float vx, float vy);
void heft_pan(Heft *, float dx, float dy);
void heft_halt(Heft *);
void heft_pinch_begin(Heft *);
void heft_pinch_by(Heft *, double amount, float x, float y);
void heft_pinch_end(Heft *);
void heft_go_to(Heft *, uint32_t node);
void heft_enter(Heft *, uint32_t place);
void heft_move(Heft *, HeftMove);

void heft_rescan(Heft *, HeftText path);
void heft_removed(Heft *, HeftText path);
void heft_restored(Heft *, HeftText path);

#pragma clang assume_nonnull end
