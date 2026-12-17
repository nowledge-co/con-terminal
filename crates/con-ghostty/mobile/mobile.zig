const std = @import("std");
const vt = @import("lib_vt.zig");
pub const std_options = vt.std_options;
pub const panic = std.debug.FullPanic(trap);
fn trap(_: []const u8, _: ?usize) noreturn {
    @trap();
}
export fn con_init_images() void {
    vt.sys.decode_png = decode;
}
fn decode(alloc: std.mem.Allocator, data: []const u8) vt.sys.DecodeError!vt.sys.Image {
    if (data.len < 24) return error.InvalidData;
    const width = std.mem.readInt(u32, data[16..20], .big);
    const height = std.mem.readInt(u32, data[20..24], .big);
    if (width > 8192 or height > 8192 or width * height > 2500000) return error.InvalidData;
    const result = @import("wuffs").png.decode(alloc, data) catch return error.InvalidData;
    return .{ .width = result.width, .height = result.height, .data = result.data };
}

// Only expose the read-only mirror API and its allocator helpers.
comptime {
    const c = @import("terminal/main.zig").c_api;
    const alloc = @import("lib/allocator/wasm.zig");
    @export(&c.kitty_graphics_image, .{ .name = "ghostty_kitty_graphics_image" });
    @export(&c.kitty_graphics_image_get, .{ .name = "ghostty_kitty_graphics_image_get" });
    @export(&c.render_state_clean, .{ .name = "ghostty_render_state_clean" });
    @export(&c.render_state_free, .{ .name = "ghostty_render_state_free" });
    @export(&c.render_state_get, .{ .name = "ghostty_render_state_get" });
    @export(&c.render_state_image_get, .{ .name = "ghostty_render_state_image_get" });
    @export(&c.render_state_image_iterator_free, .{ .name = "ghostty_render_state_image_iterator_free" });
    @export(&c.render_state_image_iterator_new, .{ .name = "ghostty_render_state_image_iterator_new" });
    @export(&c.render_state_image_iterator_next, .{ .name = "ghostty_render_state_image_iterator_next" });
    @export(&c.render_state_new, .{ .name = "ghostty_render_state_new" });
    @export(&c.render_state_row_cells_free, .{ .name = "ghostty_render_state_row_cells_free" });
    @export(&c.render_state_row_cells_get, .{ .name = "ghostty_render_state_row_cells_get" });
    @export(&c.render_state_row_cells_new, .{ .name = "ghostty_render_state_row_cells_new" });
    @export(&c.render_state_row_cells_select, .{ .name = "ghostty_render_state_row_cells_select" });
    @export(&c.render_state_row_get, .{ .name = "ghostty_render_state_row_get" });
    @export(&c.render_state_row_iterator_free, .{ .name = "ghostty_render_state_row_iterator_free" });
    @export(&c.render_state_row_iterator_new, .{ .name = "ghostty_render_state_row_iterator_new" });
    @export(&c.render_state_row_iterator_next, .{ .name = "ghostty_render_state_row_iterator_next" });
    @export(&c.render_state_row_iterator_next_dirty, .{ .name = "ghostty_render_state_row_iterator_next_dirty" });
    @export(&c.render_state_update, .{ .name = "ghostty_render_state_update" });
    @export(&c.row_get, .{ .name = "ghostty_row_get" });
    @export(&c.snapshot_decoder_decode, .{ .name = "ghostty_snapshot_decoder_decode" });
    @export(&c.snapshot_decoder_get, .{ .name = "ghostty_snapshot_decoder_get" });
    @export(&c.snapshot_decoder_free, .{ .name = "ghostty_snapshot_decoder_free" });

    @export(&c.snapshot_decoder_new_buf, .{ .name = "ghostty_snapshot_decoder_new_buf" });
    @export(&c.snapshot_decoder_next, .{ .name = "ghostty_snapshot_decoder_next" });
    @export(&c.snapshot_decoder_ready, .{ .name = "ghostty_snapshot_decoder_ready" });
    @export(&c.snapshot_decoder_set, .{ .name = "ghostty_snapshot_decoder_set" });
    @export(&c.terminal_free, .{ .name = "ghostty_terminal_free" });
    @export(&c.terminal_get, .{ .name = "ghostty_terminal_get" });
    @export(&c.terminal_resize, .{ .name = "ghostty_terminal_resize" });
    @export(&c.terminal_scroll_viewport, .{ .name = "ghostty_terminal_scroll_viewport" });
    @export(&c.terminal_vt_write, .{ .name = "ghostty_terminal_vt_write" });
    @export(&c.type_json, .{ .name = "ghostty_type_json" });
    @export(&alloc.allocBytes, .{ .name = "ghostty_wasm_alloc" });
    @export(&alloc.freeBytes, .{ .name = "ghostty_wasm_free" });
    @export(&alloc.allocOpaque, .{ .name = "ghostty_wasm_alloc_opaque" });
    @export(&alloc.freeOpaque, .{ .name = "ghostty_wasm_free_opaque" });
    @export(&alloc.takeOpaque, .{ .name = "ghostty_wasm_take_opaque" });
}
